use crate::theme;
use super::{named_version, pkg_version, processes, Row};

/// Noctalia Greeter: greetd is the living signal; the package names the greeter.
pub fn detect() -> Vec<Row> {
    let procs = processes();
    if !procs.iter().any(|p| p == "greetd") {
        return vec![];
    }
    let greeter = pkg_version("noctalia-greeter");
    let (name, version) = match greeter {
        Some(_) => ("Noctalia Greeter", greeter),
        None => ("greetd", pkg_version("greetd")),
    };
    let value = named_version(name, version.as_deref(), theme::desktop());
    vec![Row::new("\u{f023}", theme::desktop(), "Login Manager", value)]
}