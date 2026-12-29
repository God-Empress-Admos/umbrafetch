use std::env;
use std::sync::OnceLock;

use crate::theme;
use super::{named_version, pkg_version, processes, Row};

static SESSION: OnceLock<bool> = OnceLock::new();

/// True for the running Noctalia-stack session (env first, cached /proc fallback).
fn session() -> bool {
    *SESSION.get_or_init(|| {
        if let Ok(desktop) = env::var("XDG_CURRENT_DESKTOP") {
            if desktop.eq_ignore_ascii_case("noctalia") || desktop.eq_ignore_ascii_case("umbriel") {
                return true;
            }
        }
        processes().iter().any(|p| p == "noctalia")
    })
}

/// DE row for the running session; empty outside a Noctalia session.
pub fn detect() -> Vec<Row> {
    if !session() {
        return vec![];
    }
    let version = pkg_version("noctalia");
    let value = named_version("Noctalia", version.as_deref(), theme::desktop());
    vec![Row::new("\u{f108}", theme::desktop(), "DE", value)]
}