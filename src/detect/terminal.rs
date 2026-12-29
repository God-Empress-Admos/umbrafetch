use std::env;
use std::fs;

use crate::theme;
use super::{family_size, named_version, pkg_version, processes, read, trim_size, Row};

/// (process name, display name, package name)
const TERMINALS: [(&str, &str, &str); 18] = [
    ("konsole", "Konsole", "konsole"),
    ("kwi", "Kwi", "kwi"),
    ("kitty", "Kitty", "kitty"),
    ("alacritty", "Alacritty", "alacritty"),
    ("foot", "foot", "foot"),
    ("wezterm", "WezTerm", "wezterm"),
    ("ghostty", "Ghostty", "ghostty"),
    ("tilix", "Tilix", "tilix"),
    ("terminator", "Terminator", "terminator"),
    ("xterm", "xterm", "xterm"),
    // A multiplexer; the $TMUX hint is definitive.
    ("tmux", "tmux", "tmux"),
    ("sakura", "Sakura", "sakura"),
    ("tilda", "Tilda", "tilda"),
    // comm truncated by the 15-char /proc cap — see comm_matches().
    ("gnome-terminal-server", "GNOME Terminal", "gnome-terminal"),
    // Fedora 42+'s GNOME Terminal replacement.
    ("kgx", "Console", "gnome-console"),
    // Fedora 45's / Ubuntu 26.04's default terminal.
    ("ptyxis", "Ptyxis", "ptyxis"),
    ("xfce4-terminal", "Xfce Terminal", "xfce4-terminal"),
    // Font lives in a cosmic-config RON file (release layouts differ).
    ("cosmic-term", "COSMIC Terminal", "cosmic-term"),
];

pub fn detect() -> Vec<Row> {
    // Env hints first, process scan second.
    let found = if env::var("TMUX").is_ok() {
        // Definitive; wins over the outer emulator's hints.
        Some("tmux")
    } else if env::var("KITTY_WINDOW_ID").is_ok() {
        Some("kitty")
    } else if env::var("WEZTERM_PANE").is_ok() {
        Some("wezterm")
    } else if env::var("GNOME_TERMINAL_SERVICE").is_ok() {
        // Set for every child process — backs up the truncated scan.
        Some("gnome-terminal-server")
    } else if let Ok(program) = env::var("TERM_PROGRAM") {
        let program = program.to_lowercase();
        TERMINALS.iter().find(|(proc, _, _)| proc == &program).map(|(proc, _, _)| *proc)
    } else {
        TERMINALS
            .iter()
            .find(|(proc, _, _)| processes().iter().any(|p| comm_matches(p, proc)))
            .map(|(proc, _, _)| *proc)
    };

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

/// Font from the terminal's config; dconf-only terminals and tmux return None.
fn terminal_font(proc: &str) -> Option<String> {
    if proc == "xfce4-terminal" {
        // Xfce nests its config one level deeper than {cfg}/{proc}.
        let dir = match env::var("XDG_CONFIG_HOME") {
            Ok(dir) => format!("{dir}/xfce4/terminal"),
            Err(_) => format!("{}/.config/xfce4/terminal", env::var("HOME").ok()?),
        };
        let data = read(&format!("{dir}/terminalrc"))?;
        return parse_xfce_terminalrc(&data);
    }
    if proc == "cosmic-term" {
        // Probe both cosmic-config roots; release layouts differ.
        let cfg = match env::var("XDG_CONFIG_HOME") {
            Ok(dir) => dir,
            Err(_) => format!("{}/.config", env::var("HOME").ok()?),
        };
        for root in [
            format!("{cfg}/cosmic/com.system76.CosmicTerm"),
            format!("{cfg}/cosmic-term"),
        ] {
            if let Some(font) = find_cosmic_font(&root, 0) {
                return Some(font);
            }
        }
        return None;
    }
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
    if proc == "sakura" {
        let data = read(&format!("{cfg}/sakura.conf"))?;
        return parse_sakura_conf(&data);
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

/// sakura.conf: `font=` holds a Pango description; matching the '=' avoids collisions.
fn parse_sakura_conf(data: &str) -> Option<String> {
    let value = data
        .lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("font="))?
        .trim();
    if value.is_empty() {
        return None;
    }
    Some(family_size(value))
}

/// Profile names from DefaultProfile=/Parent=; reject anything escaping the data dir.
fn is_profile_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.starts_with('.')
}

/// Scan for the cosmic font file; depth/size caps bound the walk.
fn find_cosmic_font(dir: &str, depth: u32) -> Option<String> {
    if depth > 3 {
        return None;
    }
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if let Some(font) = find_cosmic_font(&entry.path().to_string_lossy(), depth + 1) {
                return Some(font);
            }
        } else if meta.len() < 256 * 1024 {
            let Ok(data) = fs::read_to_string(entry.path()) else { continue };
            if let Some(font) = parse_cosmic_ron(&data) {
                return Some(font);
            }
        }
    }
    None
}

