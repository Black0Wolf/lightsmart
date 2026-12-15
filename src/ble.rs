//! Bluetooth transport built on `btleplug` (Windows / macOS / Linux).

use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use uuid::Uuid;

use crate::protocol::{parse::looks_like_frame, DeviceInfo};

/// Vendor service exposed by the controller.
pub const SERVICE_UUID: Uuid = Uuid::from_u128(0x0000fff0_0000_1000_8000_00805f9b34fb);
/// Command characteristic (write-without-response, readable).
pub const WRITE_UUID: Uuid = Uuid::from_u128(0x0000fff3_0000_1000_8000_00805f9b34fb);
/// Status characteristic (notify).
pub const NOTIFY_UUID: Uuid = Uuid::from_u128(0x0000fff4_0000_1000_8000_00805f9b34fb);
/// Standard GAP device-name characteristic.
pub const NAME_UUID: Uuid = Uuid::from_u128(0x00002a00_0000_1000_8000_00805f9b34fb);

/// One advertisement seen during a scan.
#[derive(Debug, Clone)]
pub struct ScannedDevice {
    pub address: String,
    pub name: Option<String>,
    pub rssi: i16,
    pub advertises_service: bool,
    pub peripheral: Peripheral,
}

impl ScannedDevice {
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or("<unnamed>")
    }
}

/// How the user picked a device.
#[derive(Debug, Clone, Default)]
pub enum Selector {
    /// MAC / platform address, case-insensitive.
    Address(String),
    /// Advertised name prefix, case-insensitive.
    Name(String),
    /// Index into the `scan` listing.
    Index(usize),
    /// Best guess: the only connectable controller-advertising device.
    #[default]
    Auto,
}

pub async fn adapter() -> Result<Adapter> {
    let manager = Manager::new()
        .await
        .context("initialising the Bluetooth manager (is Bluetooth enabled?)")?;
    let adapters = manager
        .adapters()
        .await
        .context("listing Bluetooth adapters")?;
    adapters
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("no Bluetooth adapter found"))
}

/// Active scan for `duration`; results sorted by signal strength.
pub async fn scan(duration: Duration) -> Result<Vec<ScannedDevice>> {
    let adapter = adapter().await?;
    adapter
        .start_scan(ScanFilter::default())
        .await
        .context("starting a BLE scan")?;
    tokio::time::sleep(duration).await;
    let _ = adapter.stop_scan().await;

    let mut out = Vec::new();
    for p in adapter.peripherals().await? {
        let props = match p.properties().await {
            Ok(Some(props)) => props,
            _ => continue,
        };
        out.push(ScannedDevice {
            address: p.address().to_string(),
            name: props.local_name,
            rssi: props.rssi.unwrap_or(i16::MIN),
            advertises_service: props.services.contains(&SERVICE_UUID),
            peripheral: p,
        });
    }
    out.sort_by_key(|d| std::cmp::Reverse(d.rssi));
    Ok(out)
}

