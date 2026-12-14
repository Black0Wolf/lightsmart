//! Frame builders for the direct-connect (E1) and broadcast (E2) protocols.
//!
//! E1 frame (9 bytes):
//! ```text
//! 7E <len> <cmd> <p0> <p1> <p2> <p3> <p4> EF
//! ```
//! The payload area is pre-filled with `FF FF FF FF 00`, command parameters are
//! copied over it starting at offset 3 (at most five bytes).
//!
//! E2 frame (variable length, used by the broadcast/`ELK-BLEDOM` advertisements
//! and for a couple of queries):
//! ```text
//! 8E <params.len()+1> <cmd> <params...>
//! ```
//!
//! Timer frames (E1 look-alike without the `FF` filler):
//! ```text
//! 7E <cmd> <params...> 00 EF
//! ```

use super::cmd::ElKCmd;

pub const HEAD_E1: u8 = 0x7E;
pub const HEAD_E2: u8 = 0x8E;
pub const TRAILER: u8 = 0xEF;
pub const APP_TYPE: u8 = 0x02;
pub const APP_VERSION: u8 = 0x01;

/// The `len` byte the official app computes for each command
/// (`E1Achieve.protocolLen`). Everything defaults to 7.
pub fn protocol_len(cmd: ElKCmd) -> u8 {
    match cmd {
        ElKCmd::Brightness => 4,
        ElKCmd::DataTime => 6,
        _ => 7,
    }
}

/// Build an E1 frame with an explicit `len` byte.
pub fn e1_raw(cmd: ElKCmd, len: u8, params: &[u8]) -> Vec<u8> {
    let mut f = vec![
        HEAD_E1,
        len,
        cmd.value(),
        0xFF,
        0xFF,
        0xFF,
        0xFF,
        0x00,
        TRAILER,
    ];
    for (i, b) in params.iter().take(5).enumerate() {
        f[3 + i] = *b;
    }
    f
}

/// Build an E1 frame using the app's default length for `cmd`.
pub fn e1(cmd: ElKCmd, params: &[u8]) -> Vec<u8> {
    e1_raw(cmd, protocol_len(cmd), params)
}

/// Build an E2 frame.
pub fn e2(cmd: ElKCmd, params: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(params.len() + 3);
    f.push(HEAD_E2);
    f.push((params.len() as u8).wrapping_add(1));
    f.push(cmd.value());
    f.extend_from_slice(params);
    f
}

/// Build a timer-style frame (`E1TimerAchieve`).
fn timer_frame(cmd: ElKCmd, params: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(params.len() + 4);
    f.push(HEAD_E1);
    f.push(cmd.value());
    f.extend_from_slice(params);
    f.push(0x00);
    f.push(TRAILER);
    f
}

// ---------------------------------------------------------------------------
// Power
// ---------------------------------------------------------------------------

/// Whole-strip power. `channel` selects the light group (`0` = all).
pub fn power(on: bool, channel: u8) -> Vec<u8> {
    e1(
        ElKCmd::OnOff,
        &[
            if on { 0xFF } else { 0x00 },
            channel,
            if on { 0x01 } else { 0x00 },
            APP_TYPE,
            APP_VERSION,
        ],
    )
}

// ---------------------------------------------------------------------------
// Brightness
// ---------------------------------------------------------------------------

/// Global brightness 0..=255.
pub fn brightness(level: u8) -> Vec<u8> {
    e1(
        ElKCmd::Brightness,
        &[level, 0x00, 0xFF, APP_TYPE, APP_VERSION],
    )
}

/// Channel brightness (`channel`: 1 = RGB, 2 = white, 3 = yellow, 5 = W+Y).
pub fn channel_brightness(level: u8, channel: u8) -> Vec<u8> {
    e1(
        ElKCmd::Brightness,
        &[level, channel, 0xFF, APP_TYPE, APP_VERSION],
    )
}

// ---------------------------------------------------------------------------
// Colour
// ---------------------------------------------------------------------------

/// Static RGB colour (the app's `sendRGBColor`).
pub fn rgb(r: u8, g: u8, b: u8) -> Vec<u8> {
    e1(ElKCmd::Color, &[3, r, g, b, 16])
}

