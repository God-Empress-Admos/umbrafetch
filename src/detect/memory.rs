use crate::color;
use crate::theme;
use super::{read, Row};

pub fn detect() -> Vec<Row> {
    let Some(info) = read("/proc/meminfo") else {
        return vec![];
    };
    let (mut total, mut avail) = (0u64, 0u64);
    for line in info.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = rest.trim().split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail = rest.trim().split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0);
        }
    }
    if total == 0 {
        return vec![];
    }
    let used = total.saturating_sub(avail);
    let gib = 1_048_576.0; // KiB -> GiB
    let pct = used as f64 * 100.0 / total as f64;
    vec![Row::new(
        "\u{f1c0}",
        theme::hardware(),
        "RAM",
        format!("{:.2}/{:.2} GiB ({pct:.0}%)", used as f64 / gib, total as f64 / gib),
    )
    .accented(color::pct_color(pct))]
}