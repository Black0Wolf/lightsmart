//! `lightsmart` – control EasyLighting / ELK-BLEDOM Bluetooth LED controllers.
//!
//! The crate is split into three parts:
//!
//! * [`protocol`] – pure packet builders/parsers (no I/O, fully unit-tested),
//! * [`ble`] – the `btleplug` transport,
//! * [`cli`] / the `lightsmart-gui` binary – user interfaces on top.

pub mod ble;
pub mod cli;
pub mod effects;
pub mod protocol;
pub mod state;

#[cfg(feature = "audio")]
pub mod audio;
