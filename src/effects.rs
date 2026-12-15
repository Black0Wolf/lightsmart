//! Client-side streamed effects: police, ambulance and fire strobes.
//!
//! These are not controller firmware modes. Each effect is a pure function from
//! time (in seconds, already multiplied by the speed factor) to an RGB colour.
//! The CLI/GUI sample that function at a fixed frame rate and stream ordinary
//! `COLOR` frames to the lamp, so the same effects work on every ELK-BLEDOM
//! clone regardless of which built-in modes it implements.

/// An RGB triple, ready for [`crate::protocol::packet::rgb_audio`].
pub type Color = (u8, u8, u8);

pub const OFF: Color = (0, 0, 0);
pub const RED: Color = (255, 0, 0);
pub const BLUE: Color = (0, 0, 255);
pub const WHITE: Color = (255, 255, 255);
pub const AMBER: Color = (255, 110, 0);

/// Default time between two streamed frames (about 30 frames per second).
pub const FRAME_MS: u64 = 33;

/// One named custom effect.
pub struct CustomEffect {
    /// CLI identifier, e.g. `police-wigwag`.
    pub name: &'static str,
    /// Human readable label for the GUI.
    pub label: &'static str,
    /// One-line description shown in `custom list` and tooltips.
    pub description: &'static str,
    /// Alternative names accepted by [`find`].
    pub aliases: &'static [&'static str],
    /// Colour at pattern time `t` in seconds.
    pub pattern: fn(f32) -> Color,
}

pub const CUSTOM_EFFECTS: &[CustomEffect] = &[
    CustomEffect {
        name: "police",
        label: "Police (double flash)",
        description: "Classic red/blue double flash, 1.0 s cycle",
        aliases: &["police-classic", "police-strobe", "cop", "cops"],
        pattern: police,
    },
    CustomEffect {
        name: "police-wigwag",
        label: "Police wig-wag",
        description: "Single red/blue flashes left-right, 0.5 s cycle",
        aliases: &["wigwag", "police-wig-wag"],
        pattern: police_wigwag,
    },
    CustomEffect {
        name: "police-fast",
        label: "Police fast",
        description: "Rapid red/blue alternation, 0.2 s cycle",
        aliases: &["police-alt", "police-alternating"],
        pattern: police_fast,
    },
    CustomEffect {
        name: "police-triple",
        label: "Police triple burst",
        description: "Three red flashes, then three blue flashes (1.2 s)",
        aliases: &["police-burst"],
        pattern: police_triple,
    },
    CustomEffect {
        name: "police-chase",
        label: "Police chase",
        description: "Red/blue chase with short gaps, 0.36 s cycle",
        aliases: &["chase"],
        pattern: police_chase,
    },
    CustomEffect {
        name: "ambulance",
        label: "Ambulance (blue + white + red)",
        description: "European combo: blue double flash, white, red",
        aliases: &["ems", "ambulance-combo"],
        pattern: ambulance,
    },
    CustomEffect {
        name: "ambulance-eu",
        label: "Ambulance (EU)",
        description: "Blue double flash, 0.9 s cycle",
        aliases: &["ems-eu", "ambulance-europe"],
        pattern: ambulance_eu,
    },
    CustomEffect {
        name: "ambulance-us",
        label: "Ambulance (US)",
        description: "Red/white alternation, 0.6 s cycle",
        aliases: &["ems-us", "ambulance-usa"],
        pattern: ambulance_us,
    },
    CustomEffect {
        name: "fire",
        label: "Fire engine",
        description: "Red double flash plus a white burst",
        aliases: &["fire-engine", "firetruck", "fire-truck"],
        pattern: fire,
    },
    CustomEffect {
        name: "fire-red",
        label: "Fire engine (red/amber)",
        description: "Rapid red/amber strobe, 0.3 s cycle",
        aliases: &["fire-strobe", "fire-amber"],
        pattern: fire_red,
    },
    CustomEffect {
        name: "strobe-white",
        label: "White strobe",
        description: "Fast white strobe, about 6.7 Hz",
        aliases: &["white-strobe"],
        pattern: strobe_white,
    },
    CustomEffect {
        name: "strobe-red",
        label: "Red strobe",
        description: "Fast red strobe, about 6.7 Hz",
        aliases: &["red-strobe"],
        pattern: strobe_red,
    },
    CustomEffect {
        name: "strobe-blue",
        label: "Blue strobe",
        description: "Fast blue strobe, about 6.7 Hz",
        aliases: &["blue-strobe"],
        pattern: strobe_blue,
    },
    CustomEffect {
        name: "strobe-amber",
        label: "Amber strobe",
        description: "Fast amber strobe, about 6.7 Hz",
        aliases: &["amber-strobe"],
        pattern: strobe_amber,
    },
    CustomEffect {
        name: "beacon-amber",
        label: "Amber beacon",
        description: "Slow amber beacon, 0.6 s on / 0.6 s off",
        aliases: &["beacon", "tow", "tow-truck"],
        pattern: beacon_amber,
    },
];

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

