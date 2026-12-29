use crate::color;
use crate::theme;
use super::{hwmon_temp, read, read_trim, Row};

pub fn detect() -> Vec<Row> {
    let Some(cpuinfo) = read("/proc/cpuinfo") else {
        return vec![];
    };

    let mut model: Option<String> = None;
    let mut logical = 0usize;
    let mut current_mhz = 0.0f64;
    for line in cpuinfo.lines() {
        if line.starts_with("model name") && model.is_none() {
            model = line.split_once(':').map(|(_, v)| v.trim().to_string());
        } else if line.starts_with("processor") {
            logical += 1;
        } else if line.starts_with("cpu MHz") {
            if let Some(mhz) = line.split_once(':').and_then(|(_, v)| v.trim().parse::<f64>().ok()) {
                current_mhz = current_mhz.max(mhz);
            }
        }
    }
    let Some(model) = model else {
        return vec![];
    };

    // Max frequency: cpufreq sysfs first, current MHz as fallback.
    let ghz = read_trim("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        .and_then(|khz| khz.parse::<f64>().ok())
        .map(|khz| khz / 1_000_000.0)
        .or(if current_mhz > 0.0 { Some(current_mhz / 1_000.0) } else { None });

    let mut value = format!("{model} ({logical})");
    if let Some(ghz) = ghz {
        value.push_str(&format!(" @ {ghz:.2} GHz"));
    }

    // The temperature is colored on its own, so it is inlined into the value.
    if let Some(temp) = hwmon_temp(&["coretemp", "k10temp"]) {
        let colored = color::value(&format!("{temp:.1}\u{b0}C"), Some(color::temp_color(temp)));
        value.push_str(&format!(" \u{2013} {colored}"));
    }

    vec![Row::new("\u{f2db}", theme::hardware(), "CPU", value)]
}