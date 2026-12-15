//! `lightsmart-gui` – desktop UI for ELK-BLEDOM / LightsSmart controllers.
//!
//! The UI never talks to Bluetooth directly: a worker thread owns the GATT
//! connection and the UI sends it small requests. That keeps the window
//! responsive while scanning, connecting or streaming effect frames.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;

use lightsmart::ble::{self, Link, ScannedDevice, Selector};
use lightsmart::effects;
use lightsmart::protocol::{
    self, modes, packet, parse, DeviceInfo, ElKCmd, MicRhythmMode, RgbMode, Scene, TimerSlot,
};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1040.0, 760.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title("LightSmart"),
        ..Default::default()
    };
    eframe::run_native(
        "LightSmart",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

// ---------------------------------------------------------------------------
// Worker protocol
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum Req {
    Scan { seconds: u64 },
    Connect(String),
    Disconnect,
    Send(Vec<Vec<u8>>),
    Info,
    TimerGet(u8),
}

#[derive(Debug, Clone)]
struct Dev {
    address: String,
    name: Option<String>,
    rssi: i16,
    advertises_service: bool,
}

impl Dev {
    fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or("<unnamed>")
    }
}

#[derive(Debug)]
enum Evt {
    Log(String),
    Devices(Vec<Dev>),
    Connected {
        address: String,
        gap: Option<String>,
        model: Option<String>,
    },
    Disconnected,
    Info(DeviceInfo),
    Timer {
        slot: u8,
        value: Option<TimerSlot>,
    },
    Error(String),
}

fn spawn_worker() -> (Sender<Req>, Receiver<Evt>) {
    let (req_tx, req_rx) = channel::<Req>();
    let (evt_tx, evt_rx) = channel::<Evt>();

    std::thread::Builder::new()
        .name("lightsmart-ble".into())
        .spawn(move || worker_loop(req_rx, evt_tx))
        .expect("spawning the BLE worker thread");

    (req_tx, evt_rx)
}

fn worker_loop(req_rx: Receiver<Req>, evt_tx: Sender<Evt>) {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            let _ = evt_tx.send(Evt::Error(format!("async runtime: {err}")));
            return;
        }
    };

    let log = |msg: String| {
        let _ = evt_tx.send(Evt::Log(msg));
    };

    let mut devices: Vec<ScannedDevice> = Vec::new();
    let mut link: Option<Link> = None;

    while let Ok(req) = req_rx.recv() {
        match req {
            Req::Scan { seconds } => {
                log(format!("scanning for {} s…", seconds));
                match rt.block_on(ble::scan(Duration::from_secs(seconds.max(1)))) {
                    Ok(found) => {
                        let listed: Vec<Dev> = found
                            .iter()
                            .map(|d| Dev {
                                address: d.address.clone(),
                                name: d.name.clone(),
                                rssi: d.rssi,
                                advertises_service: d.advertises_service,
                            })
                            .collect();
                        log(format!("found {} device(s)", listed.len()));
                        devices = found;
                        let _ = evt_tx.send(Evt::Devices(listed));
                    }
                    Err(err) => {
                        let _ = evt_tx.send(Evt::Error(format!("scan failed: {err}")));
                    }
                }
            }

            Req::Connect(address) => {
                if link.is_some() {
                    if let Some(l) = link.take() {
                        rt.block_on(async { l.disconnect().await });
                    }
                }
                if devices.is_empty() {
                    log("no scan results yet – scanning first".into());
                    if let Ok(found) = rt.block_on(ble::scan(Duration::from_secs(4))) {
                        devices = found;
                    }
                }
                let dev = devices
                    .iter()
                    .find(|d| d.address.eq_ignore_ascii_case(&address))
                    .cloned();
                let dev = match dev {
                    Some(d) => d,
                    None => {
                        log("device not in the scan list – rescanning".into());
                        match rt.block_on(ble::select(
                            &Selector::Address(address.clone()),
                            Duration::from_secs(4),
                        )) {
                            Ok(d) => d,
                            Err(err) => {
                                let _ = evt_tx.send(Evt::Error(format!("connect failed: {err}")));
                                continue;
                            }
                        }
                    }
                };

                log(format!("connecting to {}…", dev.address));
                match rt.block_on(Link::connect(&dev, Duration::from_millis(120), false)) {
                    Ok(l) => {
                        let gap = rt.block_on(l.gatt_name());
                        // Read the model before any command clobbers the buffer.
                        let model = rt
                            .block_on(l.device_info())
                            .ok()
                            .map(|i| i.model)
                            .filter(|m| !m.is_empty());
                        link = Some(l);
                        let _ = evt_tx.send(Evt::Connected {
                            address: dev.address.clone(),
                            gap,
                            model,
                        });
                        log("connected".into());
                    }
                    Err(err) => {
                        let _ = evt_tx.send(Evt::Error(format!("connect failed: {err}")));
                    }
                }
            }

            Req::Disconnect => {
                if let Some(l) = link.take() {
                    rt.block_on(async { l.disconnect().await });
                    let _ = evt_tx.send(Evt::Disconnected);
                    log("disconnected".into());
                }
            }

            Req::Send(packets) => {
                let Some(l) = link.as_ref() else {
                    let _ = evt_tx.send(Evt::Error("not connected".into()));
                    continue;
                };
                for p in packets {
                    if let Err(err) = rt.block_on(l.send(&p)) {
                        let _ = evt_tx.send(Evt::Error(format!("{err}")));
                        break;
                    }
                }
            }

            Req::Info => {
                if let Some(l) = link.as_ref() {
                    match rt.block_on(l.device_info()) {
                        Ok(info) => {
                            let _ = evt_tx.send(Evt::Info(info));
                        }
                        Err(err) => {
                            let _ = evt_tx.send(Evt::Error(format!("{err}")));
                        }
                    }
                }
            }

            Req::TimerGet(slot) => match link.as_ref() {
                Some(l) => {
                    let pkt = packet::timer_query(slot);
                    match rt.block_on(l.query(&pkt, ElKCmd::TimerSwitch.value())) {
                        Ok(reply) => {
                            let _ = evt_tx.send(Evt::Timer {
                                slot,
                                value: TimerSlot::parse(&reply),
                            });
                        }
                        Err(err) => {
                            let _ = evt_tx.send(Evt::Error(format!("{err}")));
                        }
                    }
                }
                None => {
                    let _ = evt_tx.send(Evt::Error("not connected".into()));
                }
            },
        }
    }
}

