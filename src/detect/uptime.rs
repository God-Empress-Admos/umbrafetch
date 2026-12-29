use crate::theme;
use super::{read, Row};

pub fn detect() -> Vec<Row> {
    let Some(uptime) = read("/proc/uptime") else {
        return vec![];
    };
    let Some(secs) = uptime.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()) else {
        return vec![];
    };
    vec![Row::new("\u{f017}", theme::system(), "Start Time", humanize(secs as u64))]
}

fn humanize(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        format!("{days} day{}, {hours} hour{}", if days > 1 { "s" } else { "" }, if hours > 1 { "s" } else { "" })
    } else if hours > 0 {
        format!("{hours} hour{}, {mins} mins", if hours > 1 { "s" } else { "" })
    } else {
        format!("{mins} mins")
    }
}