// ---------------------------------------------------------------------------
// Colours and user-defined sequences
// ---------------------------------------------------------------------------

/// Colour names accepted by [`parse_color`].
pub const NAMED_COLORS: &[(&str, Color)] = &[
    ("red", (255, 0, 0)),
    ("green", (0, 255, 0)),
    ("blue", (0, 0, 255)),
    ("white", (255, 255, 255)),
    ("warmwhite", (255, 180, 107)),
    ("cyan", (0, 255, 255)),
    ("magenta", (255, 0, 255)),
    ("purple", (128, 0, 255)),
    ("yellow", (255, 255, 0)),
    ("orange", (255, 128, 0)),
    ("pink", (255, 64, 160)),
    ("lime", (128, 255, 0)),
    ("teal", (0, 128, 128)),
    ("off", (0, 0, 0)),
];

/// Parse `#RRGGBB` or a colour name. Case and punctuation are ignored.
pub fn parse_color(spec: &str) -> Option<Color> {
    let text = spec.trim();
    let key = normalize(text);
    if let Some((_, rgb)) = NAMED_COLORS.iter().find(|(name, _)| *name == key) {
        return Some(*rgb);
    }
    let digits = text.trim_start_matches('#');
    if digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&digits[0..2], 16).ok()?;
        let g = u8::from_str_radix(&digits[2..4], 16).ok()?;
        let b = u8::from_str_radix(&digits[4..6], 16).ok()?;
        return Some((r, g, b));
    }
    None
}

/// One step of a user-defined sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub color: Color,
    /// How long the step stays lit, in milliseconds.
    pub ms: u32,
}

/// A repeating list of coloured steps, used for hand-written strobes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    steps: Vec<Step>,
    total_ms: u32,
}

impl Sequence {
    /// Build a sequence; returns `None` when it has no usable steps.
    pub fn new(steps: Vec<Step>) -> Option<Self> {
        let mut total_ms = 0u32;
        for step in &steps {
            total_ms = total_ms.checked_add(step.ms)?;
        }
        (total_ms > 0).then_some(Self { steps, total_ms })
    }

    /// Length of one full cycle in milliseconds.
    pub fn total_ms(&self) -> u32 {
        self.total_ms
    }

    /// The steps in order.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Colour at pattern time `t` seconds.
    pub fn sample(&self, t: f32) -> Color {
        let elapsed = (t.max(0.0) * 1000.0) as u64 % self.total_ms as u64;
        let mut end = 0u64;
        for step in &self.steps {
            end += step.ms as u64;
            if elapsed < end {
                return step.color;
            }
        }
        OFF
    }
}

/// Parse `red:120,off:80,blue:120,off:80`.
///
/// Each comma-separated step is `COLOUR:MILLISECONDS`, where `COLOUR` is a
/// name such as `red`/`off` or a `#RRGGBB` value. Steps repeat forever.
pub fn parse_sequence(spec: &str) -> Result<Sequence, String> {
    let mut steps = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (name, ms) = part
            .rsplit_once(':')
            .ok_or_else(|| format!("step {part:?} must be COLOUR:MILLISECONDS, e.g. red:120"))?;
        let ms: u32 = ms
            .trim()
            .parse()
            .map_err(|_| format!("bad duration {:?} in step {part:?}", ms.trim()))?;
        if ms == 0 || ms > 60_000 {
            return Err(format!("duration must be 1..=60000 ms, got {ms}"));
        }
        if steps.len() >= 256 {
            return Err("sequence has too many steps (maximum 256)".to_string());
        }
        let color = parse_color(name)
            .ok_or_else(|| format!("unknown colour {:?} in step {part:?}", name.trim()))?;
        steps.push(Step { color, ms });
    }
    Sequence::new(steps).ok_or_else(|| "sequence needs at least one step".to_string())
}

/// Find an effect by name, label or alias (case and punctuation insensitive).
pub fn find(name: &str) -> Option<&'static CustomEffect> {
    let wanted = normalize(name);
    CUSTOM_EFFECTS.iter().find(|effect| {
        normalize(effect.name) == wanted
            || normalize(effect.label) == wanted
            || effect
                .aliases
                .iter()
                .any(|alias| normalize(alias) == wanted)
    })
}

// ---------------------------------------------------------------------------
// Pattern helpers
// ---------------------------------------------------------------------------

fn in_span(t: f32, start: f32, end: f32) -> bool {
    t >= start && t < end
}