// ---------------------------------------------------------------------------
// UI
// ---------------------------------------------------------------------------

struct Anim {
    next: Instant,
    start: Instant,
    stop_at: Option<Instant>,
    kind: AnimKind,
}

enum AnimKind {
    Party {
        bpm: u32,
        step: usize,
    },
    Custom {
        effect: &'static effects::CustomEffect,
        speed: f32,
    },
}

struct App {
    tx: Sender<Req>,
    rx: Receiver<Evt>,

    devices: Vec<Dev>,
    selected: usize,
    connected: Option<String>,
    gap_name: Option<String>,
    model: Option<String>,
    busy: bool,
    log: Vec<String>,

    scan_seconds: u64,
    power_on: bool,
    brightness: u8,
    color: egui::Color32,
    warm: u8,
    cold: u8,
    mono: u8,
    speed: u8,
    mic_sens: u8,
    music_mode: bool,
    active_mode: Option<u8>,

    diy_colors: Vec<egui::Color32>,
    diy_light: u8,
    diy_speed: u8,
    diy_effect: u8,
    diy_save: bool,

    timer_slot: u8,
    timer_hour: u8,
    timer_minute: u8,
    timer_on: bool,
    timer_days: [bool; 7],
    timer_reply: Option<String>,

    raw_hex: String,
    anim: Option<Anim>,
    custom_speed: f32,

    #[cfg(feature = "audio")]
    mic: Option<lightsmart::audio::MicCapture>,
    #[cfg(feature = "audio")]
    mic_level: f32,
    #[cfg(feature = "audio")]
    mic_hue: f32,
    #[cfg(feature = "audio")]
    mic_threshold: f32,
    #[cfg(feature = "audio")]
    mic_next: Instant,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(20, 22, 28);
        visuals.window_fill = egui::Color32::from_rgb(26, 29, 36);
        cc.egui_ctx.set_visuals(visuals);

        let (tx, rx) = spawn_worker();

