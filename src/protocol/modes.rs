//! Effect / scene tables taken from the app's enums (`AppConstant`).

use anyhow::{anyhow, Result};

/// A built-in RGB effect (`AppConstant.ELKRGBMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbMode {
    /// Enum name, e.g. `SEVEN_COLOR_GRADIENT`.
    pub name: &'static str,
    /// Byte written to the controller (`getMode()`).
    pub value: u8,
    /// Human readable label (from the app's English strings).
    pub label: &'static str,
}

macro_rules! rgb_modes {
    ($( $name:ident = $value:literal, $label:literal ; )*) => {
        pub const RGB_MODES: &[RgbMode] = &[
            $( RgbMode { name: stringify!($name), value: $value, label: $label }, )*
        ];
    };
}

rgb_modes! {
    STATIC_RED = 128, "Static Red";
    STATIC_BLUE = 129, "Static Blue";
    STATIC_GREEN = 130, "Static Green";
    STATIC_CYAN = 131, "Static Cyan";
    STATIC_YELLOW = 132, "Static Yellow";
    STATIC_PURPLE = 133, "Static Purple";
    STATIC_WHITE = 134, "Static White";
    THREE_COLOR_JUMP = 135, "Three Color Jumping Change";
    SEVEN_COLOR_JUMP = 136, "Seven Color Jumping Change";
    THREE_COLOR_GRADIENT = 137, "Three Color Cross Fade";
    SEVEN_COLOR_GRADIENT = 138, "Seven Color Cross Fade";
    RED_GRADIENT = 139, "Red Gradual Change";
    GREEN_GRADIENT = 140, "Green Gradual Change";
    BLUE_GRADIENT = 141, "Blue Gradual Change";
    YELLOW_GRADIENT = 142, "Yellow Gradual Change";
    CYAN_GRADIENT = 143, "Cyan Gradual Change";
    PURPLE_GRADIENT = 144, "Purple Gradual Change";
    WHITE_GRADIENT = 145, "White Gradual Change";
    RED_GREEN_GRADIENT = 146, "Red Green Cross Fade";
    RED_BLUE_GRADIENT = 147, "Red Blue Cross Fade";
    GREEN_BLUE_GRADIENT = 148, "Green Blue Cross Fade";
    SEVEN_COLOR_STROBE = 149, "Seven Color Strobe Flash";
    RED_STROBE = 150, "Red Strobe Flash";
    GREEN_STROBE = 151, "Green Strobe Flash";
    BLUE_STROBE = 152, "Blue Strobe Flash";
    YELLOW_STROBE = 153, "Yellow Strobe Flash";
    CYAN_STROBE = 154, "Cyan Strobe Flash";
    PURP_STROBE = 155, "Purple Strobe Flash";
    WHITE_STROBE = 156, "White Strobe Flash";
    SUNRISE_EFFECT = 157, "Sunrise";
    SUNSET_EFFECT = 158, "Sunset";
    CURRENT_COLOR_STROBE = 159, "Current Color Strobe";
    RANDOM_RHYTHM = 175, "Random Rhythm";
    TRUE_THREE_COLOR_GRADIENT = 160, "True Three Color Cross Fade";
    THREE_COLOR_STROBE = 161, "Three Color Strobe Flash";
    SEVEN_COLORED_BREATH = 162, "Seven Color Breath";
    CURRENT_COLOR_GRADIENT = 173, "Current Color Gradual Change";
    CURRENT_COLOR_STROBE2 = 174, "Current Color Strobe 2";
}

impl RgbMode {
    pub fn value(&self) -> u8 {
        self.value
    }

    /// Resolve by enum name, label, or numeric value (`"138"`, `"0x8a"`).
    pub fn parse(s: &str) -> Result<Self> {
        if let Some(m) = lookup_rgb(s) {
            return Ok(*m);
        }
        Err(anyhow!(
            "unknown effect {:?} (try `lightsmart modes` for the list)",
            s
        ))
    }
}

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn lookup_rgb(s: &str) -> Option<&'static RgbMode> {
    let n = normalize(s);
    if let Some(v) = crate::protocol::parse_u8(s) {
        if let Some(m) = RGB_MODES.iter().find(|m| m.value == v) {
            return Some(m);
        }
    }
    RGB_MODES
        .iter()
        .find(|m| normalize(m.name) == n || normalize(m.label) == n)
}

// ---------------------------------------------------------------------------

/// Microphone/music rhythm style (`AppConstant.ELKMicRhythmMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MicRhythmMode {
    pub name: &'static str,
    pub value: u8,
    pub label: &'static str,
}

pub const MIC_RHYTHM_MODES: &[MicRhythmMode] = &[
    MicRhythmMode {
        name: "SEVEN_COLOR_GRADIENT",
        value: 128,
        label: "Seven Color Gradient",
    },
    MicRhythmMode {
        name: "MONOCHROME_GRADIENT",
        value: 129,
        label: "Monochrome Gradient",
    },
    MicRhythmMode {
        name: "SEVEN_COLOR_STROBE",
        value: 130,
        label: "Seven Color Strobe",
    },
    MicRhythmMode {
        name: "SEVEN_COLOR_FLASH",
        value: 131,
        label: "Seven Color Flash",
    },
];

