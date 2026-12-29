use std::env;

use crate::theme;
use super::{named_version, pkg_version, Row};

pub fn detect() -> Vec<Row> {
    let Ok(shell) = env::var("SHELL") else {
        return vec![];
    };
    let name = shell.rsplit('/').next().unwrap_or(&shell).to_string();
    // Version from the package db (package name == shell name).
    let value = named_version(&name, pkg_version(&name).as_deref(), theme::system());
    vec![Row::new("\u{f120}", theme::system(), "Shell", value)]
}