/// RGB colour tagged as an audio-reactive frame (`sendRGBColorForAudio`).
pub fn rgb_audio(r: u8, g: u8, b: u8) -> Vec<u8> {
    e1(ElKCmd::Color, &[3, r, g, b, 32])
}

/// Warm/cool white mix, each 0..=255 (`warmCold`).
pub fn cct(warm: u8, cold: u8) -> Vec<u8> {
    e1(ElKCmd::Color, &[2, warm, cold, APP_TYPE, APP_VERSION])
}

/// Single-colour channel level (`monochrome`).
pub fn monochrome(level: u8) -> Vec<u8> {
    e1(ElKCmd::Color, &[1, level, 0xFF, APP_TYPE, APP_VERSION])
}

/// Warm-only channel level (`warm`).
pub fn warm(level: u8) -> Vec<u8> {
    e1(ElKCmd::Color, &[4, level, 0xFF, APP_TYPE, APP_VERSION])
}

// ---------------------------------------------------------------------------
// Effects
// ---------------------------------------------------------------------------

/// Select a built-in RGB effect; `selector` 3 is what the app uses.
pub fn mode_raw(value: u8, selector: u8) -> Vec<u8> {
    e1(ElKCmd::Mode, &[value, selector])
}

/// Select a built-in RGB effect (`rgbMode`, selector 3).
pub fn mode(value: u8) -> Vec<u8> {
    mode_raw(value, 3)
}

/// Effect speed 0..=255.
pub fn speed(value: u8) -> Vec<u8> {
    e1(ElKCmd::Speed, &[value])
}

/// Symphony / built-in scene (`SET_SCENE`, selector 7).
pub fn scene(value: u8) -> Vec<u8> {
    e1(ElKCmd::SetScene, &[value, 7])
}

/// Symphony collapse mode.
pub fn collapse_mode(on: bool) -> Vec<u8> {
    e1(
        ElKCmd::SymphonyCollapseMode,
        &[u8::from(on), 0xFF, 0xFF, 0xFF],
    )
}

/// Line order (3 sub-strips).
pub fn line_order(a: u8, b: u8, c: u8) -> Vec<u8> {
    e1(ElKCmd::Seq, &[a, b, c])
}

// ---------------------------------------------------------------------------
// Microphone / music reactivity
// ---------------------------------------------------------------------------

/// Microphone sensitivity 0..=255.
pub fn mic_sensitivity(value: u8) -> Vec<u8> {
    e1(ElKCmd::Mic, &[value])
}

/// "Music" (phone microphone) rhythm mode selector.
pub fn mic_rhythm_mode(value: u8) -> Vec<u8> {
    e1(ElKCmd::Mode, &[value, 4])
}

/// "Music" rhythm driven by the phone's own playback (`musicRhythmMode`).
pub fn music_rhythm_mode(value: u8) -> Vec<u8> {
    e1(ElKCmd::Mode, &[value, 5])
}

/// Drum / beat frame (`PHONE_MAI_RHYTHM`).
pub fn drums(value: u8, rhythm_index: u8) -> Vec<u8> {
    e1(ElKCmd::PhoneMainRhythm, &[value, rhythm_index])
}

/// SSE / custom DIY function frame.
pub fn diy_function(value: u8, action_type: u8) -> Vec<u8> {
    e1(ElKCmd::DiyFunction, &[value, action_type])
}

// ---------------------------------------------------------------------------
// Timers
// ---------------------------------------------------------------------------

/// Query one timer slot (`0` or `1`) – answer can be read back from `fff3`.
pub fn timer_query(slot: u8) -> Vec<u8> {
    e1(ElKCmd::TimerSwitch, &[0xFF, 0xFF, 0xFF, slot])
}

/// Program one timer slot.
pub fn timer_set(hour: u8, minute: u8, on: bool, weekday_mask: u8) -> Vec<u8> {
    e1(
        ElKCmd::TimerSwitch,
        &[hour, minute, 0x00, u8::from(!on), weekday_mask],
    )
}

