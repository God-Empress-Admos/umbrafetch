use crate::theme;
use super::{read_trim, Row};

pub fn detect() -> Vec<Row> {
    // board_name is the model; the vendor string is boilerplate, fallback only.
    let name = read_trim("/sys/class/dmi/id/board_name");
    let Some(value) = name.or_else(|| read_trim("/sys/class/dmi/id/board_vendor")) else {
        return vec![];
    };
    vec![Row::new("\u{f0c8}", theme::hardware(), "Board", value)]
}