fn in_spans(t: f32, spans: &[(f32, f32)]) -> bool {
    spans.iter().any(|&(start, end)| in_span(t, start, end))
}

// ---------------------------------------------------------------------------
// Police
// ---------------------------------------------------------------------------

/// Two red flashes, then two blue flashes, with dark gaps in between.
fn police(t: f32) -> Color {
    let p = t.rem_euclid(1.0);
    if in_spans(p, &[(0.00, 0.10), (0.20, 0.30)]) {
        RED
    } else if in_spans(p, &[(0.50, 0.60), (0.70, 0.80)]) {
        BLUE
    } else {
        OFF
    }
}

/// One red flash, a short gap, one blue flash, a short gap.
fn police_wigwag(t: f32) -> Color {
    let p = t.rem_euclid(0.5);
    if in_span(p, 0.00, 0.20) {
        RED
    } else if in_span(p, 0.25, 0.45) {
        BLUE
    } else {
        OFF
    }
}

/// Continuous red/blue alternation at 5 flashes per second.
fn police_fast(t: f32) -> Color {
    let p = t.rem_euclid(0.2);
    if p < 0.1 {
        RED
    } else {
        BLUE
    }
}

/// Three red flashes, a pause, three blue flashes, a pause.
fn police_triple(t: f32) -> Color {
    let p = t.rem_euclid(1.2);
    if in_spans(p, &[(0.00, 0.07), (0.12, 0.19), (0.24, 0.31)]) {
        RED
    } else if in_spans(p, &[(0.60, 0.67), (0.72, 0.79), (0.84, 0.91)]) {
        BLUE
    } else {
        OFF
    }
}

/// A red/blue "chase" with short gaps, fast enough to read as a sweep.
fn police_chase(t: f32) -> Color {
    let p = t.rem_euclid(0.36);
    if in_span(p, 0.00, 0.10) {
        RED
    } else if in_span(p, 0.14, 0.24) {
        BLUE
    } else {
        OFF
    }
}

// ---------------------------------------------------------------------------
// Ambulance
// ---------------------------------------------------------------------------

/// Blue double flash, a white burst, then a red double flash.
fn ambulance(t: f32) -> Color {
    let p = t.rem_euclid(1.1);
    if in_spans(p, &[(0.00, 0.10), (0.18, 0.28)]) {
        BLUE
    } else if in_span(p, 0.45, 0.55) {
        WHITE
    } else if in_spans(p, &[(0.72, 0.82), (0.90, 1.00)]) {
        RED
    } else {
        OFF
    }
}

/// European style: a blue double flash followed by a pause.
fn ambulance_eu(t: f32) -> Color {
    let p = t.rem_euclid(0.9);
    if in_spans(p, &[(0.00, 0.12), (0.24, 0.36)]) {
        BLUE
    } else {
        OFF
    }
}

/// US style: red and white alternating flashes.
fn ambulance_us(t: f32) -> Color {
    let p = t.rem_euclid(0.6);
    if p < 0.20 {
        RED
    } else if in_span(p, 0.30, 0.50) {
        WHITE
    } else {
        OFF
    }
}

// ---------------------------------------------------------------------------
// Fire
// ---------------------------------------------------------------------------

/// Red double flash plus one white burst.
fn fire(t: f32) -> Color {
    let p = t.rem_euclid(0.8);
    if in_spans(p, &[(0.00, 0.12), (0.22, 0.34)]) {
        RED
    } else if in_span(p, 0.50, 0.62) {
        WHITE
    } else {
        OFF
    }
}

/// Rapid red/amber alternation.
fn fire_red(t: f32) -> Color {
    let p = t.rem_euclid(0.3);
    if p < 0.12 {
        RED
    } else if in_span(p, 0.15, 0.27) {
        AMBER
    } else {
        OFF
    }
}

// ---------------------------------------------------------------------------
// Plain strobes and beacons
// ---------------------------------------------------------------------------

fn strobe(color: Color, t: f32) -> Color {
    // 0.15 s cycle: 75 ms on, 75 ms off.
    let p = t.rem_euclid(0.15);
    if p < 0.075 {
        color
    } else {
        OFF
    }
}

fn strobe_white(t: f32) -> Color {
    strobe(WHITE, t)
}

fn strobe_red(t: f32) -> Color {
    strobe(RED, t)
}

fn strobe_blue(t: f32) -> Color {
    strobe(BLUE, t)
}

fn strobe_amber(t: f32) -> Color {
    strobe(AMBER, t)
}