/// Read all multi-timers.
pub fn multi_timer_read() -> Vec<u8> {
    timer_frame(ElKCmd::MultiTimerRead, &[0x00])
}

/// One record of the multi-timer table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MultiTimer {
    pub weekday_mask: u8,
    pub hour: u8,
    pub minute: u8,
    pub function: u8,
    pub instruction1: u8,
    pub instruction2: u8,
    pub instruction3: u8,
    pub lights: u8,
}

impl MultiTimer {
    fn encode(&self, out: &mut [u8]) {
        out[..8].copy_from_slice(&[
            self.weekday_mask,
            self.hour,
            self.minute,
            self.function,
            self.instruction1,
            self.instruction2,
            self.instruction3,
            self.lights,
        ]);
    }
}

/// Program the multi-timer table (`setMultiTimingArray`).
pub fn multi_timer_set(timers: &[MultiTimer], slot_count: u8) -> Vec<u8> {
    let mut params = vec![0u8; slot_count as usize * 8];
    for (i, t) in timers.iter().take(slot_count as usize).enumerate() {
        t.encode(&mut params[i * 8..]);
    }
    params.push(slot_count);
    timer_frame(ElKCmd::MultiTimerSetting, &params)
}

// ---------------------------------------------------------------------------
// Misc / housekeeping
// ---------------------------------------------------------------------------

/// Push the phone's local time to the controller.
pub fn data_time(hour: u8, minute: u8, second: u8, day_of_week: u8) -> Vec<u8> {
    e1(ElKCmd::DataTime, &[hour, minute, second, day_of_week])
}

/// Request device information (answered on `fff3`).
pub fn info() -> Vec<u8> {
    e2(ElKCmd::Info, &[0xFF, 0xFF, 0xFF, 0xFF])
}

/// Register the app type/version with the controller.
pub fn set_app_type() -> Vec<u8> {
    e1(ElKCmd::SetAppType, &[APP_TYPE, APP_VERSION])
}

/// Human presence sensor (on/off + delay in some device-defined unit).
pub fn human_sensor(on: bool, delay: u16) -> Vec<u8> {
    e1(
        ElKCmd::HumanSensor,
        &[u8::from(on), (delay & 0xFF) as u8, (delay >> 8) as u8],
    )
}

/// Lock the controller to this host.
pub fn lock_host() -> Vec<u8> {
    vec![0x7E, 0x04, 0x8C, 0x02, 0x06, 0xFF, 0xFF, 0x00, 0xEF]
}

/// Mark this host as the paired host.
pub fn paired_host() -> Vec<u8> {
    vec![0x7E, 0x04, 0x8F, 0x01, 0x03, 0xFF, 0xFF, 0x00, 0xEF]
}

/// Custom DIY scene: up to 16 colours with a light level, speed and effect.
///
/// Layout (from `E1ColorfulDIYAchieve` + `setColorfulDIY`):
/// ```text
/// 7E 07 DE <light> <speed> <mode> <save> <count> <r g b>... (padded to 16) EF
/// ```
pub fn diy(light: u8, speed: u8, effect: u8, save: bool, colors: &[(u8, u8, u8)]) -> Vec<u8> {
    let count = colors.len().min(16);
    let mut f = vec![
        HEAD_E1,
        ElKCmd::MicOnOff.value(),
        0xDE,
        light,
        speed,
        effect,
        u8::from(save),
        count as u8,
    ];
    for (r, g, b) in colors.iter().take(count) {
        f.extend_from_slice(&[*r, *g, *b]);
    }
    for _ in count..16 {
        f.extend_from_slice(&[0xFF, 0xFF, 0xFF]);
    }
    f.push(TRAILER);
    f
}

