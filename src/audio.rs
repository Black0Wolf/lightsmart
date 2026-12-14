//! Microphone-reactive mode (`--features audio`).
//!
//! Captures the default audio input, turns the signal level into a colour and
//! streams it to the controller with the app's audio-tagged colour frame.
//! This is the cross-platform equivalent of the app's "music" mode: the phone
//! (or in this case the computer) is the microphone, the light just follows.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};

use crate::ble::{self, Link};
use crate::cli::{selector, Cli};
use crate::protocol::packet;

/// Level in thousandths of full scale.
type SharedLevel = Arc<AtomicU32>;

/// A running capture stream plus its most recent RMS level.
///
/// Used by both the CLI `audio` command and the GUI's microphone panel.
pub struct MicCapture {
    _stream: Stream,
    level: SharedLevel,
}

impl MicCapture {
    /// Open the default input device and start measuring its level.
    pub fn start() -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| anyhow!("no audio input device found"))?;
        let supported = device
            .default_input_config()
            .context("querying the default input configuration")?;
        let sample_format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();

        let level: SharedLevel = Arc::new(AtomicU32::new(0));
        let err_fn = |e| eprintln!("audio stream error: {}", e);

        let stream = match sample_format {
            SampleFormat::F32 => {
                let level = level.clone();
                device.build_input_stream(
                    &config,
                    move |data: &[f32], _: &_| level.store(rms_f32(data), Ordering::Relaxed),
                    err_fn,
                    None,
                )?
            }
            SampleFormat::I16 => {
                let level = level.clone();
                device.build_input_stream(
                    &config,
                    move |data: &[i16], _: &_| {
                        let floats: Vec<f32> = data.iter().map(|s| *s as f32 / 32768.0).collect();
                        level.store(rms_f32(&floats), Ordering::Relaxed)
                    },
                    err_fn,
                    None,
                )?
            }
            SampleFormat::U16 => {
                let level = level.clone();
                device.build_input_stream(
                    &config,
                    move |data: &[u16], _: &_| {
                        let floats: Vec<f32> = data
                            .iter()
                            .map(|s| (*s as f32 - 32768.0) / 32768.0)
                            .collect();
                        level.store(rms_f32(&floats), Ordering::Relaxed)
                    },
                    err_fn,
                    None,
                )?
            }
            other => return Err(anyhow!("unsupported input sample format: {:?}", other)),
        };
        stream.play().context("starting audio capture")?;
        Ok(Self {
            _stream: stream,
            level,
        })
    }

    /// Current signal level, `0.0..=1.0`.
    pub fn level(&self) -> f32 {
        self.level.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

pub fn run_blocking(cli: &Cli) -> Result<()> {
    let args = match &cli.command {
        crate::cli::Cmd::Audio(a) => a,
        _ => return Err(anyhow!("not an audio command")),
    };

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("building a Tokio runtime")?;

    if cli.dry_run {
        println!("(dry run: would stream audio-reactive colour frames)");
        return Ok(());
    }

    let sel = selector(cli);
    let scan_time = Duration::from_secs(cli.scan_seconds);
    let device = rt.block_on(ble::select(&sel, scan_time))?;
    let link = rt.block_on(Link::connect(
        &device,
        Duration::from_millis(cli.pace.min(40)),
        cli.verbose,
    ))?;

    let mic = MicCapture::start()?;

    println!(
        "Audio-reactive mode on {}. Play something! Ctrl+C to stop.",
        device.address
    );

    let fps = args.fps.clamp(1, 60);
    let frame = Duration::from_millis(1000 / fps as u64);
    let deadline = (args.seconds > 0).then(|| Instant::now() + Duration::from_secs(args.seconds));

    let mut smoothed = 0.0f32;
    let mut hue_acc = 0.0f32;
    let mut last = (0u8, 0u8, 0u8);

    loop {
        let raw = mic.level();
        smoothed = smoothed * 0.7 + raw * 0.3;

        let active = smoothed >= args.threshold;
        let (r, g, b) = if active || !args.hold {
            hue_acc = (hue_acc + 12.0 + smoothed * 220.0) % 360.0;
            let v = smoothed.clamp(0.05, 1.0);
            let (r, g, b) = hsv_to_rgb(hue_acc, 1.0, v);
            last = (r, g, b);
            (r, g, b)
        } else {
            last
        };

        rt.block_on(link.send(&packet::rgb_audio(r, g, b)))?;

        if let Some(d) = deadline {
            if Instant::now() >= d {
                break;
            }
        }
        std::thread::sleep(frame);
    }

    rt.block_on(async { link.disconnect().await });
    Ok(())
}

fn rms_f32(data: &[f32]) -> u32 {
    if data.is_empty() {
        return 0;
    }
    let sum: f32 = data.iter().map(|s| s * s).sum();
    let rms = (sum / data.len() as f32).sqrt();
    (rms * 1000.0).min(1000.0) as u32
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    (
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
    )
}
