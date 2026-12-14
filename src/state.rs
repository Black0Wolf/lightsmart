//! Tiny persisted store for the only bit of state the controller cannot report:
//! the last power command we sent (used by `toggle`).

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;

pub struct Store {
    path: PathBuf,
    power: HashMap<String, bool>,
}

impl Store {
    pub fn open() -> Self {
        let path = data_dir().join("state.txt");
        let mut power = HashMap::new();
        if let Ok(text) = std::fs::read_to_string(&path) {
            for line in text.lines() {
                if let Some((addr, value)) = line.split_once('\t') {
                    power.insert(addr.to_ascii_uppercase(), value.trim() == "1");
                }
            }
        }
        Self { path, power }
    }

    pub fn get_power(&self, address: &str) -> Option<bool> {
        self.power.get(&address.to_ascii_uppercase()).copied()
    }

    pub fn set_power(&mut self, address: &str, on: bool) {
        self.power.insert(address.to_ascii_uppercase(), on);
        let _ = self.save();
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut text = String::new();
        for (addr, on) in &self.power {
            text.push_str(&format!("{}\t{}\n", addr, u8::from(*on)));
        }
        std::fs::write(&self.path, text)?;
        Ok(())
    }
}

fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("LIGHTSMART_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("lightsmart");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("lightsmart");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("lightsmart");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("lightsmart");
    }
    std::env::temp_dir().join("lightsmart")
}
