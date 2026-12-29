//! The pacman db (/var/lib/pacman/local), scanned once and shared.

use std::fs;
use std::sync::OnceLock;

static PACMAN: OnceLock<bool> = OnceLock::new();

/// True when the pacman local database is present on this system.
pub fn has_db() -> bool {
    *PACMAN.get_or_init(|| fs::metadata("/var/lib/pacman/local").map(|m| m.is_dir()).unwrap_or(false))
}

/// (package count, manager label); `(0, "")` when the database is absent.
pub fn packages() -> (usize, &'static str) {
    if has_db() {
        (pacman_dirs().len(), "pacman")
    } else {
        (0, "")
    }
}

/// Version of `name` from the db's on-disk records.
pub fn pkg_version(name: &str) -> Option<String> {
    if !has_db() {
        return None;
    }
    pacman_version(name)
}

static PACMAN_DIRS: OnceLock<Vec<String>> = OnceLock::new();

/// Package dir entries, scanned once; d_type avoids per-package stats.
fn pacman_dirs() -> &'static [String] {
    PACMAN_DIRS.get_or_init(|| {
        fs::read_dir("/var/lib/pacman/local")
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Version from `name-1.2.3-1`; split at first '-'+digit keeps prefix names distinct.
fn pacman_version(name: &str) -> Option<String> {
    pacman_dirs().iter().find_map(|dir| {
        let (pkg, rest) = split_name_version(dir)?;
        if pkg != name {
            return None;
        }
        // strip the trailing pkgrel: everything before the last '-' is the version
        let (version, _) = rest.rsplit_once('-')?;
        (!version.is_empty()).then(|| version.to_string())
    })
}

/// Split at the first '-' followed by a digit, so names containing '-' survive.
fn split_name_version(s: &str) -> Option<(&str, &str)> {
    let b = s.as_bytes();
    for i in 1..b.len() {
        if b[i] == b'-' && b.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
            return Some((&s[..i], &s[i + 1..]));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::split_name_version;

    #[test]
    fn splits_at_first_dash_before_a_digit() {
        assert_eq!(split_name_version("noctalia-5.8.0-1.1"), Some(("noctalia", "5.8.0-1.1")));
        assert_eq!(split_name_version("noctalia-greeter-1.7.3-1.1"), Some(("noctalia-greeter", "1.7.3-1.1")));
        assert_eq!(split_name_version("fish-4.10.0-2"), Some(("fish", "4.10.0-2")));
        assert_eq!(split_name_version("fish-pure-prompt-4.19.5-1"), Some(("fish-pure-prompt", "4.19.5-1")));
        // Names starting with a digit; version-less names.
        assert_eq!(split_name_version("7zip-24.08-1"), Some(("7zip", "24.08-1")));
        assert_eq!(split_name_version("justname"), None);
        assert_eq!(split_name_version("name-"), None);
    }
}
