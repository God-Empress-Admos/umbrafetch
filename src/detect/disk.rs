use std::collections::HashMap;
use std::ffi::c_char;
use std::fs;

use crate::color;
use crate::theme;
use super::{human_bytes, Row};

/// Skipped: pseudo/non-disk filesystems and vfat (ESP).
const SKIP_FS: [&str; 22] = [
    "tmpfs", "devtmpfs", "devpts", "proc", "sysfs", "cgroup", "cgroup2", "pstore", "efivarfs",
    "securityfs", "debugfs", "tracefs", "fusectl", "configfs", "hugetlbfs", "mqueue",
    "binfmt_misc", "ramfs", "squashfs", "overlay", "autofs", "vfat",
];

/// glibc's `struct statfs` on x86_64 (all fields 8 bytes, 120 total).
#[repr(C)]
#[derive(Default)]
struct StatFs {
    f_type: u64,
    f_bsize: u64,
    f_blocks: u64,
    f_bfree: u64,
    f_bavail: u64,
    f_files: u64,
    f_ffree: u64,
    f_fsid: [i32; 2],
    f_namelen: u64,
    f_frsize: u64,
    f_flags: u64,
    f_spare: [u64; 4],
}

extern "C" {
    fn statfs(path: *const c_char, buf: *mut StatFs) -> i32;
}

pub fn detect() -> Vec<Row> {
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return vec![];
    };

    // Deduped by source device (btrfs subvolumes share one; shortest mountpoint wins).
    let mut by_source: HashMap<&str, String> = HashMap::new();
    let mut types: HashMap<&str, String> = HashMap::new();
    for line in mounts.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 3 {
            continue;
        }
        let (source, target, fstype) = (f[0], f[1], f[2]);
        if SKIP_FS.contains(&fstype) {
            continue;
        }
        let real_device = source.starts_with("/dev/") || source.starts_with("UUID=") || source.starts_with("PARTUUID=");
        if !real_device {
            continue;
        }
        match by_source.get(source) {
            Some(existing) if existing.len() <= target.len() => {}
            _ => {
                by_source.insert(source, target.to_string());
                types.insert(source, fstype.to_string());
            }
        }
    }
    if by_source.is_empty() {
        return vec![];
    }

    let mut targets: Vec<(&str, String)> = by_source.into_iter().collect();
    targets.sort_by(|a, b| a.1.cmp(&b.1));

    let mut rows = Vec::new();
    for (source, target) in targets {
        // /proc/mounts escapes spaces and friends as octal (\040 ...).
        let path = unescape_mount(&target);
        let mut buf = StatFs::default();
        let cpath = std::ffi::CString::new(path.as_bytes()).ok();
        let Some(cpath) = cpath else { continue };
        if unsafe { statfs(cpath.as_ptr(), &mut buf) } != 0 || buf.f_blocks == 0 {
            continue;
        }
        let unit = if buf.f_frsize > 0 { buf.f_frsize } else { buf.f_bsize };
        let total = buf.f_blocks.saturating_mul(unit);
        let used = buf.f_blocks.saturating_sub(buf.f_bfree).saturating_mul(unit);
        if total == 0 {
            continue;
        }
        let pct = used as f64 * 100.0 / total as f64;
        let fstype = types.get(source).map(String::as_str).unwrap_or("?");
        rows.push(
            Row::new(
                "\u{f0a0}",
                theme::hardware(),
                "Disk",
                format!("{} / {} ({pct:.0}%) - {fstype}", human_bytes(used), human_bytes(total)),
            )
            .accented(color::pct_color(pct)),
        );
    }
    rows
}

/// Undo the mount(8) octal escaping of mountpoints ("\\040" -> ' ', ...).
fn unescape_mount(m: &str) -> String {
    if !m.contains('\\') {
        return m.to_string();
    }
    let bytes = m.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            let esc = &m[i + 1..i + 4];
            if let Ok(b) = u8::from_str_radix(esc, 8) {
                out.push(b);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}