/// cosmic-term config: RON struct with `font_name: "X"` and `font_size: N`.
fn parse_cosmic_ron(data: &str) -> Option<String> {
    let mut family: Option<String> = None;
    let mut size: Option<f64> = None;
    for line in data.lines() {
        let line = line.trim();
        if family.is_none() {
            if let Some(rest) = ron_value(line, "font_name") {
                if let Some(start) = rest.find('"') {
                    if let Some(end) = rest[start + 1..].find('"') {
                        let v = &rest[start + 1..start + 1 + end];
                        if !v.is_empty() {
                            family = Some(v.to_string());
                        }
                    }
                }
            }
        }
        if size.is_none() {
            if let Some(rest) = ron_value(line, "font_size") {
                let num: String = rest
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if let Ok(v) = num.parse::<f64>() {
                    size = Some(v);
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

/// Value after `key:`/`key =`; the key ends at the separator.
fn ron_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key)?;
    let body = rest.trim_start();
    match body.chars().next() {
        Some(':') | Some('=') => Some(body[1..].trim_start()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{is_profile_name, parse_cosmic_ron, parse_sakura_conf, ron_value};

    #[test]
    fn rejects_traversal_and_dotfiles() {
        assert!(is_profile_name("My Profile.profile"));
        assert!(!is_profile_name(""));
        assert!(!is_profile_name("../../etc/passwd"));
        assert!(!is_profile_name(".hidden"));
        assert!(!is_profile_name("sub/dir"));
    }

    #[test]
    fn parses_sakura_font() {
        // Fallback list, style suffix, and distinct-key cases.
        assert_eq!(
            parse_sakura_conf("[sakura]\nfont=Ubuntu Mono,monospace 13\nscrollbar=false\n"),
            Some("Ubuntu Mono,monospace, 13".to_string())
        );
        assert_eq!(
            parse_sakura_conf("font=HackGen Console,Regular 14\n"),
            Some("HackGen Console,Regular, 14".to_string())
        );
        assert_eq!(
            parse_sakura_conf("font_size_accelerator=4\nfont=monospace\n"),
            Some("monospace".to_string())
        );
        assert_eq!(parse_sakura_conf("font=\n"), None);
        assert_eq!(parse_sakura_conf("scrollbar=false\n"), None);
    }

    #[test]
    fn parses_cosmic_ron_font() {
        // font_size_zoom_step_mul_100 stays distinct from font_size.
        assert_eq!(
            parse_cosmic_ron(
                "(\n    app_theme: System,\n    font_name: \"JetBrains Mono\",\n    font_size: 12,\n    font_size_zoom_step_mul_100: 100,\n)"
            ),
            Some("JetBrains Mono, 12".to_string())
        );
        // serde-style '=' separator, family only.
        assert_eq!(
            parse_cosmic_ron("font_name = \"FiraCode Nerd Font\"\n"),
            Some("FiraCode Nerd Font".to_string())
        );
        // Empty family is rejected.
        assert_eq!(parse_cosmic_ron("font_name: \"\",\nfont_size: 11\n"), None);
        assert_eq!(parse_cosmic_ron("font_size_zoom_step_mul_100: 100\n"), None);
        assert_eq!(ron_value("font_size: 12", "font_size"), Some("12"));
        assert_eq!(ron_value("font_size = 12", "font_size"), Some("12"));
        assert_eq!(ron_value("font_size_zoom: 1", "font_size"), None);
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

/// Xfce terminalrc: sectionless key=value, `FontName=<family> <size>`.
fn parse_xfce_terminalrc(data: &str) -> Option<String> {
    let value = data.lines().map(str::trim).find_map(|l| l.strip_prefix("FontName="))?.trim();
    if value.is_empty() {
        return None;
    }
    Some(family_size(value))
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
