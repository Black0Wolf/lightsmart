//! Command line interface and command dispatch.

use std::io::Write as _;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use clap::{Args, Parser, Subcommand};

use crate::ble::{self, Link, ScannedDevice, Selector};
use crate::effects;
use crate::protocol::{
    self, modes, packet, parse, DeviceInfo, ElKCmd, MicRhythmMode, RgbMode, Scene, TimerSlot,
};
use crate::state::Store;

#[derive(Parser, Debug)]
#[command(
    name = "lightsmart",
    version,
    about = "Control EasyLighting / ELK-BLEDOM Bluetooth LED controllers",
    long_about = "A cross-platform reimplementation of the LightsSmart app.\n\n\
                  By default the only connectable controller in range is used; \
                  otherwise pass --address, --name or --index (see `lightsmart scan`).",
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Device Bluetooth address, e.g. BE:96:D4:00:06:89
    #[arg(long, global = true, value_name = "MAC", conflicts_with_all = ["name", "index"])]
    pub address: Option<String>,

    /// Advertised device name prefix (e.g. ELK-BLEDOM)
    #[arg(long, global = true, value_name = "PREFIX", conflicts_with_all = ["address", "index"])]
    pub name: Option<String>,

    /// Index from the `scan` listing
    #[arg(long, global = true, value_name = "N", conflicts_with_all = ["address", "name"])]
    pub index: Option<usize>,

    /// Seconds to scan before connecting
    #[arg(long, global = true, default_value_t = 3, value_name = "SECS")]
    pub scan_seconds: u64,

    /// Delay between consecutive writes, in milliseconds
    #[arg(long, global = true, default_value_t = 120, value_name = "MS")]
    pub pace: u64,

    /// Print the packets that would be sent, without touching Bluetooth
    #[arg(long, global = true)]
    pub dry_run: bool,

    /// Log every packet sent and received to stderr
    #[arg(short, long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Cmd,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// List nearby BLE devices
    Scan,

    /// Read the device model and GAP name
    Info,

    /// Switch the strip on
    On,
    /// Switch the strip off
    Off,
    /// Flip power using the last state we sent
    Toggle,

    /// Set global brightness (0-255)
    Brightness {
        #[arg(value_parser = clap::value_parser!(u8))]
        level: u8,
    },

    /// Set a static RGB colour (#RRGGBB or a colour name)
    Color { color: String },

    /// Set the warm/cool white mix (0-255 each)
    Cct { warm: u8, cold: u8 },

    /// Set the single-colour channel level (0-255)
    Mono { level: u8 },

    /// Select a built-in effect by name or number
    Mode { effect: String },

    /// List the built-in effects
    Modes,

    /// List the built-in scenes
    Scenes,

    /// Activate a built-in scene by name or number
    Scene { scene: String },

    /// Set the effect speed (0-255)
    Speed { value: u8 },

    /// Enter a microphone rhythm style
    Mic { mode: String },

    /// Set microphone sensitivity (0-255)
    MicSens { level: u8 },

    /// Enter a music-playback rhythm style
    Music { mode: String },

    /// Send a drum/beat frame
    Drums {
        value: u8,
        #[arg(default_value_t = 0)]
        index: u8,
    },

    /// Upload a custom DIY colour scene (up to 16 colours)
    Diy(DiyArgs),

    /// Program or inspect timers
    Timer {
        #[command(subcommand)]
        cmd: TimerCmd,
    },

    /// Push the computer's local time to the controller
    SyncTime,

    /// Register the app type/version with the controller
    AppType,

    /// Lock the controller to this host
    Lock,

    /// Mark this host as the paired host
    Pair,

    /// Run a beat-driven light show without a microphone
    Party(PartyArgs),

    /// Run a custom streamed effect (police/ambulance/fire strobes)
    Custom(CustomArgs),

    /// Send a raw packet (hex)
    Raw { hex: String },

    /// Launch the interactive shell
    Interactive,

    /// Microphone-reactive mode (build with --features audio)
    #[cfg(feature = "audio")]
    Audio(AudioArgs),
}