        let mut app = Self {
            tx,
            rx,
            devices: Vec::new(),
            selected: 0,
            connected: None,
            gap_name: None,
            model: None,
            busy: false,
            log: Vec::new(),
            scan_seconds: 4,
            power_on: false,
            brightness: 200,
            color: egui::Color32::from_rgb(120, 90, 255),
            warm: 255,
            cold: 255,
            mono: 128,
            speed: 80,
            mic_sens: 128,
            music_mode: false,
            active_mode: None,
            diy_colors: vec![
                egui::Color32::from_rgb(255, 0, 0),
                egui::Color32::from_rgb(0, 90, 255),
            ],
            diy_light: 255,
            diy_speed: 50,
            diy_effect: 1,
            diy_save: false,
            timer_slot: 0,
            timer_hour: 22,
            timer_minute: 0,
            timer_on: true,
            timer_days: [true; 7],
            timer_reply: None,
            raw_hex: String::new(),
            anim: None,
            custom_speed: 1.0,
            #[cfg(feature = "audio")]
            mic: None,
            #[cfg(feature = "audio")]
            mic_level: 0.0,
            #[cfg(feature = "audio")]
            mic_hue: 0.0,
            #[cfg(feature = "audio")]
            mic_threshold: 0.02,
            #[cfg(feature = "audio")]
            mic_next: Instant::now(),
        };
        app.request_scan();
        app
    }

    fn log(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        self.log.push(msg);
        if self.log.len() > 300 {
            self.log.remove(0);
        }
    }

    fn request_scan(&mut self) {
        self.busy = true;
        let _ = self.tx.send(Req::Scan {
            seconds: self.scan_seconds,
        });
    }

    fn connect_selected(&mut self) {
        let Some(dev) = self.devices.get(self.selected) else {
            self.log("no device selected – press Scan first");
            return;
        };
        self.busy = true;
        let _ = self.tx.send(Req::Connect(dev.address.clone()));
    }

    fn require_link(&mut self) -> bool {
        if self.connected.is_none() {
            self.log("connect to a device first");
            false
        } else {
            true
        }
    }

    fn send_packets(&mut self, label: &str, packets: Vec<Vec<u8>>) {
        if !self.require_link() {
            return;
        }
        let shown = packets
            .iter()
            .map(|p| parse::hex(p))
            .collect::<Vec<_>>()
            .join(" | ");
        self.log(format!("→ {label}: {shown}"));
        let _ = self.tx.send(Req::Send(packets));
    }

    fn drain_events(&mut self) {
        while let Ok(evt) = self.rx.try_recv() {
            match evt {
                Evt::Log(msg) => self.log(msg),
                Evt::Devices(list) => {
                    self.busy = false;
                    self.devices = list;
                    if self.selected >= self.devices.len() {
                        self.selected = 0;
                    }
                }
                Evt::Connected {
                    address,
                    gap,
                    model,
                } => {
                    self.busy = false;
                    self.connected = Some(address);
                    self.gap_name = gap;
                    self.model = model;
                }
                Evt::Disconnected => {
                    self.busy = false;
                    self.connected = None;
                    self.gap_name = None;
                }
                Evt::Info(info) => {
                    self.model = Some(info.model);
                    self.log(format!("info: {}", parse::hex(&info.raw)));
                }
                Evt::Timer { slot, value } => {
                    self.timer_reply = Some(format!(
                        "slot {}: {}",
                        slot,
                        value
                            .map(|t| t.to_string())
                            .unwrap_or_else(|| "empty".into())
                    ));
                }
                Evt::Error(msg) => {
                    self.busy = false;
                    self.log(format!("error: {msg}"));
                }
            }
        }
    }

    fn start_party(&mut self) {
        if !self.require_link() {
            return;
        }
        self.log("beat party started");
        self.anim = Some(Anim {
            start: Instant::now(),
            next: Instant::now(),
            stop_at: None,
            kind: AnimKind::Party { bpm: 120, step: 0 },
        });
    }

    fn start_custom(&mut self, effect: &'static effects::CustomEffect) {
        if !self.require_link() {
            return;
        }
        self.log(format!(
            "custom effect {} — {}",
            effect.name, effect.description
        ));
        self.anim = Some(Anim {
            start: Instant::now(),
            next: Instant::now(),
            stop_at: None,
            kind: AnimKind::Custom {
                effect,
                speed: self.custom_speed,
            },
        });
    }

    fn stop_anim(&mut self) {
        if self.anim.take().is_some() {
            self.log("animation stopped");
        }
    }

    fn running_custom(&self) -> Option<&'static str> {
        match &self.anim {
            Some(Anim {
                kind: AnimKind::Custom { effect, .. },
                ..
            }) => Some(effect.name),
            _ => None,
        }
    }

    /// Drive the active animation (party or a custom strobe) at its own rate.
    fn drive_anim(&mut self, ctx: &egui::Context) {
        let mut finished = false;
        let mut frame: Option<(u8, u8, u8)> = None;
        let custom_speed = self.custom_speed;

        if let Some(anim) = self.anim.as_mut() {
            let now = Instant::now();
            if anim.stop_at.map(|stop| now >= stop).unwrap_or(false) {
                finished = true;
            } else if now >= anim.next {
                let start = anim.start;
                let (rgb, wait) = match &mut anim.kind {
                    AnimKind::Party { bpm, step } => {
                        let (r, g, b) = modes::PARTY_PALETTE[*step % modes::PARTY_PALETTE.len()];
                        *step += 1;
                        (
                            (r, g, b),
                            Duration::from_millis(60_000 / (*bpm).max(20) as u64),
                        )
                    }
                    AnimKind::Custom { effect, speed } => {
                        *speed = custom_speed;
                        let t = start.elapsed().as_secs_f32() * *speed;
                        (
                            (effect.pattern)(t),
                            Duration::from_millis(effects::FRAME_MS),
                        )
                    }
                };
                anim.next = now + wait;
                frame = Some(rgb);
            }
        }

        if let Some((r, g, b)) = frame {
            self.color = egui::Color32::from_rgb(r, g, b);
            let _ = self.tx.send(Req::Send(vec![packet::rgb_audio(r, g, b)]));
        }
        if finished {
            self.anim = None;
            self.log("animation stopped");
        }
        if self.anim.is_some() {
            ctx.request_repaint_after(Duration::from_millis(10));
        }
    }

    /// Stream audio-reactive frames while the microphone is running.
    #[cfg(feature = "audio")]
    fn drive_mic(&mut self, ctx: &egui::Context) {
        let Some(raw) = self.mic.as_ref().map(|m| m.level()) else {
            return;
        };
        self.mic_level = self.mic_level * 0.65 + raw * 0.35;

        if self.connected.is_some() && Instant::now() >= self.mic_next {
            self.mic_next = Instant::now() + Duration::from_millis(50);
            let level = self.mic_level.max(0.05);
            self.mic_hue = (self.mic_hue + 12.0 + level * 220.0) % 360.0;
            let (r, g, b) =
                lightsmart::audio::hsv_to_rgb(self.mic_hue, 1.0, level.clamp(0.05, 1.0));
            self.color = egui::Color32::from_rgb(r, g, b);
            let _ = self.tx.send(Req::Send(vec![packet::rgb_audio(r, g, b)]));
        }
        ctx.request_repaint_after(Duration::from_millis(20));
    }

    // -- panels ------------------------------------------------------------

    fn device_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Device");
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.label("Scan time");
            ui.add(
                egui::DragValue::new(&mut self.scan_seconds)
                    .range(1..=20)
                    .suffix(" s"),
            );
            if ui.button("Scan").clicked() {
                self.request_scan();
            }
        });

        egui::ComboBox::from_id_salt("device-picker")
            .width(ui.available_width() - 8.0)
            .selected_text(match self.devices.get(self.selected) {
                Some(d) => format!("{}  {}", d.address, d.display_name()),
                None => "no devices".into(),
            })
            .show_ui(ui, |ui| {
                for (i, d) in self.devices.iter().enumerate() {
                    let label = format!(
                        "{}  {}  {} dBm{}",
                        d.address,
                        d.display_name(),
                        d.rssi,
                        if d.advertises_service { "  •" } else { "" }
                    );
                    ui.selectable_value(&mut self.selected, i, label);
                }
            });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if self.connected.is_some() {
                if ui.button("Disconnect").clicked() {
                    let _ = self.tx.send(Req::Disconnect);
                }
                ui.colored_label(egui::Color32::from_rgb(120, 220, 120), "connected");
            } else if ui.button("Connect").clicked() {
                self.connect_selected();
            }
            if self.busy {
                ui.spinner();
            }
        });

        if let Some(addr) = &self.connected {
            ui.label(egui::RichText::new(addr).monospace().weak());
        }
        if let Some(name) = &self.gap_name {
            ui.label(format!("GAP: {name}"));
        }
        if let Some(model) = &self.model {
            ui.label(format!("Model: {model}"));
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);

        ui.heading("Power");
        ui.horizontal(|ui| {
            if ui
                .add_sized([100.0, 34.0], egui::Button::new("On"))
                .clicked()
            {
                self.power_on = true;
                self.send_packets("power on", vec![packet::power(true, 0)]);
            }
            if ui
                .add_sized([100.0, 34.0], egui::Button::new("Off"))
                .clicked()
            {
                self.power_on = false;
                self.send_packets("power off", vec![packet::power(false, 0)]);
            }
        });
        let _ = self.power_on;

        ui.add_space(6.0);
        ui.add(
            egui::Slider::new(&mut self.brightness, 0..=255)
                .text("Brightness")
                .clamping(egui::SliderClamping::Always),
        )
        .drag_stopped()
        .then(|| {
            self.send_packets("brightness", vec![packet::brightness(self.brightness)]);
        });
        if ui.button("Apply brightness").clicked() {
            self.send_packets("brightness", vec![packet::brightness(self.brightness)]);
        }

        ui.add_space(6.0);
        ui.label("Colour");
        ui.horizontal(|ui| {
            ui.color_edit_button_srgba(&mut self.color);
            if ui.button("Apply").clicked() {
                let (r, g, b) = rgb_of(self.color);
                self.send_packets("colour", vec![packet::rgb(r, g, b)]);
            }
            if ui.button("Audio-tagged").clicked() {
                let (r, g, b) = rgb_of(self.color);
                self.send_packets("colour (audio)", vec![packet::rgb_audio(r, g, b)]);
            }
        });

        ui.add_space(6.0);
        ui.label("Warm / cool white");
        ui.add(egui::Slider::new(&mut self.warm, 0..=255).text("warm"));
        ui.add(egui::Slider::new(&mut self.cold, 0..=255).text("cool"));
        if ui.button("Apply white mix").clicked() {
            self.send_packets("cct", vec![packet::cct(self.warm, self.cold)]);
        }

        ui.add(egui::Slider::new(&mut self.mono, 0..=255).text("single channel"));
        if ui.button("Apply single channel").clicked() {
            self.send_packets("mono", vec![packet::monochrome(self.mono)]);
        }
    }

    fn effect_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Effects");
        ui.add_space(4.0);
        ui.add(egui::Slider::new(&mut self.speed, 0..=255).text("Speed"));
        if ui.button("Apply speed").clicked() {
            self.send_packets("speed", vec![packet::speed(self.speed)]);
        }
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt("effects")
            .max_height(260.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for m in modes::RGB_MODES {
                        let selected = self.active_mode == Some(m.value);
                        if ui
                            .add(
                                egui::Button::new(m.label)
                                    .min_size(egui::vec2(150.0, 30.0))
                                    .selected(selected),
                            )
                            .on_hover_text(format!("{} ({:#04X})", m.name, m.value))
                            .clicked()
                        {
                            self.active_mode = Some(m.value);
                            self.send_packets("effect", vec![packet::mode(m.value)]);
                        }
                    }
                });
            });

        ui.add_space(8.0);
        ui.heading("Custom strobes");
        ui.label(
            egui::RichText::new(
                "Client-side effects streamed as colour frames: police, ambulance, fire and beacons.",
            )
            .weak()
            .size(11.0),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.custom_speed, 0.25..=4.0)
                    .text("Custom speed")
                    .fixed_decimals(2),
            );
        });
        let running = self.running_custom();
        if running.is_some() && ui.button("Stop custom effect").clicked() {
            self.stop_anim();
        }
        egui::ScrollArea::vertical()
            .id_salt("custom")
            .max_height(190.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for effect in effects::CUSTOM_EFFECTS {
                        let selected = running == Some(effect.name);
                        if ui
                            .add(
                                egui::Button::new(effect.label)
                                    .min_size(egui::vec2(185.0, 30.0))
                                    .selected(selected),
                            )
                            .on_hover_text(effect.description)
                            .clicked()
                        {
                            self.start_custom(effect);
                        }
                    }
                });
            });

        ui.add_space(8.0);
        ui.heading("Scenes");
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("scenes")
            .max_height(150.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for s in modes::SCENES {
                        if ui
                            .add(egui::Button::new(s.label).min_size(egui::vec2(120.0, 28.0)))
                            .on_hover_text(format!("{} ({})", s.name, s.value))
                            .clicked()
                        {
                            self.send_packets("scene", vec![packet::scene(s.value)]);
                        }
                    }
                });
            });
    }

    fn rhythm_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Microphone & music");
        ui.add_space(4.0);
        ui.add(egui::Slider::new(&mut self.mic_sens, 0..=255).text("Sensitivity"));
        if ui.button("Apply sensitivity").clicked() {
            self.send_packets(
                "mic sensitivity",
                vec![packet::mic_sensitivity(self.mic_sens)],
            );
        }

        ui.add_space(4.0);
        ui.checkbox(
            &mut self.music_mode,
            "Use phone-playback rhythm (selector 5)",
        );
        ui.horizontal_wrapped(|ui| {
            for m in modes::MIC_RHYTHM_MODES {
                if ui
                    .add(egui::Button::new(m.label).min_size(egui::vec2(140.0, 28.0)))
                    .clicked()
                {
                    let pkt = if self.music_mode {
                        packet::music_rhythm_mode(m.value)
                    } else {
                        packet::mic_rhythm_mode(m.value)
                    };
                    self.send_packets("rhythm mode", vec![pkt]);
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let party_running = matches!(
                &self.anim,
                Some(Anim {
                    kind: AnimKind::Party { .. },
                    ..
                })
            );
            if party_running {
                if ui.button("Stop party").clicked() {
                    self.stop_anim();
                }
            } else if ui.button("Start beat party").clicked() {
                self.start_party();
            }
            if let Some(Anim {
                kind: AnimKind::Party { bpm, .. },
                ..
            }) = &mut self.anim
            {
                ui.add(egui::DragValue::new(bpm).range(20..=600).suffix(" BPM"));
            }
        });

        #[cfg(feature = "audio")]
        self.mic_panel(ui);
    }

    #[cfg(feature = "audio")]
    fn mic_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        ui.heading("PC microphone");
        ui.add(
            egui::Slider::new(&mut self.mic_threshold, 0.0..=0.3)
                .text("Threshold")
                .fixed_decimals(2),
        );

        if self.mic.is_some() {
            ui.add(
                egui::ProgressBar::new(self.mic_level.clamp(0.0, 1.0))
                    .show_percentage()
                    .desired_width(220.0),
            );
            if ui.button("Stop microphone").clicked() {
                self.mic = None;
                self.log("microphone stopped");
            }
        } else if ui.button("Start microphone").clicked() {
            match lightsmart::audio::MicCapture::start() {
                Ok(mic) => {
                    self.mic = Some(mic);
                    self.mic_hue = 0.0;
                    self.log("microphone started");
                }
                Err(err) => self.log(format!("microphone: {err:#}")),
            }
        }
        ui.label(
            egui::RichText::new("Turns loudness into colour and streams audio frames.")
                .weak()
                .size(11.0),
        );
    }

    fn diy_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("DIY scene");
        ui.add_space(4.0);
        ui.add(egui::Slider::new(&mut self.diy_light, 0..=255).text("Light"));
        ui.add(egui::Slider::new(&mut self.diy_speed, 0..=255).text("Speed"));
        ui.add(egui::Slider::new(&mut self.diy_effect, 0..=6).text("Effect"));
        ui.checkbox(&mut self.diy_save, "Store on the controller");

        ui.horizontal_wrapped(|ui| {
            for c in &mut self.diy_colors {
                ui.color_edit_button_srgba(c);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("+ add colour").clicked() && self.diy_colors.len() < 16 {
                self.diy_colors.push(egui::Color32::from_rgb(255, 255, 255));
            }
            if ui.button("− remove").clicked() && self.diy_colors.len() > 1 {
                self.diy_colors.pop();
            }
            if ui.button("Apply DIY").clicked() {
                let colors: Vec<(u8, u8, u8)> =
                    self.diy_colors.iter().map(|c| rgb_of(*c)).collect();
                self.send_packets(
                    "diy",
                    vec![packet::diy(
                        self.diy_light,
                        self.diy_speed,
                        self.diy_effect,
                        self.diy_save,
                        &colors,
                    )],
                );
            }
        });
    }

    fn timer_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Timer");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Slot");
            ui.add(egui::DragValue::new(&mut self.timer_slot).range(0..=1));
            if ui.button("Read").clicked() {
                let _ = self.tx.send(Req::TimerGet(self.timer_slot));
            }
        });
        if let Some(reply) = &self.timer_reply {
            ui.label(egui::RichText::new(reply).monospace());
        }

        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut self.timer_hour)
                    .range(0..=23)
                    .suffix(" h"),
            );
            ui.add(
                egui::DragValue::new(&mut self.timer_minute)
                    .range(0..=59)
                    .suffix(" min"),
            );
            ui.checkbox(&mut self.timer_on, "switch on");
        });

        ui.horizontal_wrapped(|ui| {
            const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
            for (i, day) in DAYS.iter().enumerate() {
                ui.checkbox(&mut self.timer_days[i], *day);
            }
        });

        if ui.button("Program timer").clicked() {
            let mut mask = 0u8;
            for (i, on) in self.timer_days.iter().enumerate() {
                if *on {
                    mask |= 1 << i;
                }
            }
            self.send_packets(
                "timer set",
                vec![packet::timer_set(
                    self.timer_hour,
                    self.timer_minute,
                    self.timer_on,
                    mask,
                )],
            );
        }
    }

    fn misc_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Maintenance");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Read info").clicked() {
                let _ = self.tx.send(Req::Info);
            }
            if ui.button("Sync clock").clicked() {
                use chrono::{Datelike, Local, Timelike};
                let now = Local::now();
                let dow = now.weekday().num_days_from_sunday() as u8;
                self.send_packets(
                    "sync clock",
                    vec![packet::data_time(
                        now.hour() as u8,
                        now.minute() as u8,
                        now.second() as u8,
                        dow,
                    )],
                );
            }
            if ui.button("Register app type").clicked() {
                self.send_packets("app type", vec![packet::set_app_type()]);
            }
        });

        ui.horizontal(|ui| {
            ui.label("Raw");
            ui.add(
                egui::TextEdit::singleline(&mut self.raw_hex)
                    .hint_text("7E 07 04 FF 00 01 02 01 EF")
                    .desired_width(320.0),
            );
            if ui.button("Send").clicked() {
                match protocol::packet::parse_hex(&self.raw_hex) {
                    Ok(bytes) => self.send_packets("raw", vec![bytes]),
                    Err(err) => self.log(format!("bad hex: {err}")),
                }
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drain_events();
        self.drive_anim(ui.ctx());
        #[cfg(feature = "audio")]
        self.drive_mic(ui.ctx());

        egui::Panel::left("controls")
            .resizable(true)
            .default_size(320.0)
            .min_size(280.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.device_panel(ui);
                        ui.add_space(10.0);
                        self.rhythm_panel(ui);
                        ui.add_space(10.0);
                        ui.separator();
                        self.timer_panel(ui);
                        ui.add_space(10.0);
                        ui.separator();
                        self.misc_panel(ui);
                    });
            });

        egui::Panel::bottom("log")
            .resizable(true)
            .default_size(170.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Log");
                    if ui.small_button("clear").clicked() {
                        self.log.clear();
                    }
                });
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in &self.log {
                            ui.label(egui::RichText::new(line).monospace().size(12.0));
                        }
                    });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.effect_panel(ui);
                    ui.add_space(10.0);
                    ui.separator();
                    self.diy_panel(ui);
                });
        });
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn rgb_of(c: egui::Color32) -> (u8, u8, u8) {
    let [r, g, b, _] = c.to_array();
    (r, g, b)
}

// Keep the parser types referenced so the module compiles even when the UI
// stops using one of them directly.
#[allow(dead_code)]
fn _type_anchors(_: RgbMode, _: Scene, _: MicRhythmMode) {}
