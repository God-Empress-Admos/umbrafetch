//! Flat rows per category: header, then rows with tree connectors, icons, bold keys.

use std::borrow::Cow;

use crate::color;
use crate::detect::{Results, Row};
use crate::theme;

/// Category titles; accents come from the active Noctalia theme.
const CATEGORIES: [&str; 3] = ["System", "Desktop", "Hardware"];

/// Drops control chars from untrusted values; umbrafetch's own RESET/256-fg pass through.
fn sanitize(text: &str) -> Cow<'_, str> {
    let keep = |c: char| matches!(c as u32, 0x20..=0x7e) || c as u32 >= 0xa0;
    if text.chars().all(keep) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '\x1b' {
            if let Some(seq) = own_sequence(rest) {
                out.push_str(seq);
                rest = &rest[seq.len()..];
                continue;
            }
            // Foreign ESC: dropped; scanning resumes after it.
            rest = &rest[c.len_utf8()..];
            continue;
        }
        if keep(c) {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    Cow::Owned(out)
}

/// RESET or a 256-color foreground sequence, if `text` starts with one.
fn own_sequence(text: &str) -> Option<&str> {
    if text.starts_with(color::RESET) {
        return Some(color::RESET);
    }
    const FG: &str = "\x1b[38;5;";
    let rest = text.strip_prefix(FG)?;
    let end = rest.find('m')?;
    let (digits, _) = rest.split_at(end);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let idx: u32 = digits.parse().ok()?;
    if idx > 255 {
        return None;
    }
    Some(&text[..FG.len() + end + 1])
}

pub fn render(results: &Results) -> String {
    let mut info = String::new();
    let mut first = true;
    for (i, block) in results.iter().enumerate() {
        // Empty groups are skipped.
        if block.is_empty() {
            continue;
        }
        if !first {
            info.push('\n');
        }
        first = false;
        if let Some(name) = CATEGORIES.get(i) {
            let accent = match i {
                0 => theme::system(),
                1 => theme::desktop(),
                _ => theme::hardware(),
            };
            info.push_str(&format!("{}{}\n", color::BOLD, color::value(name, Some(accent))));
        }
        let last = block.len() - 1;
        for (j, row) in block.iter().enumerate() {
            // Connectors: ┌ first, ├ middle, └ last.
            let conn = if j == last { "└" } else if j == 0 { "┌" } else { "├" };
            render_row(&mut info, row, conn);
        }
    }
    info
}

/// One row: connector, icon, bold key, value.
fn render_row(out: &mut String, row: &Row, conn: &str) {
    out.push_str(&format!(
        "{} {} {} {}{}\n",
        color::icon(row.icon_color, conn),
        color::icon(row.icon_color, row.icon),
        color::key(row.key),
        color::value(&sanitize(&row.value), row.accent),
        color::RESET
    ));
}

#[cfg(test)]
mod tests {
    use super::sanitize;
    use crate::color;

    #[test]
    fn clean_values_pass_through() {
        assert_eq!(sanitize("ROG CROSSHAIR X670E GENE"), "ROG CROSSHAIR X670E GENE");
        assert_eq!(sanitize(""), "");
    }

    #[test]
    fn c0_del_and_c1_are_stripped() {
        // The foreign ESC is stripped; the rest survives as harmless text.
        assert_eq!(sanitize("board\x1b[31mname"), "board[31mname");
        assert_eq!(sanitize("a\nb\tc\x00d\x7f\u{85}e"), "abcde");
    }

    #[test]
    fn unicode_survives() {
        assert_eq!(sanitize("Café 7900 XT – €123"), "Café 7900 XT – €123");
    }

    #[test]
    fn own_color_sequences_pass_through() {
        // Exactly what color.rs emits for values: palette foreground + RESET.
        let s = format!("{}6.8.4{}", color::value("6.8.4", Some(color::CYAN)), color::RESET);
        assert_eq!(sanitize(&s), s);
        // Every built-in palette index, and RESET alone.
        for c in [color::ORANGE, color::YELLOW, color::GREEN, color::CYAN, color::RED] {
            let s = format!("\x1b[38;5;{c}m50.1°C\x1b[0m");
            assert_eq!(sanitize(&s), s);
        }
        // Theme-derived accents: arbitrary valid indices (0-255).
        for c in [0u8, 100, 186, 253, 255] {
            let s = format!("\x1b[38;5;{c}m50.1°C\x1b[0m");
            assert_eq!(sanitize(&s), s);
        }
    }

    #[test]
    fn foreign_sequences_are_stripped() {
        // SGR, cursor movement, OSC and CSI are dropped.
        assert_eq!(sanitize("\x1b[1;31mx"), "[1;31mx");
        assert_eq!(sanitize("\x1b[2Jclear"), "[2Jclear");
        assert_eq!(sanitize("\x1b]0;title\x07x"), "]0;titlex");
        assert_eq!(sanitize("a\x1b[38;5;45mb\x1b[38;5;999mc"), "a\x1b[38;5;45mb[38;5;999mc");
        // 256 is one past the valid range — dropped.
        assert_eq!(sanitize("\x1b[38;5;256mx"), "[38;5;256mx");
    }
}