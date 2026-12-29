use std::ffi::{c_char, CString};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::theme;
use super::Row;

/// stx_btime (i64 epoch seconds) sits at offset 80 of glibc's struct statx.
const BTIME_OFFSET: usize = 80;
const AT_SYMLINK_NOFOLLOW: i32 = 0x100;
const AT_FDCWD: i32 = -100;
const STATX_BTIME: u32 = 0x80;

extern "C" {
    fn statx(dirfd: i32, path: *const c_char, flags: i32, mask: u32, buf: *mut u8) -> i32;
}

/// Install date from `/`'s btime (root subvolume creation).
pub fn detect() -> Vec<Row> {
    let mut buf = [0u8; 256];
    let Ok(cpath) = CString::new("/") else { return vec![] };
    let rc = unsafe { statx(AT_FDCWD, cpath.as_ptr(), AT_SYMLINK_NOFOLLOW, STATX_BTIME, buf.as_mut_ptr()) };
    if rc != 0 {
        return vec![];
    }
    let secs = i64::from_le_bytes(buf[BTIME_OFFSET..BTIME_OFFSET + 8].try_into().unwrap());
    if secs <= 0 {
        return vec![];
    }

    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = (now - secs).div_euclid(86_400).max(0);
    let (y, m, d) = civil_from_days(days_since_epoch(secs));

    vec![Row::new(
        "\u{f073}",
        theme::system(),
        "Installed",
        format!("{y:04}-{m:02}-{d:02} ({})", age(days)),
    )]
}

fn days_since_epoch(secs: i64) -> i64 {
    secs.div_euclid(86_400)
}

/// Howard Hinnant's civil_from_days: days since 1970-01-01 -> (y, m, d).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn age(days: i64) -> String {
    if days < 14 {
        format!("{days} day{}", if days == 1 { "" } else { "s" })
    } else if days < 365 {
        let months = (days / 30).max(1);
        format!("{months} month{}", if months == 1 { "" } else { "s" })
    } else {
        let years = days / 365;
        let months = (days % 365) / 30;
        if months == 0 {
            format!("{years} year{}", if years == 1 { "" } else { "s" })
        } else {
            format!("{years} yr, {months} mo")
        }
    }
}