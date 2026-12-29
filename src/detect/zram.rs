use std::fs;

use crate::color;
use crate::theme;
use super::{human_bytes, Row};

pub fn detect() -> Vec<Row> {
    let Ok(rd) = fs::read_dir("/sys/block") else {
        return vec![];
    };
    let (mut total, mut used, mut found) = (0u64, 0u64, false);
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("zram") {
            continue;
        }
        let path = entry.path();
        if let Ok(s) = fs::read_to_string(path.join("disksize")) {
            total += s.trim().parse::<u64>().unwrap_or(0);
            found = true;
        }
        if let Ok(s) = fs::read_to_string(path.join("memory_used")) {
            used += s.trim().parse::<u64>().unwrap_or(0);
        }
    }
    if !found {
        return vec![];
    }
    let pct = if total > 0 { used as f64 * 100.0 / total as f64 } else { 0.0 };
    vec![Row::new(
        "\u{f021}",
        theme::hardware(),
        "Zram",
        format!("{} / {} ({pct:.0}%)", human_bytes(used), human_bytes(total)),
    )
    .accented(color::pct_color(pct))]
}