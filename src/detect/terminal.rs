use std::env;

use crate::theme;
use super::{named_version, pkg_version, processes, read, trim_size, Row};

/// (process name, display name, package name)
const TERMINALS: [(&str, &str, &str); 6] = [
    ("konsole", "Konsole", "konsole"),
    ("kitty", "Kitty", "kitty"),
    ("alacritty", "Alacritty", "alacritty"),
    ("foot", "foot", "foot"),
    ("wezterm", "WezTerm", "wezterm"),
    ("ghostty", "Ghostty", "ghostty"),
];

/// Desktop entry IDs the xdg-terminals lists may name.
const XDG_ENTRIES: [(&str, &str); 6] = [
    ("Alacritty.desktop", "alacritty"),
    ("kitty.desktop", "kitty"),
    ("com.mitchellh.ghostty.desktop", "ghostty"),
    ("foot.desktop", "foot"),
    ("org.wezfurlong.wezterm.desktop", "wezterm"),
    ("org.kde.konsole.desktop", "konsole"),
];

pub fn detect() -> Vec<Row> {
    // Env hints first, process scan second, preferred-terminal lists last.
    let found = if env::var("KITTY_WINDOW_ID").is_ok() {
        Some("kitty")
    } else if env::var("WEZTERM_PANE").is_ok() {
        Some("wezterm")
    } else if let Ok(program) = env::var("TERM_PROGRAM") {
        let program = program.to_lowercase();
        TERMINALS.iter().find(|(proc, _, _)| proc == &program).map(|(proc, _, _)| *proc)
    } else {
        TERMINALS
            .iter()
            .find(|(proc, _, _)| processes().iter().any(|p| comm_matches(p, proc)))
            .map(|(proc, _, _)| *proc)
    }
    .or_else(xdg_fallback);

    let Some(proc) = found else {
        return vec![];
    };
    let (_, name, pkg) = TERMINALS.iter().find(|(p, _, _)| *p == proc).unwrap();
    let value = named_version(name, pkg_version(pkg).as_deref(), theme::desktop());
    let mut rows = vec![Row::new("\u{f120}", theme::desktop(), "Terminal", value)];
    if let Some(font) = terminal_font(proc) {
        rows.push(Row::new("\u{f031}", theme::desktop(), "Terminal Font", font));
    }
    rows
}

/// /proc comm is capped at 15 chars, so an exact 15-char prefix also matches.
fn comm_matches(comm: &str, proc: &str) -> bool {
    comm == proc || (comm.len() == 15 && proc.starts_with(comm))
}

/// Process name for a desktop entry ID from an xdg-terminals list.
fn xdg_entry_proc(entry: &str) -> Option<&'static str> {
    XDG_ENTRIES.iter().find(|(id, _)| *id == entry).map(|(_, proc)| *proc)
}

/// First known entry in list data; comments and blank lines are skipped.
fn parse_xdg_list(data: &str) -> Option<&'static str> {
    data.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .find_map(xdg_entry_proc)
}

/// Preferred terminal from the xdg-terminals lists; home before system dirs.
fn xdg_fallback() -> Option<&'static str> {
    let home = match env::var("XDG_CONFIG_HOME") {
        Ok(dir) => dir,
        Err(_) => format!("{}/.config", env::var("HOME").ok()?),
    };
    let dirs = env::var("XDG_CONFIG_DIRS").unwrap_or_else(|_| "/etc/xdg".to_string());
    let mut names = vec![];
    if let Ok(desktop) = env::var("XDG_CURRENT_DESKTOP") {
        // The ${desktop} prefix matches XDG_CURRENT_DESKTOP entries, lowercased.
        for part in desktop.split(':') {
            let part = part.trim().to_lowercase();
            if !part.is_empty() {
                names.push(format!("{part}-xdg-terminals.list"));
            }
        }
    }
    names.push("xdg-terminals.list".to_string());
    for root in std::iter::once(home.as_str()).chain(dirs.split(':')) {
        for name in &names {
            if let Some(data) = read(&format!("{root}/{name}")) {
                if let Some(proc) = parse_xdg_list(&data) {
                    return Some(proc);
                }
            }
        }
    }
    None
}