#[derive(Args, Debug)]
pub struct DiyArgs {
    /// Light level for the scene (0-255)
    #[arg(long, default_value_t = 255)]
    pub light: u8,
    /// Effect speed (0-255)
    #[arg(long, default_value_t = 50)]
    pub speed: u8,
    /// Effect style: 0 static, 1 breathe, 2 strobe, 3-6 flows
    #[arg(long, default_value_t = 0)]
    pub effect: u8,
    /// Persist the scene on the controller
    #[arg(long)]
    pub save: bool,
    /// Colours: #RRGGBB, RRGGBB or names
    #[arg(required = true, num_args = 1..=16)]
    pub colors: Vec<String>,
}

#[derive(Args, Debug)]
pub struct PartyArgs {
    /// Beats per minute
    #[arg(long, default_value_t = 120)]
    pub bpm: u32,
    /// How long to run, in seconds (0 = forever)
    #[arg(long, default_value_t = 60)]
    pub seconds: u64,
}

#[derive(Args, Debug)]
pub struct CustomArgs {
    /// Effect name; `list` prints the catalogue
    #[arg(default_value = "list")]
    pub name: String,
    /// How long to run, in seconds (0 = until Ctrl+C)
    #[arg(long, default_value_t = 0)]
    pub seconds: u64,
    /// Speed multiplier (1.0 = normal, 2.0 = twice as fast)
    #[arg(long, default_value_t = 1.0)]
    pub speed: f32,
    /// Frames per second sent to the controller (5-60)
    #[arg(long, default_value_t = 30)]
    pub fps: u32,
}

#[cfg(feature = "audio")]
#[derive(Args, Debug)]
pub struct AudioArgs {
    /// How long to run, in seconds (0 = forever)
    #[arg(long, default_value_t = 0)]
    pub seconds: u64,
    /// Ignore levels below this RMS threshold (0.0-1.0)
    #[arg(long, default_value_t = 0.01)]
    pub threshold: f32,
    /// Frames per second sent to the light
    #[arg(long, default_value_t = 20)]
    pub fps: u32,
    /// Keep the last colour when the room is quiet
    #[arg(long)]
    pub hold: bool,
}

#[derive(Subcommand, Debug)]
pub enum TimerCmd {
    /// Read one timer slot (0 or 1)
    Get { slot: u8 },
    /// Program one timer slot, e.g. `timer set 0 22:30 on --days mon,tue`
    Set(TimerSetArgs),
    /// Print every slot the controller reports
    List,
    /// Show the multi-timer table
    Multi,
}

#[derive(Args, Debug)]
pub struct TimerSetArgs {
    pub slot: u8,
    /// Time of day, HH:MM
    pub time: String,
    /// on | off
    pub state: String,
    /// Comma separated days (sun,mon,tue,wed,thu,fri,sat); default every day
    #[arg(long)]
    pub days: Option<String>,
}

// ---------------------------------------------------------------------------
// Named colours
// ---------------------------------------------------------------------------