/// Escape hatch: parse a whitespace/`:`/`,` separated hex string.
pub fn parse_hex(s: &str) -> anyhow::Result<Vec<u8>> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != ',' && *c != '-')
        .collect();
    if cleaned.len() % 2 != 0 {
        anyhow::bail!("hex string must have an even number of digits");
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for i in (0..cleaned.len()).step_by(2) {
        out.push(u8::from_str_radix(&cleaned[i..i + 2], 16)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::modes::{MicRhythmMode, RgbMode};

    fn hex(v: &[u8]) -> String {
        v.iter()
            .map(|b| format!("{:02X}", b))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn power_frames() {
        assert_eq!(hex(&power(true, 0)), "7E 07 04 FF 00 01 02 01 EF");
        assert_eq!(hex(&power(false, 0)), "7E 07 04 00 00 00 02 01 EF");
    }

    #[test]
    fn brightness_frame() {
        assert_eq!(hex(&brightness(100)), "7E 04 01 64 00 FF 02 01 EF");
    }

    #[test]
    fn rgb_frame() {
        assert_eq!(hex(&rgb(255, 0, 0)), "7E 07 05 03 FF 00 00 10 EF");
        assert_eq!(hex(&rgb(0, 255, 128)), "7E 07 05 03 00 FF 80 10 EF");
    }

    #[test]
    fn mode_frame_matches_app() {
        assert_eq!(hex(&mode(138)), "7E 07 03 8A 03 FF FF 00 EF");
        assert_eq!(
            hex(&mode(RgbMode::parse("STATIC_RED").unwrap().value())),
            "7E 07 03 80 03 FF FF 00 EF"
        );
    }

    #[test]
    fn speed_frame() {
        assert_eq!(hex(&speed(80)), "7E 07 02 50 FF FF FF 00 EF");
    }

    #[test]
    fn cct_frame() {
        assert_eq!(hex(&cct(128, 64)), "7E 07 05 02 80 40 02 01 EF");
    }

    #[test]
    fn scene_frame() {
        assert_eq!(hex(&scene(1)), "7E 07 31 01 07 FF FF 00 EF");
    }

    #[test]
    fn mic_frames() {
        assert_eq!(hex(&mic_sensitivity(50)), "7E 07 06 32 FF FF FF 00 EF");
        assert_eq!(
            hex(&mic_rhythm_mode(
                MicRhythmMode::parse("SEVEN_COLOR_GRADIENT")
                    .unwrap()
                    .value()
            )),
            "7E 07 03 80 04 FF FF 00 EF"
        );
    }

    #[test]
    fn info_frame() {
        assert_eq!(hex(&info()), "8E 05 84 FF FF FF FF");
    }

    #[test]
    fn timer_frames() {
        assert_eq!(hex(&timer_query(0)), "7E 07 82 FF FF FF 00 00 EF");
        assert_eq!(hex(&timer_query(1)), "7E 07 82 FF FF FF 01 00 EF");
        assert_eq!(
            hex(&timer_set(22, 0, true, 0x7F)),
            "7E 07 82 16 00 00 00 7F EF"
        );
        assert_eq!(
            hex(&timer_set(0, 0, false, 0x7F)),
            "7E 07 82 00 00 00 01 7F EF"
        );
        assert_eq!(hex(&multi_timer_read()), "7E 8A 00 00 EF");
    }

    #[test]
    fn data_time_frame() {
        assert_eq!(hex(&data_time(1, 2, 3, 4)), "7E 06 83 01 02 03 04 00 EF");
    }

    #[test]
    fn diy_frame() {
        let f = diy(255, 50, 1, false, &[(255, 0, 0), (0, 0, 255)]);
        assert_eq!(f[0], 0x7E);
        assert_eq!(f[1], 0x07);
        assert_eq!(f[2], 0xDE);
        assert_eq!(&f[3..8], &[255, 50, 1, 0, 2]);
        assert_eq!(&f[8..14], &[255, 0, 0, 0, 0, 255]);
        // 16 colour slots * 3 bytes + 8 header + 1 trailer
        assert_eq!(f.len(), 8 + 48 + 1);
        assert_eq!(*f.last().unwrap(), 0xEF);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex("7e 04 04").unwrap(), vec![0x7E, 0x04, 0x04]);
        assert_eq!(parse_hex("7e:04,04").unwrap(), vec![0x7E, 0x04, 0x04]);
        assert!(parse_hex("7e4").is_err());
    }
}
