use crate::theme;
use super::{named_version, pkg_version, processes, Row};

/// Umbriel only: process name and package are both "umbriel".
pub fn detect() -> Vec<Row> {
    let procs = processes();
    if !procs.iter().any(|p| p == "umbriel") {
        return vec![];
    }
    let value = named_version("Umbriel", pkg_version("umbriel").as_deref(), theme::desktop());
    vec![Row::new("\u{f0e7}", theme::desktop(), "Window Manager", value)]
}