//! Wire protocol of the EasyLighting / ELK LED controllers.
//!
//! Everything here is pure computation (no I/O) so it can be unit-tested and
//! used with `--dry-run`. The byte layouts were reconstructed from the
//! LightsSmart 2.0.1 APK (`com.szelk.ledlamppro`) and verified against real
//! hardware.

// The packet catalogue is deliberately complete even where the CLI does not
// expose every single vendor command yet.
#![allow(dead_code)]

pub mod cmd;
pub mod modes;
pub mod packet;
pub mod parse;

pub use cmd::ElKCmd;
pub use modes::{MicRhythmMode, RgbMode, Scene};
#[allow(unused_imports)]
pub use packet::*;
pub use parse::{parse_u8, DeviceInfo, MultiTimerTable, TimerSlot};