impl MicRhythmMode {
    pub fn value(&self) -> u8 {
        self.value
    }

    pub fn parse(s: &str) -> Result<Self> {
        let n = normalize(s);
        if let Some(v) = crate::protocol::parse_u8(s) {
            if let Some(m) = MIC_RHYTHM_MODES.iter().find(|m| m.value == v) {
                return Ok(*m);
            }
        }
        MIC_RHYTHM_MODES
            .iter()
            .find(|m| normalize(m.name) == n || normalize(m.label) == n)
            .copied()
            .ok_or_else(|| anyhow!("unknown mic rhythm mode {:?}", s))
    }
}

// ---------------------------------------------------------------------------

/// Built-in "symphony" scene (`AppConstant.ELKSymphonyScene`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scene {
    pub name: &'static str,
    pub value: u8,
    pub label: &'static str,
}

pub const SCENES: &[Scene] = &[
    Scene {
        name: "SUNRISE",
        value: 1,
        label: "Sunrise",
    },
    Scene {
        name: "SUNSET",
        value: 2,
        label: "Sunset",
    },
    Scene {
        name: "BIRTHHAY",
        value: 3,
        label: "Birthday",
    },
    Scene {
        name: "CANDLELIGHT",
        value: 4,
        label: "Candlelight",
    },
    Scene {
        name: "FIREWORKS",
        value: 5,
        label: "Fireworks",
    },
    Scene {
        name: "PATY",
        value: 6,
        label: "Party",
    },
    Scene {
        name: "DATING",
        value: 7,
        label: "Dating",
    },
    Scene {
        name: "STARRY_SKY",
        value: 8,
        label: "Starry Sky",
    },
    Scene {
        name: "ROMANTIC",
        value: 9,
        label: "Romantic",
    },
    Scene {
        name: "DISCO",
        value: 10,
        label: "Disco",
    },
    Scene {
        name: "RAINBOW",
        value: 11,
        label: "Rainbow",
    },
    Scene {
        name: "MOVIE",
        value: 12,
        label: "Movie",
    },
    Scene {
        name: "CHRISMAS",
        value: 13,
        label: "Christmas",
    },
    Scene {
        name: "FLOWING",
        value: 14,
        label: "Flowing",
    },
    Scene {
        name: "SLEEPING",
        value: 15,
        label: "Sleeping",
    },
    Scene {
        name: "OCEAN",
        value: 16,
        label: "Ocean",
    },
    Scene {
        name: "FOREST",
        value: 17,
        label: "Forest",
    },
    Scene {
        name: "READING",
        value: 18,
        label: "Reading",
    },
    Scene {
        name: "WORKING",
        value: 19,
        label: "Working",
    },
    Scene {
        name: "DAZZLE",
        value: 20,
        label: "Dazzle",
    },
    Scene {
        name: "GENTLE",
        value: 21,
        label: "Gentle",
    },
    Scene {
        name: "WEDDING",
        value: 22,
        label: "Wedding",
    },
    Scene {
        name: "SNOW",
        value: 23,
        label: "Snow",
    },
    Scene {
        name: "FIRE",
        value: 24,
        label: "Fire",
    },
    Scene {
        name: "LIGHTNING",
        value: 25,
        label: "Lightning",
    },
    Scene {
        name: "VALENTINEDAY",
        value: 26,
        label: "Valentine's Day",
    },
    Scene {
        name: "HALLOWMAS",
        value: 27,
        label: "Halloween",
    },
    Scene {
        name: "WARNNING",
        value: 28,
        label: "Warning",
    },
    Scene {
        name: "TIME_MACHINE",
        value: 150,
        label: "Time Machine",
    },
    Scene {
        name: "TIME_MACHINE2",
        value: 152,
        label: "Time Machine 2",
    },
    Scene {
        name: "METEOR",
        value: 154,
        label: "Meteor",
    },
    Scene {
        name: "METEOR2",
        value: 155,
        label: "Meteor 2",
    },
    Scene {
        name: "FIREWORKS_SHOW",
        value: 156,
        label: "Fireworks Show",
    },
];

impl Scene {
    pub fn value(&self) -> u8 {
        self.value
    }

    pub fn parse(s: &str) -> Result<Self> {
        let n = normalize(s);
        if let Some(v) = crate::protocol::parse_u8(s) {
            if let Some(m) = SCENES.iter().find(|m| m.value == v) {
                return Ok(*m);
            }
        }
        SCENES
            .iter()
            .find(|m| normalize(m.name) == n || normalize(m.label) == n)
            .copied()
            .ok_or_else(|| anyhow!("unknown scene {:?}", s))
    }
}

/// Themes used by the `party` command.
pub const PARTY_PALETTE: &[(u8, u8, u8)] = &[
    (255, 0, 0),
    (255, 64, 0),
    (255, 255, 0),
    (0, 255, 0),
    (0, 255, 255),
    (0, 0, 255),
    (160, 0, 255),
    (255, 0, 255),
];
