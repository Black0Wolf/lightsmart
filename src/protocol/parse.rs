//! Decoders for data the controller sends back.

use super::packet::{HEAD_E1, HEAD_E2, TRAILER};
use super::ElKCmd;

/// Decode a value written as decimal (`138`) or hex (`0x8a`, `8A`).
pub fn parse_u8(s: &str) -> Option<u8> {
    let t = s.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u8::from_str_radix(h, 16).ok()
    } else {
        t.parse::<u8>().ok()
    }
}

/// Information reported by the controller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    /// ASCII model string, e.g. `DGYH96K0R44R24V104`.
    pub model: String,
    /// Raw bytes exactly as returned.
    pub raw: Vec<u8>,
}

impl DeviceInfo {
    /// Decode the `fff3` characteristic contents.
    ///
    /// Depending on what the controller did last, the buffer may contain a
    /// status frame in front of the model string, so the longest printable
    /// ASCII run is used.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut best: &[u8] = &[];
        let mut start = None;
        for (i, b) in bytes.iter().enumerate() {
            let printable = b.is_ascii_graphic() || *b == b' ';
            match (printable, start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    if i - s > best.len() {
                        best = &bytes[s..i];
                    }
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            if bytes.len() - s > best.len() {
                best = &bytes[s..];
            }
        }
        let model = String::from_utf8_lossy(best).trim().to_string();
        Self {
            model,
            raw: bytes.to_vec(),
        }
    }
}

/// One programmable timer slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerSlot {
    /// 0 = switch on, 1 = switch off.
    pub hour: u8,
    pub minute: u8,
    pub on: bool,
    /// Bit 0 = Sunday … bit 6 = Saturday.
    pub weekday_mask: u8,
}

impl TimerSlot {
    /// Try to decode a `TIMER_SWITCH` reply (`7E 07 82 HH MM 00 T W EF`).
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 8 || bytes[0] != HEAD_E1 || bytes[2] != ElKCmd::TimerSwitch.value() {
            return None;
        }
        if bytes[3] == 0xFF || bytes[4] == 0xFF {
            return None;
        }
        Some(Self {
            hour: bytes[3],
            minute: bytes[4],
            on: bytes[6] == 0,
            weekday_mask: bytes[7],
        })
    }

    pub fn weekday_names(&self) -> Vec<&'static str> {
        const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        NAMES
            .iter()
            .enumerate()
            .filter(|(i, _)| self.weekday_mask & (1 << i) != 0)
            .map(|(_, n)| *n)
            .collect()
    }
}

impl std::fmt::Display for TimerSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let days = if self.weekday_mask == 0x7F {
            "every day".to_string()
        } else {
            self.weekday_names().join(",")
        };
        write!(
            f,
            "{} at {:02}:{:02} ({})",
            if self.on { "ON" } else { "OFF" },
            self.hour,
            self.minute,
            days
        )
    }
}

/// Result of a multi-timer read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiTimerTable {
    pub timers: Vec<super::packet::MultiTimer>,
}

impl MultiTimerTable {
    /// Decode `7E 89 <records...> <count> 00 EF`.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 5 || bytes[0] != HEAD_E1 {
            return None;
        }
        if bytes[1] != ElKCmd::MultiTimerSetting.value()
            && bytes[1] != ElKCmd::MultiTimerRead.value()
        {
            return None;
        }
        let end = bytes.iter().rposition(|b| *b == TRAILER)?;
        // `E1TimerAchieve` appends `00 EF` after the caller's parameters, so the
        // count byte sits just before that padding.
        let mut payload = bytes.get(2..end)?;
        if payload.last() == Some(&0) {
            payload = &payload[..payload.len() - 1];
        }
        if payload.len() < 2 {
            return None;
        }
        let count = *payload.last()? as usize;
        let body = &payload[..payload.len() - 1];
        let mut timers = Vec::with_capacity(count);
        for i in 0..count {
            let r = body.get(i * 8..i * 8 + 8)?;
            timers.push(super::packet::MultiTimer {
                weekday_mask: r[0],
                hour: r[1],
                minute: r[2],
                function: r[3],
                instruction1: r[4],
                instruction2: r[5],
                instruction3: r[6],
                lights: r[7],
            });
        }
        Some(Self { timers })
    }
}

/// Pretty hex dump used by `--verbose`.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cheap sanity check for a controller frame.
pub fn looks_like_frame(bytes: &[u8]) -> bool {
    !bytes.is_empty() && (bytes[0] == HEAD_E1 || bytes[0] == HEAD_E2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_value() {
        assert_eq!(parse_u8("138"), Some(138));
        assert_eq!(parse_u8("0x8a"), Some(138));
        assert_eq!(parse_u8("8A"), None);
        assert_eq!(parse_u8("256"), None);
    }

    #[test]
    fn device_name() {
        let raw = b"DGYH96K0R44R24V104\0\0";
        assert_eq!(DeviceInfo::from_bytes(raw).model, "DGYH96K0R44R24V104");
    }

    #[test]
    fn timer_reply() {
        let reply = [0x7E, 0x07, 0x82, 22, 0, 0, 0, 0x7F, 0xEF, 0, 0];
        let t = TimerSlot::parse(&reply).unwrap();
        assert!(t.on);
        assert_eq!((t.hour, t.minute), (22, 0));
        assert_eq!(t.weekday_names().len(), 7);

        let reply = [0x7E, 0x07, 0x82, 0, 0, 0, 1, 0x05, 0xEF];
        let t = TimerSlot::parse(&reply).unwrap();
        assert!(!t.on);
        assert_eq!(t.weekday_names(), vec!["Sun", "Tue"]);
    }

    #[test]
    fn multi_timer_roundtrip() {
        use super::super::packet::{multi_timer_set, MultiTimer};
        let timers = [
            MultiTimer {
                weekday_mask: 0x7F,
                hour: 7,
                minute: 30,
                function: 1,
                instruction1: 0x80,
                instruction2: 0,
                instruction3: 0,
                lights: 0xFF,
            },
            MultiTimer {
                weekday_mask: 0x01,
                hour: 23,
                minute: 15,
                function: 2,
                instruction1: 0,
                instruction2: 0,
                instruction3: 0,
                lights: 0,
            },
        ];
        let frame = multi_timer_set(&timers, 2);
        let table = MultiTimerTable::parse(&frame).unwrap();
        assert_eq!(table.timers, timers);
    }
}
