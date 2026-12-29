use crate::theme;
use super::{named_version, pkg_version, processes, Row};

/// greetd signals the login; the key labels the Noctalia Greeter or greetd itself.
pub fn detect() -> Vec<Row> {
    let procs = processes();
    if !procs.iter().any(|p| p == "greetd") {
        return vec![];
    }
    let greeter = pkg_version("noctalia-greeter");
    let (name, version, key) = match greeter {
        Some(v) => ("Noctalia Greeter", Some(v), "Greeter"),
        None => ("greetd", pkg_version("greetd"), "Login Manager"),
    };
    let value = named_version(name, version.as_deref(), theme::desktop());
    vec![Row::new("\u{f023}", theme::desktop(), key, value)]
}