/// Font from the terminal's config; a parseable config file yields the font.
fn terminal_font(proc: &str) -> Option<String> {
    let cfg = match env::var("XDG_CONFIG_HOME") {
        Ok(dir) => format!("{dir}/{proc}"),
        Err(_) => format!("{}/.config/{proc}", env::var("HOME").ok()?),
    };
    if proc == "alacritty" {
        let data = read(&format!("{cfg}/alacritty.toml"))?;
        return parse_alacritty_toml(&data);
    }
    if proc == "kitty" {
        let data = read(&format!("{cfg}/kitty.conf"))?;
        return parse_kitty_conf(&data);
    }
    if proc == "ghostty" {
        let data = read(&format!("{cfg}/config"))?;
        return parse_ghostty_config(&data);
    }
    if proc == "foot" {
        let data = read(&format!("{cfg}/foot.ini"))?;
        return parse_foot_ini(&data);
    }
    if proc == "konsole" {
        return parse_konsole_profile();
    }
    None
}

/// Alacritty TOML: in `[font]`, `family = "X"` and `size = N`.
fn parse_alacritty_toml(data: &str) -> Option<String> {
    let mut in_font = false;
    let mut family: Option<String> = None;
    let mut size: Option<f64> = None;
    for line in data.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_font = line.trim_matches(|c| c == '[' || c == ']') == "font";
            continue;
        }
        if !in_font {
            continue;
        }
        if family.is_none() {
            if let Some(rest) = line.find("family = \"").map(|i| &line[i + 10..]) {
                if let Some(end) = rest.find('"') {
                    family = Some(rest[..end].to_string());
                }
            }
        }
        if size.is_none() {
            if let Some(rest) = line.strip_prefix("size") {
                if let Some(v) = rest.trim().strip_prefix('=') {
                    size = v.trim().parse().ok();
                }
            }
        }
    }
    match (family, size) {
        (Some(f), Some(s)) => Some(format!("{f}, {}", trim_size(s))),
        (Some(f), None) => Some(f),
        _ => None,
    }
}

/// Kitty conf: `font_family X` and `font_size N`.
fn parse_kitty_conf(data: &str) -> Option<String> {
    let mut family: Option<String> = None;
    let mut size: Option<f64> = None;
    for line in data.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("font_family") {
            let rest = rest.trim();
            if !rest.is_empty() && !rest.starts_with('-') {
                family = Some(rest.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("font_size") {
            size = rest.trim().parse().ok();
        }
    }
    match (family, size) {
        (Some(f), Some(s)) => Some(format!("{f}, {}", trim_size(s))),
        (Some(f), None) => Some(f),
        _ => None,
    }
}

/// Ghostty config: flat key–value pairs, `font-family = X`, `font-size = N`.
fn parse_ghostty_config(data: &str) -> Option<String> {
    let mut family: Option<String> = None;
    let mut size: Option<f64> = None;
    for line in data.lines() {
        let line = line.trim();
        if family.is_none() {
            // The '=' check skips variants like font-family-bold.
            if let Some(rest) = line.strip_prefix("font-family").map(str::trim_start) {
                if let Some(v) = rest.strip_prefix('=').map(|v| v.trim().trim_matches('"')) {
                    if !v.is_empty() {
                        family = Some(v.to_string());
                    }
                }
            }
        }
        if size.is_none() {
            if let Some(rest) = line.strip_prefix("font-size").map(str::trim_start) {
                if let Some(v) = rest.strip_prefix('=') {
                    size = v.trim().parse().ok();
                }
            }
        }
    }
    match (family, size) {
        (Some(f), Some(s)) => Some(format!("{f}, {}", trim_size(s))),
        (Some(f), None) => Some(f),
        _ => None,
    }
}

/// foot.ini: fontconfig pattern in the main section, e.g. `font=JetBrainsMono:size=12`.
fn parse_foot_ini(data: &str) -> Option<String> {
    let mut in_main = true; // keys before any section header belong to main
    let mut font: Option<String> = None;
    for line in data.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            let section = line.trim_matches(|c| c == '[' || c == ']');
            in_main = section.is_empty() || section == "main";
            continue;
        }
        if in_main && font.is_none() {
            if let Some(v) = line.strip_prefix("font=").map(str::trim) {
                if !v.is_empty() {
                    font = Some(v.to_string());
                }
            }
        }
    }
    // First entry of the fallback list is the primary.
    let primary = font?.split(',').next()?.trim().to_string();
    let mut family: Option<String> = None;
    let mut size: Option<f64> = None;
    for part in primary.split(':') {
        if let Some(v) = part.strip_prefix("size=") {
            size = v.parse().ok();
        } else if family.is_none() && !part.contains('=') && !part.is_empty() {
            family = Some(part.to_string());
        }
    }
    match (family, size) {
        (Some(f), Some(s)) => Some(format!("{f}, {}", trim_size(s))),
        (Some(f), None) => Some(f),
        _ => None,
    }
}

