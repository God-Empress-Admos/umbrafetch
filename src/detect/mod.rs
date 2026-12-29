mod board;
mod compositor;
mod cpu;
mod de;
mod display;
mod disk;
mod gpu;
mod installed;
mod kernel;
mod loginmanager;
mod memory;
mod packages;
mod pkgdb;
mod shell;
mod terminal;
mod uptime;
mod zram;

use std::fs::{self, File};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;

use crate::color;

/// "Name version" with the version accented; falls back to the name.
pub fn named_version(name: &str, version: Option<&str>, accent: u8) -> String {
    match version {
        Some(v) => format!("{name} {}", color::value(v, Some(accent))),
        None => name.to_string(),
    }
}

/// Set from --aur: enables the (slower) AUR package counter.
static AUR: AtomicBool = AtomicBool::new(false);

pub fn set_aur(on: bool) {
    AUR.store(on, Ordering::Relaxed);
}

/// One rendered line: colored icon, bold key, value (optionally accented).
pub struct Row {
    pub icon: &'static str,
    pub icon_color: u8,
    pub key: &'static str,
    pub value: String,
    /// Optional color for the value (usage percentages, temps, ...).
    pub accent: Option<u8>,
}

impl Row {
    pub fn new(icon: &'static str, icon_color: u8, key: &'static str, value: impl Into<String>) -> Self {
        Row { icon, icon_color, key, value: value.into(), accent: None }
    }

    pub fn accented(mut self, accent: Option<u8>) -> Self {
        self.accent = accent;
        self
    }
}

/// Info blocks, separated by blank lines (system / desktop / hardware).
pub type Results = Vec<Vec<Row>>;

pub fn collect() -> Results {
    // Heavy modules get threads; the /proc scan goes first (biggest cost, shared).
    thread::scope(|scope| {
        let h_procs = scope.spawn(processes);
        let h_packages = scope.spawn(packages::detect);
        let h_gpu = scope.spawn(gpu::detect);
        let h_display = scope.spawn(display::detect);
        let h_cpu = scope.spawn(cpu::detect);
        let h_disk = scope.spawn(disk::detect);

        let mut system = os::detect();
        // The kernel follows the OS row.
        system.extend(kernel::detect());
        system.extend(h_packages.join().unwrap_or_default());
        system.extend(shell::detect());
        system.extend(installed::detect());
        system.extend(uptime::detect());

        // Cheap: one env lookup plus a cached package lookup.
        let mut desktop = de::detect();
        // Umbriel follows the DE row.
        desktop.extend(compositor::detect());
        desktop.extend(loginmanager::detect());
        desktop.extend(terminal::detect());

        let mut hardware = board::detect();
        hardware.extend(h_cpu.join().unwrap_or_default());
        hardware.extend(h_gpu.join().unwrap_or_default());
        hardware.extend(memory::detect());
        // Zram follows the RAM row.
        hardware.extend(zram::detect());
        hardware.extend(h_disk.join().unwrap_or_default());
        hardware.extend(h_display.join().unwrap_or_default());
        h_procs.join().ok();

        vec![system, desktop, hardware]
    })
}

mod os {
    use super::*;

    pub fn detect() -> Vec<Row> {
        let pretty = fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("PRETTY_NAME="))
                    .map(|l| l.trim_start_matches("PRETTY_NAME=").trim_matches('"').to_string())
            })
            .unwrap_or_else(|| "Linux".to_string());
        vec![Row::new("\u{f17c}", super::super::theme::system(), "OS", format!("{pretty} {}", std::env::consts::ARCH))]
    }
}

// ---------------------------------------------------------------- helpers

pub fn read(path: &str) -> Option<String> {
    fs::read_to_string(path).ok()
}

pub fn read_trim(path: &str) -> Option<String> {
    read(path).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

static PROCS: OnceLock<Vec<String>> = OnceLock::new();

/// Running process names (/proc/*/comm), cached; sharded scan with raw reads.
pub fn processes() -> &'static [String] {
    PROCS.get_or_init(|| {
        let mut pids: Vec<u32> = Vec::new();
        if let Ok(rd) = fs::read_dir("/proc") {
            for entry in rd.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if let Ok(pid) = name.parse() {
                        pids.push(pid);
                    }
                }
            }
        }
        pids.sort_unstable();
        // 8 shards; the scan is syscall-bound and overlaps well.
        let shards = 8usize;
        let mut out: Vec<String> = Vec::with_capacity(pids.len());
        thread::scope(|scope| {
            let mut handles = Vec::new();
            for chunk in pids.chunks(pids.len().div_ceil(shards).max(1)) {
                handles.push(scope.spawn(move || {
                    let mut local = Vec::with_capacity(chunk.len());
                    for &pid in chunk {
                        let mut buf = [0u8; 32];
                        if let Ok(mut f) = File::open(format!("/proc/{pid}/comm")) {
                            if let Ok(n) = f.read(&mut buf) {
                                let comm = String::from_utf8_lossy(&buf[..n]);
                                let comm = comm.trim();
                                if !comm.is_empty() {
                                    local.push(comm.to_string());
                                }
                            }
                        }
                    }
                    local
                }));
            }
            for h in handles {
                if let Ok(local) = h.join() {
                    out.extend(local);
                }
            }
        });
        out
    })
}

/// Re-exported for the detect modules' `super::pkg_version` imports.
pub use pkgdb::pkg_version;

/// Human-readable byte size: "0 B", "62.60 GiB", "1.23 TiB".
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.2} {}", UNITS[unit])
    }
}

/// "Family size" -> "Family, size" when the trailing word is a number.
pub fn family_size(value: &str) -> String {
    match value.rsplit_once(' ') {
        Some((family, size)) => match size.parse::<f64>() {
            Ok(n) => format!("{}, {}", family.trim(), trim_size(n)),
            Err(_) => value.to_string(),
        },
        None => value.to_string(),
    }
}

/// 12.0 -> "12", 10.5 -> "10.5".
pub fn trim_size(s: f64) -> String {
    if (s - s.round()).abs() < f64::EPSILON {
        format!("{}", s as i64)
    } else {
        format!("{s}")
    }
}

/// First matching hwmon temperature (millidegrees -> degrees) for one of `names`.
pub fn hwmon_temp(names: &[&str]) -> Option<f64> {
    let rd = fs::read_dir("/sys/class/hwmon").ok()?;
    for hw in rd.flatten() {
        let path = hw.path();
        // Unreadable sensor names (virtual/legacy) are skipped.
        let Ok(name) = fs::read_to_string(path.join("name")) else {
            continue;
        };
        if names.iter().any(|n| name.trim() == *n) {
            if let Ok(t) = fs::read_to_string(path.join("temp1_input")) {
                if let Ok(milli) = t.trim().parse::<i64>() {
                    return Some(milli as f64 / 1000.0);
                }
            }
        }
    }
    None
}
