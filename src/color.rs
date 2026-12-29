//! Color palette and ANSI helpers.

/// Built-in palette: fallback accents (theme.rs) and traffic-light usage/temp colors.
pub const ORANGE: u8 = 208;
pub const YELLOW: u8 = 220;
pub const GREEN: u8 = 40;
pub const CYAN: u8 = 45;
pub const RED: u8 = 196;

pub fn icon(color: u8, glyph: &str) -> String {
    format!("\x1b[38;5;{color}m{glyph}\x1b[0m")
}

pub fn key(text: &str) -> String {
    format!("{BOLD}{text}\x1b[0m")
}

pub fn value(text: &str, color: Option<u8>) -> String {
    match color {
        Some(c) => format!("\x1b[38;5;{c}m{text}\x1b[0m"),
        None => text.to_string(),
    }
}

/// Usage percentage -> traffic-light color (green < 33, yellow < 66, orange < 90, red otherwise).
pub fn pct_color(pct: f64) -> Option<u8> {
    if pct < 33.0 {
        Some(GREEN)
    } else if pct < 66.0 {
        Some(YELLOW)
    } else if pct < 90.0 {
        Some(ORANGE)
    } else {
        Some(RED)
    }
}

/// Temperature -> traffic-light color (CPU and GPU).
pub fn temp_color(temp: f64) -> u8 {
    if temp < 50.0 {
        GREEN
    } else if temp < 75.0 {
        ORANGE
    } else {
        RED
    }
}

pub const RESET: &str = "\x1b[0m";
pub const BOLD: &str = "\x1b[1m";