pub fn parse_color(s: &str) -> Result<(u8, u8, u8)> {
    effects::parse_color(s).ok_or_else(|| {
        anyhow!(
            "cannot parse colour {:?} (use #RRGGBB or one of: {})",
            s,
            effects::NAMED_COLORS
                .iter()
                .map(|(n, _)| *n)
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

fn parse_days(spec: &str) -> Result<u8> {
    let mut mask = 0u8;
    for part in spec.split(',') {
        let p = part.trim().to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        let bit = match &p[..3.min(p.len())] {
            "sun" => 0,
            "mon" => 1,
            "tue" => 2,
            "wed" => 3,
            "thu" => 4,
            "fri" => 5,
            "sat" => 6,
            _ => return Err(anyhow!("unknown day {:?}", part)),
        };
        mask |= 1 << bit;
    }
    if mask == 0 {
        anyhow::bail!("no valid days in {:?}", spec);
    }
    Ok(mask)
}

fn parse_hhmm(s: &str) -> Result<(u8, u8)> {
    let (h, m) = s
        .split_once(':')
        .ok_or_else(|| anyhow!("expected HH:MM, got {:?}", s))?;
    let hour: u8 = h.trim().parse().context("hour")?;
    let minute: u8 = m.trim().parse().context("minute")?;
    if hour > 23 || minute > 59 {
        anyhow::bail!("time out of range: {}", s);
    }
    Ok((hour, minute))
}

// ---------------------------------------------------------------------------
// Session
// ---------------------------------------------------------------------------

/// Pause after each write while streaming animation frames.
pub(crate) const STREAM_PACE: Duration = Duration::from_millis(8);

pub(crate) struct Session {
    selector: Selector,
    scan_time: Duration,
    pace: Duration,
    dry_run: bool,
    verbose: bool,
    link: Option<Link>,
    device: Option<ScannedDevice>,
    store: Store,
}

/// Build the device selector requested on the command line.
pub(crate) fn selector(cli: &Cli) -> Selector {
    if let Some(a) = &cli.address {
        Selector::Address(a.clone())
    } else if let Some(n) = &cli.name {
        Selector::Name(n.clone())
    } else if let Some(i) = cli.index {
        Selector::Index(i)
    } else {
        Selector::Auto
    }
}

impl Session {
    fn new(cli: &Cli) -> Self {
        Self {
            selector: selector(cli),
            scan_time: Duration::from_secs(cli.scan_seconds),
            pace: Duration::from_millis(cli.pace),
            dry_run: cli.dry_run,
            verbose: cli.verbose,
            link: None,
            device: None,
            store: Store::open(),
        }
    }

    async fn device(&mut self) -> Result<ScannedDevice> {
        if let Some(d) = &self.device {
            return Ok(d.clone());
        }
        let d = ble::select(&self.selector, self.scan_time).await?;
        self.device = Some(d.clone());
        Ok(d)
    }

    pub(crate) async fn link(&mut self) -> Result<&Link> {
        if self.link.is_none() {
            let device = self.device().await?;
            let link = Link::connect(&device, self.pace, self.verbose).await?;
            tokio::time::sleep(Duration::from_millis(150)).await;
            self.link = Some(link);
        }
        Ok(self.link.as_ref().unwrap())
    }

    /// Like [`Session::link`], but switches to the fast pacing used by
    /// animation loops. Reuses the open connection when there is one.
    pub(crate) async fn stream_link(&mut self) -> Result<&Link> {
        let _ = self.link().await?;
        if let Some(link) = self.link.as_mut() {
            link.set_pace(STREAM_PACE);
        }
        Ok(self.link.as_ref().unwrap())
    }

    /// Send one or more packets (or just print them when `--dry-run`).
    pub(crate) async fn send_all(&mut self, packets: Vec<Vec<u8>>) -> Result<()> {
        if self.dry_run {
            for p in packets {
                println!("{}", parse::hex(&p));
            }
            return Ok(());
        }
        let link = self.link().await?;
        for p in packets {
            link.send(&p).await?;
        }
        Ok(())
    }

    fn address(&self) -> Option<String> {
        self.device.as_ref().map(|d| d.address.clone())
    }

    async fn close(&mut self) {
        if let Some(link) = self.link.take() {
            link.disconnect().await;
        }
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub async fn run(cli: Cli) -> Result<()> {
    let mut s = Session::new(&cli);
    let result = dispatch(&mut s, cli.command).await;
    s.close().await;
    result
}

async fn dispatch(s: &mut Session, cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Scan => cmd_scan(s).await,
        Cmd::Modes => print_modes(),
        Cmd::Scenes => print_scenes(),
        Cmd::Info => cmd_info(s).await,
        Cmd::Interactive => interactive(s).await,
        Cmd::Timer { cmd } => cmd_timer(s, cmd).await,
        Cmd::Party(args) => cmd_party(s, args.bpm, args.seconds).await,
        Cmd::Custom(args) => cmd_custom(s, args).await,
        #[cfg(feature = "audio")]
        Cmd::Audio(_) => unreachable!("audio mode is dispatched from main"),
        Cmd::On => send_simple(s, vec![packet::power(true, 0)], Some(true)).await,
        Cmd::Off => send_simple(s, vec![packet::power(false, 0)], Some(false)).await,
        Cmd::Toggle => {
            let _ = s.device().await?;
            let state = s
                .address()
                .and_then(|a| s.store.get_power(&a))
                .unwrap_or(false);
            send_simple(s, vec![packet::power(!state, 0)], Some(!state)).await
        }
        other => {
            let packets = build_packets(&other)?;
            s.send_all(packets).await
        }
    }
}

/// Translate a simple command into the packets it produces.
fn build_packets(cmd: &Cmd) -> Result<Vec<Vec<u8>>> {
    Ok(match cmd {
        Cmd::Brightness { level } => vec![packet::brightness(*level)],
        Cmd::Color { color } => {
            let (r, g, b) = parse_color(color)?;
            vec![packet::rgb(r, g, b)]
        }
        Cmd::Cct { warm, cold } => vec![packet::cct(*warm, *cold)],
        Cmd::Mono { level } => vec![packet::monochrome(*level)],
        Cmd::Mode { effect } => {
            let m = RgbMode::parse(effect)?;
            vec![packet::mode(m.value())]
        }
        Cmd::Scene { scene } => {
            let sc = Scene::parse(scene)?;
            vec![packet::scene(sc.value())]
        }
        Cmd::Speed { value } => vec![packet::speed(*value)],
        Cmd::Mic { mode } => {
            let m = MicRhythmMode::parse(mode)?;
            vec![packet::mic_rhythm_mode(m.value())]
        }
        Cmd::MicSens { level } => vec![packet::mic_sensitivity(*level)],
        Cmd::Music { mode } => {
            let m = MicRhythmMode::parse(mode)?;
            vec![packet::music_rhythm_mode(m.value())]
        }
        Cmd::Drums { value, index } => vec![packet::drums(*value, *index)],
        Cmd::Diy(args) => {
            let mut colors = Vec::new();
            for c in &args.colors {
                colors.push(parse_color(c)?);
            }
            vec![packet::diy(
                args.light,
                args.speed,
                args.effect,
                args.save,
                &colors,
            )]
        }
        Cmd::SyncTime => {
            use chrono::{Datelike, Local, Timelike};
            let now = Local::now();
            // bit 0 = Sunday, matching Calendar.DAY_OF_WEEK - 1 in the app
            let dow = now.weekday().num_days_from_sunday() as u8;
            vec![packet::data_time(
                now.hour() as u8,
                now.minute() as u8,
                now.second() as u8,
                dow,
            )]
        }
        Cmd::AppType => vec![packet::set_app_type()],
        Cmd::Lock => vec![packet::lock_host()],
        Cmd::Pair => vec![packet::paired_host()],
        Cmd::Raw { hex } => vec![protocol::packet::parse_hex(hex)?],
        other => anyhow::bail!("internal: unhandled command {:?}", other),
    })
}

// ---------------------------------------------------------------------------

async fn cmd_scan(s: &mut Session) -> Result<()> {
    let devices = ble::scan(s.scan_time).await?;
    if devices.is_empty() {
        println!("No BLE devices found.");
        return Ok(());
    }
    println!(
        "{:<4} {:<20} {:<18} {:>9}  INFO",
        "#", "ADDRESS", "NAME", "RSSI"
    );
    for (index, d) in devices.iter().enumerate() {
        let info = if d.advertises_service {
            "controller (fff0)"
        } else {
            "-"
        };
        println!(
            "{:<4} {:<20} {:<18} {:>9}  {}",
            index,
            d.address,
            d.display_name(),
            format!("{} dBm", d.rssi),
            info
        );
    }
    Ok(())
}

async fn cmd_info(s: &mut Session) -> Result<()> {
    let device = s.device().await?;
    println!("Address : {}", device.address);
    println!("Advertised name : {}", device.display_name());
    println!("RSSI    : {} dBm", device.rssi);

    if s.dry_run {
        println!("(dry run: not connecting)");
        return Ok(());
    }

    let pace = s.pace;
    let verbose = s.verbose;
    let link = Link::connect(&device, pace, verbose).await?;
    tokio::time::sleep(Duration::from_millis(200)).await;
    if let Some(name) = link.gatt_name().await {
        println!("GAP name: {}", name);
    }
    // The model string lives in the characteristic's *initial* value, so it has
    // to be read before any command overwrites the controller's buffer.
    let info: DeviceInfo = link.device_info().await?;
    if info.model.is_empty() {
        println!("Model   : <not reported>");
    } else {
        println!("Model   : {}", info.model);
    }
    println!("Raw     : {}", parse::hex(&info.raw));
    link.disconnect().await;
    Ok(())
}

fn print_modes() -> Result<()> {
    println!("{:<4} {:<30} {:<32}", "HEX", "NAME", "LABEL");
    for m in modes::RGB_MODES {
        println!(
            "{:<4} {:<30} {:<32}",
            format!("{:02X}", m.value),
            m.name,
            m.label
        );
    }
    println!();
    println!("Mic rhythm styles:");
    for m in modes::MIC_RHYTHM_MODES {
        println!("  {:02X}  {:<24} {}", m.value, m.name, m.label);
    }
    Ok(())
}

fn print_scenes() -> Result<()> {
    println!("{:<4} {:<20} LABEL", "HEX", "NAME");
    for sc in modes::SCENES {
        println!(
            "{:<4} {:<20} {}",
            format!("{:02X}", sc.value),
            sc.name,
            sc.label
        );
    }
    Ok(())
}

async fn cmd_timer(s: &mut Session, cmd: TimerCmd) -> Result<()> {
    match cmd {
        TimerCmd::Get { slot } => {
            if s.dry_run {
                println!("{}", parse::hex(&packet::timer_query(slot)));
                return Ok(());
            }
            let pkt = packet::timer_query(slot);
            let link = s.link().await?;
            let reply = link.query(&pkt, ElKCmd::TimerSwitch.value()).await?;
            match TimerSlot::parse(&reply) {
                Some(t) => println!("slot {}: {}", slot, t),
                None => println!("slot {}: no timer programmed", slot),
            }
            Ok(())
        }
        TimerCmd::List => {
            if s.dry_run {
                for slot in 0..2 {
                    println!("{}", parse::hex(&packet::timer_query(slot)));
                }
                return Ok(());
            }
            for slot in 0..2 {
                let pkt = packet::timer_query(slot);
                let reply = {
                    let link = s.link().await?;
                    link.query(&pkt, ElKCmd::TimerSwitch.value()).await?
                };
                match TimerSlot::parse(&reply) {
                    Some(t) => println!("slot {}: {}", slot, t),
                    None => println!("slot {}: empty", slot),
                }
            }
            Ok(())
        }
        TimerCmd::Multi => {
            if s.dry_run {
                println!("{}", parse::hex(&packet::multi_timer_read()));
                return Ok(());
            }
            let pkt = packet::multi_timer_read();
            let link = s.link().await?;
            let reply = link.query(&pkt, ElKCmd::MultiTimerSetting.value()).await?;
            match protocol::MultiTimerTable::parse(&reply) {
                Some(t) => {
                    for (i, t) in t.timers.iter().enumerate() {
                        println!(
                            "{}: {:02}:{:02} days=0x{:02X} fn={} i1={:02X} i2={:02X} i3={:02X} lights={:02X}",
                            i, t.hour, t.minute, t.weekday_mask, t.function,
                            t.instruction1, t.instruction2, t.instruction3, t.lights
                        );
                    }
                }
                None => println!("no multi-timer table reported ({})", parse::hex(&reply)),
            }
            Ok(())
        }
        TimerCmd::Set(args) => {
            let (hour, minute) = parse_hhmm(&args.time)?;
            let on = match args.state.to_ascii_lowercase().as_str() {
                "on" | "1" | "true" => true,
                "off" | "0" | "false" => false,
                other => anyhow::bail!("state must be `on` or `off`, got {:?}", other),
            };
            let mask = match &args.days {
                Some(d) => parse_days(d)?,
                None => 0x7F,
            };
            let _ = args.slot;
            s.send_all(vec![packet::timer_set(hour, minute, on, mask)])
                .await
        }
    }
}

async fn cmd_party(s: &mut Session, bpm: u32, seconds: u64) -> Result<()> {
    let bpm = bpm.clamp(20, 600);
    let period = Duration::from_millis(60_000 / bpm as u64);
    let deadline = (seconds > 0).then(|| Instant::now() + Duration::from_secs(seconds));

    let palette = modes::PARTY_PALETTE;
    let mut step = 0usize;
    if s.dry_run {
        for (r, g, b) in palette {
            println!("{}", parse::hex(&packet::rgb_audio(*r, *g, *b)));
        }
        return Ok(());
    }

    let link = s.stream_link().await?;
    println!("Party mode: {} BPM. Press Ctrl+C to stop.", bpm);
    loop {
        let (r, g, b) = palette[step % palette.len()];
        link.send(&packet::rgb_audio(r, g, b)).await?;
        if step % 8 == 0 {
            let level = if (step / 8) % 2 == 0 { 255 } else { 96 };
            link.send(&packet::brightness(level)).await?;
        }
        step += 1;
        if let Some(d) = deadline {
            if Instant::now() >= d {
                break;
            }
        }
        tokio::time::sleep(period).await;
    }
    Ok(())
}

fn print_custom_effects() -> Result<()> {
    println!("{:<18} {:<34} DESCRIPTION", "NAME", "LABEL");
    for effect in effects::CUSTOM_EFFECTS {
        println!(
            "{:<18} {:<34} {}",
            effect.name, effect.label, effect.description
        );
    }
    println!();
    println!("You can also pass your own sequence, COLOUR:MILLISECONDS, comma separated:");
    println!("  lightsmart custom \"red:100,off:80,blue:100,off:80\" --seconds 30");
    println!();
    println!("Examples:");
    println!("  lightsmart custom police --seconds 30");
    println!("  lightsmart custom ambulance-eu --speed 1.5");
    println!("  lightsmart custom fire --fps 25");
    Ok(())
}

async fn cmd_custom(s: &mut Session, args: CustomArgs) -> Result<()> {
    if args.name.eq_ignore_ascii_case("list") || args.name == "?" {
        return print_custom_effects();
    }

    let builtin = effects::find(&args.name);
    let sequence = match builtin {
        Some(_) => None,
        None => Some(effects::parse_sequence(&args.name).map_err(|err| {
            anyhow!(
                "unknown custom effect {:?} ({err}; run `lightsmart custom list`)",
                args.name
            )
        })?),
    };

    let (label, description) = match builtin {
        Some(effect) => (effect.label.to_string(), effect.description.to_string()),
        None => (args.name.clone(), "inline sequence".to_string()),
    };
    let sample = |t: f32| match (builtin, &sequence) {
        (Some(effect), _) => (effect.pattern)(t),
        (None, Some(seq)) => seq.sample(t),
        (None, None) => effects::OFF,
    };

    let fps = args.fps.clamp(5, 60);
    let frame = Duration::from_millis(1000 / fps as u64);
    let speed = args.speed.clamp(0.05, 10.0);
    let deadline = (args.seconds > 0).then(|| Instant::now() + Duration::from_secs(args.seconds));

    if s.dry_run {
        // One second of frames, so the packet stream is visible without a lamp.
        for i in 0..fps {
            let t = (i as f32 / fps as f32) * speed;
            let (r, g, b) = sample(t);
            println!("{}", parse::hex(&packet::rgb_audio(r, g, b)));
        }
        return Ok(());
    }

    let link = s.stream_link().await?;
    println!(
        "{} — {}. {} FPS, speed x{:.2}. Press Ctrl+C to stop.",
        label, description, fps, speed
    );

    let start = Instant::now();
    let mut next = start;
    loop {
        let t = start.elapsed().as_secs_f32() * speed;
        let (r, g, b) = sample(t);
        link.send(&packet::rgb_audio(r, g, b)).await?;

        if let Some(d) = deadline {
            if Instant::now() >= d {
                break;
            }
        }

        next += frame;
        let now = Instant::now();
        if next > now {
            tokio::time::sleep(next - now).await;
        } else {
            // We are behind schedule; resynchronise instead of bursting.
            next = now;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Interactive shell
// ---------------------------------------------------------------------------

async fn interactive(s: &mut Session) -> Result<()> {
    println!("lightsmart interactive shell — type `help` for commands, `quit` to exit.");
    let stdin = tokio::io::stdin();
    let mut reader = tokio::io::BufReader::new(stdin);
    let mut line = String::new();
    loop {
        print!("lightsmart> ");
        std::io::stdout().flush().ok();
        line.clear();
        let n = tokio::io::AsyncBufReadExt::read_line(&mut reader, &mut line).await?;
        if n == 0 {
            break;
        }
        let input = line.trim().to_string();
        if input.is_empty() {
            continue;
        }
        if matches!(input.as_str(), "quit" | "exit" | "q") {
            break;
        }
        if let Err(e) = run_line(s, &input).await {
            eprintln!("error: {:#}", e);
        }
    }
    Ok(())
}

/// Split a command line into arguments, honouring single and double quotes.
fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for c in input.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                current.push(c);
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            has_token = true;
        } else if c.is_whitespace() {
            if has_token {
                tokens.push(std::mem::take(&mut current));
                has_token = false;
            }
        } else {
            current.push(c);
            has_token = true;
        }
    }
    if has_token {
        tokens.push(current);
    }
    tokens
}

async fn run_line(s: &mut Session, input: &str) -> Result<()> {
    let tokens = tokenize(input);
    if tokens.is_empty() {
        return Ok(());
    }
    let cmd = tokens[0].to_ascii_lowercase();
    let arg = |i: usize| -> Result<&str> {
        tokens
            .get(i)
            .map(String::as_str)
            .ok_or_else(|| anyhow!("`{}` needs more arguments", tokens[0]))
    };

    match cmd.as_str() {
        "help" | "?" => {
            println!(
                "on | off | toggle\n\
                 b <0-255>                brightness\n\
                 color <#hex|name>        static colour\n\
                 cct <warm> <cold>        white mix\n\
                 mono <0-255>             single colour channel\n\
                 mode <name|num>          built-in effect\n\
                 speed <0-255>            effect speed\n\
                 scene <name|num>         built-in scene\n\
                 mic <name|num>           microphone rhythm style\n\
                 sens <0-255>             microphone sensitivity\n\
                 music <name|num>         music rhythm style\n\
                 diy <#hex> [<#hex>...]   custom scene\n\
                 custom list              police/ambulance/fire strobes\n\
                 custom <name> [seconds]  run one (default 10 s)\n\
                 timer get <slot> | timer set <slot> HH:MM on|off [days]\n\
                 timer list | timer multi\n\
                 info | raw <hex> | sync | quit"
            );
            Ok(())
        }
        "on" => send_simple(s, vec![packet::power(true, 0)], Some(true)).await,
        "off" => send_simple(s, vec![packet::power(false, 0)], Some(false)).await,
        "toggle" => {
            let state = s
                .address()
                .and_then(|a| s.store.get_power(&a))
                .unwrap_or(false);
            send_simple(s, vec![packet::power(!state, 0)], Some(!state)).await
        }
        "b" | "brightness" => {
            let level: u8 = arg(1)?.parse().context("brightness")?;
            send_simple(s, vec![packet::brightness(level)], None).await
        }
        "color" | "colour" => {
            let (r, g, b) = parse_color(arg(1)?)?;
            send_simple(s, vec![packet::rgb(r, g, b)], None).await
        }
        "cct" => {
            let w: u8 = arg(1)?.parse().context("warm")?;
            let c: u8 = arg(2)?.parse().context("cold")?;
            send_simple(s, vec![packet::cct(w, c)], None).await
        }
        "mono" => {
            let v: u8 = arg(1)?.parse().context("level")?;
            send_simple(s, vec![packet::monochrome(v)], None).await
        }
        "mode" => {
            let m = RgbMode::parse(arg(1)?)?;
            send_simple(s, vec![packet::mode(m.value())], None).await
        }
        "speed" => {
            let v: u8 = arg(1)?.parse().context("speed")?;
            send_simple(s, vec![packet::speed(v)], None).await
        }
        "scene" => {
            let sc = Scene::parse(arg(1)?)?;
            send_simple(s, vec![packet::scene(sc.value())], None).await
        }
        "mic" => {
            let m = MicRhythmMode::parse(arg(1)?)?;
            send_simple(s, vec![packet::mic_rhythm_mode(m.value())], None).await
        }
        "sens" | "mic-sens" => {
            let v: u8 = arg(1)?.parse().context("sensitivity")?;
            send_simple(s, vec![packet::mic_sensitivity(v)], None).await
        }
        "music" => {
            let m = MicRhythmMode::parse(arg(1)?)?;
            send_simple(s, vec![packet::music_rhythm_mode(m.value())], None).await
        }
        "diy" => {
            let mut colors = Vec::new();
            for t in &tokens[1..] {
                colors.push(parse_color(t)?);
            }
            if colors.is_empty() {
                anyhow::bail!("usage: diy <#hex> [<#hex>...]");
            }
            send_simple(s, vec![packet::diy(255, 50, 0, false, &colors)], None).await
        }
        "info" => {
            if s.dry_run {
                println!("(dry run)");
                return Ok(());
            }
            let link = s.link().await?;
            if let Some(name) = link.gatt_name().await {
                println!("GAP name: {}", name);
            }
            let info = link.device_info().await?;
            println!("Model: {}", info.model);
            println!("Raw  : {}", parse::hex(&info.raw));
            Ok(())
        }
        "raw" => {
            let bytes = protocol::packet::parse_hex(arg(1)?)?;
            send_simple(s, vec![bytes], None).await
        }
        "sync" | "sync-time" => {
            use chrono::{Datelike, Local, Timelike};
            let now = Local::now();
            let dow = now.weekday().num_days_from_sunday() as u8;
            send_simple(
                s,
                vec![packet::data_time(
                    now.hour() as u8,
                    now.minute() as u8,
                    now.second() as u8,
                    dow,
                )],
                None,
            )
            .await
        }
        "custom" => {
            if tokens.len() < 2 || tokens[1].eq_ignore_ascii_case("list") {
                return print_custom_effects();
            }
            let name = tokens[1].to_string();
            let seconds = match tokens.get(2) {
                Some(s) => s.parse::<u64>().context("seconds")?,
                None => 10,
            };
            cmd_custom(
                s,
                CustomArgs {
                    name,
                    seconds,
                    speed: 1.0,
                    fps: 30,
                },
            )
            .await
        }
        "timer" => {
            let sub = arg(1)?;
            match sub {
                "get" => {
                    let slot: u8 = arg(2)?.parse().context("slot")?;
                    cmd_timer(s, TimerCmd::Get { slot }).await
                }
                "list" => cmd_timer(s, TimerCmd::List).await,
                "multi" => cmd_timer(s, TimerCmd::Multi).await,
                "set" => {
                    let slot: u8 = arg(2)?.parse().context("slot")?;
                    let time = arg(3)?.to_string();
                    let state = arg(4)?.to_string();
                    let days = tokens.get(5).map(|d| d.to_string());
                    cmd_timer(
                        s,
                        TimerCmd::Set(TimerSetArgs {
                            slot,
                            time,
                            state,
                            days,
                        }),
                    )
                    .await
                }
                other => Err(anyhow!("unknown timer subcommand {:?}", other)),
            }
        }
        other => Err(anyhow!("unknown command {:?} (type `help`)", other)),
    }
}

async fn send_simple(
    s: &mut Session,
    packets: Vec<Vec<u8>>,
    power_state: Option<bool>,
) -> Result<()> {
    if s.dry_run {
        for p in &packets {
            println!("{}", parse::hex(p));
        }
        return Ok(());
    }
    // make sure the device is resolved so the state store has an address
    let _ = s.device().await?;
    s.send_all(packets).await?;
    if let (Some(on), Some(addr)) = (power_state, s.address()) {
        s.store.set_power(&addr, on);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_handles_quotes_and_spaces() {
        assert_eq!(tokenize("custom police"), ["custom", "police"]);
        assert_eq!(
            tokenize(r#"custom "red:100, off:80" 10"#),
            ["custom", "red:100, off:80", "10"]
        );
        assert_eq!(tokenize("  'a b'  c  "), ["a b", "c"]);
        assert!(tokenize("   ").is_empty());
    }

    #[test]
    fn custom_sequence_parses_through_effects() {
        let seq = effects::parse_sequence("red:100,off:80,blue:100,off:80").unwrap();
        assert_eq!(seq.total_ms(), 360);
        assert_eq!(seq.sample(0.05), effects::RED);
        assert_eq!(seq.sample(0.15), effects::OFF);
        assert_eq!(seq.sample(0.25), effects::BLUE);
    }
}