/// Profile names from DefaultProfile=/Parent=; reject anything escaping the data dir.
fn is_profile_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::{is_profile_name, parse_xdg_list};

    #[test]
    fn rejects_traversal_and_dotfiles() {
        assert!(is_profile_name("My Profile.profile"));
        assert!(!is_profile_name(""));
        assert!(!is_profile_name("../../etc/passwd"));
        assert!(!is_profile_name(".hidden"));
        assert!(!is_profile_name("sub/dir"));
    }

    #[test]
    fn parses_xdg_list() {
        // Comments and blanks skipped; first known entry wins.
        assert_eq!(
            parse_xdg_list("# preferred\n\norg.kde.konsole.desktop\nfoot.desktop\n"),
            Some("konsole")
        );
        assert_eq!(parse_xdg_list("Alacritty.desktop\n"), Some("alacritty"));
        assert_eq!(parse_xdg_list("some.unknown.desktop\nkitty.desktop\n"), Some("kitty"));
        assert_eq!(parse_xdg_list("# nothing known\n"), None);
    }
}

/// Konsole: DefaultProfile= names the active profile; Parent= chains inheritance.
fn parse_konsole_profile() -> Option<String> {
    let home = env::var("HOME").ok()?;
    let cfg = match env::var("XDG_CONFIG_HOME") {
        Ok(dir) => dir,
        Err(_) => format!("{home}/.config"),
    };
    let profiles = match env::var("XDG_DATA_HOME") {
        Ok(dir) => format!("{dir}/konsole"),
        Err(_) => format!("{home}/.local/share/konsole"),
    };
    let rc_data = read(&format!("{cfg}/konsolerc"))?;
    let profile = rc_data
        .lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("DefaultProfile="))?
        .trim();
    if !is_profile_name(profile) {
        return None;
    }
    let mut path = format!("{profiles}/{profile}");
    for _ in 0..8 {
        let data = read(&path)?;
        let mut font: Option<String> = None;
        let mut parent: Option<String> = None;
        for line in data.lines() {
            let line = line.trim();
            if font.is_none() {
                if let Some(v) = line.strip_prefix("Font=").map(str::trim) {
                    if !v.is_empty() {
                        font = Some(v.to_string());
                    }
                }
            }
            if parent.is_none() {
                if let Some(v) = line.strip_prefix("Parent=").map(str::trim) {
                    parent = Some(v.to_string());
                }
            }
        }
        if let Some(font) = font {
            return konsole_font_string(&font);
        }
        let parent = parent?;
        if parent == "FALLBACK/" {
            return None;
        }
        if !is_profile_name(&parent) {
            return None;
        }
        path = format!("{profiles}/{parent}");
    }
    None
}

/// XLogicalFont "Hack,9,-1,5,...": family and point size are fields 1–2.
fn konsole_font_string(font: &str) -> Option<String> {
    let mut fields = font.split(',');
    let family = fields.next()?.trim();
    if family.is_empty() {
        return None;
    }
    match fields.next().and_then(|s| s.trim().parse::<f64>().ok()) {
        Some(s) => Some(format!("{family}, {}", trim_size(s))),
        None => Some(family.to_string()),
    }
}
