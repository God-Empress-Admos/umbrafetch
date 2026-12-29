//! Block accents follow the Noctalia scheme in $XDG_CONFIG_HOME/umbriel/noctalia.toml.

use std::fs;
use std::sync::OnceLock;

use crate::color;

/// The three block accents as xterm-256 indices.
pub struct Theme {
    pub system: u8,
    pub desktop: u8,
    pub hardware: u8,
}

static THEME: OnceLock<Theme> = OnceLock::new();

fn get() -> &'static Theme {
    THEME.get_or_init(load)
}

/// System block accent.
pub fn system() -> u8 {
    get().system
}

/// Desktop block accent.
pub fn desktop() -> u8 {
    get().desktop
}

/// Hardware block accent.
pub fn hardware() -> u8 {
    get().hardware
}

fn load() -> Theme {
    from_umbriel().unwrap_or(Theme {
        system: color::ORANGE,
        desktop: color::CYAN,
        hardware: color::YELLOW,
    })
}

/// accent_primary/secondary/warning map to System/Desktop/Hardware; all three or fallback.
fn from_umbriel() -> Option<Theme> {
    let cfg = match std::env::var("XDG_CONFIG_HOME") {
        Ok(dir) => dir,
        Err(_) => format!("{}/.config", std::env::var("HOME").ok()?),
    };
    let text = fs::read_to_string(format!("{cfg}/umbriel/noctalia.toml")).ok()?;
    let (primary, secondary, warning) = parse_umbriel_colors(&text)?;
    Some(Theme {
        system: nearest_256(primary.0, primary.1, primary.2),
        desktop: nearest_256(secondary.0, secondary.1, secondary.2),
        hardware: nearest_256(warning.0, warning.1, warning.2),
    })
}

/// Scan the top-level `[colors]` table; sub-tables are ignored.
fn parse_umbriel_colors(text: &str) -> Option<((u8, u8, u8), (u8, u8, u8), (u8, u8, u8))> {
    let mut in_colors = false;
    let mut primary = None;
    let mut secondary = None;
    let mut warning = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            // Only the bare [colors] table counts; sub-tables are ignored.
            in_colors = line == "[colors]";
            continue;
        }
        if !in_colors {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(rgb) = parse_hex_rgb(value.trim().trim_matches('"')) else {
            continue;
        };
        match key.trim() {
            "accent_primary" => primary = Some(rgb),
            "accent_secondary" => secondary = Some(rgb),
            "warning" => warning = Some(rgb),
            _ => {}
        }
    }
    Some((primary?, secondary?, warning?))
}

/// `"#dad099FF"` / `"#dad099"` / `dad099` -> RGB; 6- or 8-digit hex, alpha ignored.
fn parse_hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let s = s.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    let b = s.as_bytes();
    if b.len() < 6 || !b[..6].iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let nib = |c: u8| match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => c - b'A' + 10,
    };
    let byte = |i: usize| nib(b[i]) << 4 | nib(b[i + 1]);
    Some((byte(0), byte(2), byte(4)))
}

/// Nearest xterm-256 index: squared distance over the standard palette.
fn nearest_256(r: u8, g: u8, b: u8) -> u8 {
    let mut best = 0u8;
    let mut best_dist = i32::MAX;
    for i in 0..256usize {
        let (pr, pg, pb) = palette_rgb(i);
        let d = sq(r as i32 - pr as i32) + sq(g as i32 - pg as i32) + sq(b as i32 - pb as i32);
        if d < best_dist {
            best_dist = d;
            best = i as u8;
        }
    }
    best
}

fn sq(x: i32) -> i32 {
    x * x
}

/// xterm-256 palette: 16 base/bright hardcoded, 216 cube + 24 gray computed.
const BASE: [(u8, u8, u8); 16] = [
    (0, 0, 0),
    (128, 0, 0),
    (0, 128, 0),
    (128, 128, 0),
    (0, 0, 128),
    (128, 0, 128),
    (0, 128, 128),
    (192, 192, 192),
    (128, 128, 128),
    (255, 0, 0),
    (0, 255, 0),
    (255, 255, 0),
    (0, 0, 255),
    (255, 0, 255),
    (0, 255, 255),
    (255, 255, 255),
];

fn palette_rgb(i: usize) -> (u8, u8, u8) {
    if i < 16 {
        return BASE[i];
    }
    if i < 232 {
        const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
        let n = i - 16;
        return (LEVELS[n / 36], LEVELS[(n / 6) % 6], LEVELS[n % 6]);
    }
    let g = (8 + 10 * (i - 232)) as u8;
    (g, g, g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_with_and_without_alpha() {
        assert_eq!(parse_hex_rgb("\"dad099FF\"".trim_matches('"')), Some((218, 208, 153)));
        assert_eq!(parse_hex_rgb("#dad099"), Some((218, 208, 153)));
        assert_eq!(parse_hex_rgb("dad099"), Some((218, 208, 153)));
        assert_eq!(parse_hex_rgb("#DAD099"), Some((218, 208, 153)));
        assert_eq!(parse_hex_rgb("#dad09"), None); // too short
        assert_eq!(parse_hex_rgb("#gggggg"), None); // not hex
        assert_eq!(parse_hex_rgb(""), None);
    }

    #[test]
    fn nearest_256_hits_exact_palette_colors() {
        // Cube corner, gray step, and white → bright 15 first.
        assert_eq!(nearest_256(95, 0, 0), 52);
        assert_eq!(nearest_256(238, 238, 238), 255);
        assert_eq!(nearest_256(255, 255, 255), 15);
    }

    #[test]
    fn nearest_256_picks_closest_palette_color() {
        // (218, 208, 153) sits closest to entry 186 = (215, 215, 135).
        assert_eq!(nearest_256(218, 208, 153), 186);
    }

    #[test]
    fn umbriel_colors_section_is_scoped() {
        let fixture = "\
[colors]
background = \"#21201cFF\"
accent_primary = \"#dad099FF\"
accent_secondary = \"#cdc7adFF\"
warning = \"#bdd6aeFF\"

[colors.border]
focused = \"#dad099FF\"
";
        let (p, s, w) = parse_umbriel_colors(fixture).unwrap();
        assert_eq!(p, (218, 208, 153));
        assert_eq!(s, (205, 199, 173));
        assert_eq!(w, (189, 214, 174));
    }

    #[test]
    fn umbriel_missing_or_subtable_role_falls_back() {
        // A missing role -> None -> the built-in palette.
        let fixture = "[colors]\naccent_primary = \"#dad099FF\"\naccent_secondary = \"#cdc7adFF\"\n";
        assert!(parse_umbriel_colors(fixture).is_none());
        // Roles inside [colors.*] sub-tables are ignored.
        let fixture = "[colors.border]\naccent_primary = \"#dad099FF\"\n";
        assert!(parse_umbriel_colors(fixture).is_none());
    }
}