/// Resolve a [`Selector`] to a device, scanning if necessary.
pub async fn select(selector: &Selector, duration: Duration) -> Result<ScannedDevice> {
    let mut devices = scan(duration).await?;
    if devices.is_empty() {
        // WinRT in particular can return nothing right after a disconnect.
        tokio::time::sleep(Duration::from_millis(600)).await;
        devices = scan(duration).await?;
    }
    if devices.is_empty() {
        anyhow::bail!("no BLE devices found (is the light powered on and in range?)");
    }
    let found = match selector {
        Selector::Address(addr) => devices
            .iter()
            .find(|d| d.address.eq_ignore_ascii_case(addr))
            .cloned(),
        Selector::Name(prefix) => {
            let p = prefix.to_ascii_lowercase();
            devices
                .iter()
                .find(|d| {
                    d.name
                        .as_deref()
                        .map(|n| n.to_ascii_lowercase().starts_with(&p))
                        .unwrap_or(false)
                })
                .cloned()
        }
        Selector::Index(i) => devices.get(*i).cloned(),
        Selector::Auto => {
            let mut candidates: Vec<&ScannedDevice> =
                devices.iter().filter(|d| d.advertises_service).collect();
            if candidates.is_empty() {
                candidates = devices.iter().collect();
            }
            match candidates.len() {
                0 => None,
                1 => Some(candidates[0].clone()),
                _ => {
                    let list = candidates
                        .iter()
                        .map(|d| format!("  {}  {}", d.address, d.display_name()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    anyhow::bail!(
                        "several candidate devices found, pick one with --address:\n{}",
                        list
                    );
                }
            }
        }
    };
    found.ok_or_else(|| {
        let list = devices
            .iter()
            .enumerate()
            .map(|(i, d)| format!("  [{}] {}  {}", i, d.address, d.display_name()))
            .collect::<Vec<_>>()
            .join("\n");
        anyhow!("no device matched the selector. Devices seen:\n{}", list)
    })
}

/// An open GATT connection to a controller.
pub struct Link {
    peripheral: Peripheral,
    write: Characteristic,
    read: Option<Characteristic>,
    pace: Duration,
    verbose: bool,
}

impl Link {
    /// Connect and locate the vendor characteristics.
    pub async fn connect(device: &ScannedDevice, pace: Duration, verbose: bool) -> Result<Self> {
        let p = &device.peripheral;
        if !p.is_connected().await? {
            p.connect()
                .await
                .with_context(|| format!("connecting to {}", device.address))?;
        }
        p.discover_services()
            .await
            .context("discovering GATT services")?;

        let chars = p.characteristics();
        let write = chars
            .iter()
            .find(|c| c.uuid == WRITE_UUID)
            .cloned()
            .ok_or_else(|| {
                anyhow!(
                    "{} does not expose the write characteristic fff3 (is this an ELK controller?)",
                    device.address
                )
            })?;
        let read = chars.iter().find(|c| c.uuid == WRITE_UUID).cloned();

        // Best effort: status notifications are not offered by every clone.
        if let Some(notify) = chars.iter().find(|c| c.uuid == NOTIFY_UUID) {
            let _ = p.subscribe(notify).await;
        }

        Ok(Self {
            peripheral: p.clone(),
            write,
            read,
            pace,
            verbose,
        })
    }

    pub async fn send(&self, packet: &[u8]) -> Result<()> {
        if self.verbose {
            eprintln!(">> {}", crate::protocol::parse::hex(packet));
        }
        self.peripheral
            .write(&self.write, packet, WriteType::WithoutResponse)
            .await
            .with_context(|| format!("writing {}", crate::protocol::parse::hex(packet)))?;
        tokio::time::sleep(self.pace).await;
        Ok(())
    }

    /// Change the pause applied after each write.
    ///
    /// Animation loops switch to a few milliseconds so they can stream frames
    /// at their own frame rate; one-shot commands keep the safer default.
    pub fn set_pace(&mut self, pace: Duration) {
        self.pace = pace;
    }

    /// Read back the current value of `fff3`.
    pub async fn read_raw(&self) -> Result<Vec<u8>> {
        let ch = self
            .read
            .as_ref()
            .ok_or_else(|| anyhow!("characteristic fff3 is not readable on this device"))?;
        let v = self
            .peripheral
            .read(ch)
            .await
            .context("reading characteristic fff3")?;
        if self.verbose {
            eprintln!("<< {}", crate::protocol::parse::hex(&v));
        }
        Ok(v)
    }

    /// Send a query and poll `fff3` until a frame arrives.
    pub async fn query(&self, packet: &[u8], expected_cmd: u8) -> Result<Vec<u8>> {
        self.send(packet).await?;
        let mut last = Vec::new();
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(80)).await;
            match self.read_raw().await {
                Ok(v) => {
                    if v.len() >= 3 && v[0] == 0x7E && v[2] == expected_cmd {
                        return Ok(v);
                    }
                    last = v;
                }
                Err(_) => continue,
            }
        }
        if looks_like_frame(&last) {
            Ok(last)
        } else {
            Err(anyhow!(
                "no reply to query (last read: {})",
                crate::protocol::parse::hex(&last)
            ))
        }
    }

    /// Model string stored in the writable characteristic.
    pub async fn device_info(&self) -> Result<DeviceInfo> {
        let raw = self.read_raw().await.unwrap_or_default();
        Ok(DeviceInfo::from_bytes(&raw))
    }

    /// Standard GAP name (`0x2A00`).
    pub async fn gatt_name(&self) -> Option<String> {
        let ch = self
            .peripheral
            .characteristics()
            .into_iter()
            .find(|c| c.uuid == NAME_UUID)?;
        let v = self.peripheral.read(&ch).await.ok()?;
        let s = String::from_utf8_lossy(&v).trim().to_string();
        (!s.is_empty()).then_some(s)
    }

    pub async fn disconnect(&self) {
        let _ = self.peripheral.disconnect().await;
    }
}
