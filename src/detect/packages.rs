use std::fs;
use std::process::Command;
use std::sync::atomic::Ordering;

use crate::theme;
use super::{pkgdb, Row, AUR};

pub fn detect() -> Vec<Row> {
    // Cached pacman scan, shared with the version lookups: db walked once.
    let (count, label) = pkgdb::packages();
    let flatpak = count_dir("/var/lib/flatpak/app") + home_flatpak();
    let appimage = appimage_count();
    // AUR needs pacman -Qm, so it's opt-in via --aur and pacman-only.
    let aur = if AUR.load(Ordering::Relaxed) && pkgdb::has_db() {
        aur_count()
    } else {
        None
    };

    if count == 0 && flatpak == 0 && appimage == 0 && aur.unwrap_or(0) == 0 {
        return vec![];
    }

    // "1427 (pacman)"; other sources fold into the one line.
    let mut value = if label.is_empty() { count.to_string() } else { format!("{count} ({label})") };
    if flatpak > 0 {
        let noun = if flatpak > 1 { "flatpaks" } else { "flatpak" };
        value.push_str(&format!(", {flatpak} ({noun})"));
    }
    if appimage > 0 {
        let noun = if appimage > 1 { "appimages" } else { "appimage" };
        value.push_str(&format!(", {appimage} ({noun})"));
    }
    if let Some(aur) = aur {
        if aur > 0 {
            value.push_str(&format!(", {aur} (aur)"));
        }
    }
    vec![Row::new("\u{f187}", theme::system(), "Packages", value)]
}

fn count_dir(path: &str) -> usize {
    fs::read_dir(path).map(|rd| rd.flatten().count()).unwrap_or(0)
}

fn home_flatpak() -> usize {
    match std::env::var("HOME") {
        Ok(home) => count_dir(&format!("{home}/.local/share/flatpak/app")),
        Err(_) => 0,
    }
}

/// *Installed* AppImages in conventional run locations only.
fn appimage_count() -> usize {
    let mut dirs: Vec<String> = vec!["/usr/local/bin".to_string(), "/opt".to_string()];
    if let Ok(home) = std::env::var("HOME") {
        for sub in ["Applications", "AppImages"] {
            dirs.push(format!("{home}/{sub}"));
        }
    }
    dirs.iter().map(|d| count_appimages(d, 0)).sum()
}

fn count_appimages(dir: &str, depth: usize) -> usize {
    if depth > 2 {
        return 0;
    }
    let mut n = 0;
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".appimage") {
                n += 1;
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                if let Some(p) = path.to_str() {
                    n += count_appimages(p, depth + 1);
                }
            }
        }
    }
    n
}

/// `pacman -Qm`: one "name version" line per foreign (AUR/user-built) package.
fn aur_count() -> Option<usize> {
    // Absolute path keeps the lookup off $PATH.
    let out = Command::new("/usr/bin/pacman").arg("-Qm").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    Some(text.lines().filter(|l| !l.trim().is_empty()).count())
}