fn beacon_amber(t: f32) -> Color {
    let p = t.rem_euclid(1.2);
    if p < 0.6 {
        AMBER
    } else {
        OFF
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_by_name_label_and_alias() {
        assert_eq!(find("police").unwrap().name, "police");
        assert_eq!(find("Police wig-wag").unwrap().name, "police-wigwag");
        assert_eq!(find("POLICE_FAST").unwrap().name, "police-fast");
        assert_eq!(find("firetruck").unwrap().name, "fire");
        assert_eq!(find("ambulance-eu").unwrap().name, "ambulance-eu");
        assert!(find("definitely-not-an-effect").is_none());
    }

    #[test]
    fn names_are_unique() {
        let mut names: Vec<&str> = CUSTOM_EFFECTS.iter().map(|e| e.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before, "duplicate custom effect name");
    }

    #[test]
    fn police_patterns() {
        assert_eq!(police(0.00), RED);
        assert_eq!(police(0.25), RED);
        assert_eq!(police(0.40), OFF);
        assert_eq!(police(0.55), BLUE);
        assert_eq!(police(0.85), OFF);
        assert_eq!(police(1.00), RED);

        assert_eq!(police_wigwag(0.10), RED);
        assert_eq!(police_wigwag(0.22), OFF);
        assert_eq!(police_wigwag(0.30), BLUE);
        assert_eq!(police_fast(0.05), RED);
        assert_eq!(police_fast(0.15), BLUE);
        assert_eq!(police_triple(0.02), RED);
        assert_eq!(police_triple(0.62), BLUE);
        assert_eq!(police_triple(0.40), OFF);
        assert_eq!(police_chase(0.05), RED);
        assert_eq!(police_chase(0.20), BLUE);
        assert_eq!(police_chase(0.30), OFF);
    }

    #[test]
    fn ambulance_patterns() {
        assert_eq!(ambulance(0.05), BLUE);
        assert_eq!(ambulance(0.50), WHITE);
        assert_eq!(ambulance(0.75), RED);
        assert_eq!(ambulance(0.30), OFF);

        assert_eq!(ambulance_eu(0.05), BLUE);
        assert_eq!(ambulance_eu(0.20), OFF);
        assert_eq!(ambulance_eu(0.30), BLUE);

        assert_eq!(ambulance_us(0.00), RED);
        assert_eq!(ambulance_us(0.35), WHITE);
        assert_eq!(ambulance_us(0.55), OFF);
    }

    #[test]
    fn fire_and_strobes() {
        assert_eq!(fire(0.05), RED);
        assert_eq!(fire(0.55), WHITE);
        assert_eq!(fire(0.40), OFF);
        assert_eq!(fire_red(0.20), AMBER);

        assert_eq!(strobe_white(0.00), WHITE);
        assert_eq!(strobe_white(0.08), OFF);
        assert_eq!(strobe_red(0.16), RED);
        assert_eq!(strobe_blue(0.00), BLUE);
        assert_eq!(strobe_amber(0.00), AMBER);
        assert_eq!(beacon_amber(0.10), AMBER);
        assert_eq!(beacon_amber(0.90), OFF);
    }

    #[test]
    fn every_pattern_returns_catalogue_colours() {
        let palette = [OFF, RED, BLUE, WHITE, AMBER];
        for effect in CUSTOM_EFFECTS {
            for step in 0..300 {
                let color = (effect.pattern)(step as f32 * 0.01);
                assert!(
                    palette.contains(&color),
                    "{} produced {:?}",
                    effect.name,
                    color
                );
            }
        }
    }

    #[test]
    fn colours_parse_names_and_hex() {
        assert_eq!(parse_color("red"), Some(RED));
        assert_eq!(parse_color("  BLUE "), Some(BLUE));
        assert_eq!(parse_color("#00FF00"), Some((0, 255, 0)));
        assert_eq!(parse_color("0a0b0c"), Some((10, 11, 12)));
        assert_eq!(parse_color("chartreuse"), None);
        assert_eq!(parse_color("#12345"), None);
    }

    #[test]
    fn sequences_parse_and_sample() {
        let seq = parse_sequence("red:100, off:100").unwrap();
        assert_eq!(seq.total_ms(), 200);
        assert_eq!(seq.sample(0.00), RED);
        assert_eq!(seq.sample(0.099), RED);
        assert_eq!(seq.sample(0.10), OFF);
        assert_eq!(seq.sample(0.20), RED);
        assert_eq!(seq.sample(1.35), OFF);

        let seq = parse_sequence("#ff0000:50,#0000ff:50").unwrap();
        assert_eq!(seq.sample(0.025), RED);
        assert_eq!(seq.sample(0.075), BLUE);
    }

    #[test]
    fn bad_sequences_are_rejected() {
        assert!(parse_sequence("").is_err());
        assert!(parse_sequence("red").is_err());
        assert!(parse_sequence("red:0").is_err());
        assert!(parse_sequence("red:abc").is_err());
        assert!(parse_sequence("notacolour:100").is_err());
    }
}
