use crate::theme;
use super::{named_version, read_trim, Row};

pub fn detect() -> Vec<Row> {
    let Some(release) = read_trim("/proc/sys/kernel/osrelease") else {
        return vec![];
    };
    vec![Row::new(
        "\u{f085}",
        theme::system(),
        "Kernel",
        named_version("Linux", Some(&release), theme::system()),
    )]
}