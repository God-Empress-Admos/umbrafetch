use std::fs;

use crate::color;
use crate::theme;
use super::Row;

/// AMD APU iGPU IDs (Raven+); distinct from the discrete AMD IDs.
const AMD_APU_IDS: &[u32] = &[
    0x9874, // Carrizo (Wani)
    0x98e4, // Stoney Ridge
    0x15d8, // Picasso / Raven 2
    0x15dd, // Raven Ridge
    0x1636, // Renoir
    0x164c, // Lucienne
    0x15e7, // Barcelo
    0x1638, // Cezanne
    0x163f, // Van Gogh (Steam Deck)
    0x1435, // Sephiroth (Steam Deck OLED)
    0x1681, // Rembrandt
    0x1506, // Mendocino
    0x164e, // Raphael (Ryzen 7000 desktop iGPU)
    0x13c0, // Granite Ridge (Ryzen 9000 desktop iGPU)
    0x15bf, // Phoenix1
    0x15c8, // Phoenix2
    0x150e, // Strix Point
];

pub fn detect() -> Vec<Row> {
    let Ok(rd) = fs::read_dir("/sys/class/drm") else {
        return vec![];
    };
    let mut rows = Vec::new();
    let mut seen: Vec<(u32, u32)> = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        // GPU card nodes only: the "card0" pattern (connectors carry dashes).
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let device = entry.path().join("device");
        let (Ok(vendor), Ok(device_id)) = (
            fs::read_to_string(device.join("vendor")),
            fs::read_to_string(device.join("device")),
        ) else {
            continue;
        };
        let vendor = u32::from_str_radix(vendor.trim().trim_start_matches("0x"), 16).unwrap_or(0);
        let device_id = u32::from_str_radix(device_id.trim().trim_start_matches("0x"), 16).unwrap_or(0);
        if vendor == 0 || seen.contains(&(vendor, device_id)) {
            continue;
        }
        seen.push((vendor, device_id));
        // Intel GPUs are all integrated; AMD marks integrated cards via the APU ID list.
        let kind = if vendor == 0x8086 || (vendor == 0x1002 && AMD_APU_IDS.contains(&device_id)) {
            "Integrated"
        } else {
            "Discrete"
        };
        let mut value = format!("{} [{kind}]", pci_name(vendor, device_id));
        // GPU temperature from the card's own hwmon (amdgpu temp1 = edge).
        if let Some(temp) = card_temp(&device) {
            let colored = color::value(&format!("{temp:.1}\u{b0}C"), Some(color::temp_color(temp)));
            value.push_str(&format!(" \u{2013} {colored}"));
        }
        let gpu = Row::new("\u{f11b}", theme::hardware(), "GPU", value);
        rows.push(gpu);
        // VRAM follows the GPU row (amdgpu: mem_info_*).
        if let Some((vram, pct)) = vram_usage(&device) {
            rows.push(
                Row::new("\u{f11b}", theme::hardware(), "VRAM", vram).accented(color::pct_color(pct)),
            );
        }
    }
    rows
}

/// amdgpu VRAM as "22.60/23.98 GiB (94%)" plus the percent, if exposed.
fn vram_usage(device: &std::path::Path) -> Option<(String, f64)> {
    let used = fs::read_to_string(device.join("mem_info_vram_used")).ok()?.trim().parse::<u64>().ok()?;
    let total = fs::read_to_string(device.join("mem_info_vram_total")).ok()?.trim().parse::<u64>().ok()?;
    if total == 0 {
        return None;
    }
    let gib = 1_073_741_824.0;
    let pct = used as f64 * 100.0 / total as f64;
    Some((format!("{:.2}/{:.2} GiB ({pct:.0}%)", used as f64 / gib, total as f64 / gib), pct))
}

/// First temperature sensor of a DRM card's device hwmon, in degrees C.
fn card_temp(device: &std::path::Path) -> Option<f64> {
    let hwmons = fs::read_dir(device.join("hwmon")).ok()?;
    for hw in hwmons.flatten() {
        if let Ok(t) = fs::read_to_string(hw.path().join("temp1_input")) {
            if let Ok(milli) = t.trim().parse::<i64>() {
                return Some(milli as f64 / 1000.0);
            }
        }
    }
    None
}

/// pci.ids candidates, streamed in 64 KiB chunks (see lookup_stream).
const PCI_IDS_PATHS: [&str; 2] = ["/usr/share/pci.ids", "/usr/share/hwdata/pci.ids"];

/// Looks the name up in the system pci.ids database.
fn pci_name(vendor: u32, device: u32) -> String {
    let vhex = format!("{vendor:04x}");
    let dhex = format!("{device:04x}");
    for path in PCI_IDS_PATHS {
        if let Some(name) = lookup_stream(path, vhex.as_bytes(), dhex.as_bytes()) {
            return name;
        }
    }
    format!("{vhex}:{dhex}")
}

/// Streamed pci.ids lookup: ids sit at a line start + separator, so "10020" ≠ "1002".
fn lookup_stream(path: &str, vhex: &[u8], dhex: &[u8]) -> Option<String> {
    use std::io::Read;
    let mut file = fs::File::open(path).ok()?;
    const CHUNK: usize = 1 << 16;
    let mut buf = [0u8; CHUNK];
    let mut fill = 0usize; // valid bytes in buf
    let mut pos = 0usize; // scan position within the valid region
    // True until the vendor line is seen; then device lines are scanned.
    let mut in_vendor = true;

    loop {
        while pos < fill {
            let nl = match buf[pos..fill].iter().position(|&b| b == b'\n') {
                Some(k) => pos + k,
                None => break, // partial line — wait for more bytes
            };
            let line = &buf[pos..nl];
            pos = nl + 1;
            if line.starts_with(b"#") {
                continue; // comment lines sit inside vendor sections too
            }
            if in_vendor {
                if line.len() >= vhex.len() + 1
                    && line[..vhex.len()] == *vhex
                    && (line[vhex.len()] == b' ' || line[vhex.len()] == b'\t')
                {
                    in_vendor = false; // vendor found; next lines are devices
                }
                continue;
            }
            if !line.starts_with(b"\t") {
                return None; // unindented line ends the vendor section
            }
            let rest = &line[1..]; // strip the leading tab
            if rest.starts_with(b"\t") {
                continue; // subdevice lines
            }
            if rest.starts_with(dhex) && rest.get(dhex.len()) == Some(&b' ') {
                return Some(String::from_utf8_lossy(&rest[dhex.len() + 1..]).trim().to_string());
            }
        }
        // Slide any partial line to the front, then refill.
        if pos > 0 {
            buf.copy_within(pos..fill, 0);
            fill -= pos;
            pos = 0;
        }
        if fill == CHUNK {
            fill = 0; // a "line" longer than the chunk: drop it, keep going
        }
        let n = match file.read(&mut buf[fill..]) {
            Ok(0) => break, // EOF
            Ok(n) => n,
            Err(_) => return None,
        };
        fill += n;
    }
    // Flush the final line at EOF.
    if pos < fill && !in_vendor {
        let line = &buf[pos..fill];
        if !line.starts_with(b"#") && line.starts_with(b"\t") {
            let rest = &line[1..];
            if !rest.starts_with(b"\t")
                && rest.starts_with(dhex)
                && rest.get(dhex.len()) == Some(&b' ')
            {
                return Some(String::from_utf8_lossy(&rest[dhex.len() + 1..]).trim().to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::lookup_stream;
    use std::fs;

    fn write_tmp(name: &str, content: &str) -> String {
        let path = std::env::temp_dir().join(format!("umbra_test_{name}.ids"));
        fs::write(&path, content).unwrap();
        path.to_str().unwrap().to_string()
    }

    #[test]
    fn finds_vendor_and_device() {
        let p = write_tmp("basic", "# comment\n1002  Advanced Micro Devices [AMD]\n\t744c  Navi 31\n\t744d  Other\n10de  NVIDIA\n");
        assert_eq!(lookup_stream(&p, b"1002", b"744c").as_deref(), Some("Navi 31"));
    }

    #[test]
    fn vendor_prefix_does_not_collide() {
        // Full-id matching keeps "10020" out of a "1002" search.
        let p = write_tmp("vcollide", "10020  Fake Vendor\n\t744c  Wrong\n1002  Real\n\t744c  Right\n");
        assert_eq!(lookup_stream(&p, b"1002", b"744c").as_deref(), Some("Right"));
    }

    #[test]
    fn device_must_match_exactly_four_hex() {
        let p = write_tmp("dcollide", "1002  AMD\n\t744c0  Longer id\n\t744c  Navi 31\n");
        assert_eq!(lookup_stream(&p, b"1002", b"744c").as_deref(), Some("Navi 31"));
    }

    #[test]
    fn subdevices_and_comments_skipped() {
        let p = write_tmp("subs", "1002  AMD\n\t744c  Navi 31\n\t\t744c  Subdevice\n# stray comment\n\t744d  Navi 32\n");
        assert_eq!(lookup_stream(&p, b"1002", b"744d").as_deref(), Some("Navi 32"));
    }

    #[test]
    fn missing_vendor_or_device_is_none() {
        let p = write_tmp("missing", "1002  AMD\n\t744c  Navi 31\n");
        assert!(lookup_stream(&p, b"10de", b"744c").is_none());
        assert!(lookup_stream(&p, b"1002", b"9999").is_none());
    }

    #[test]
    fn long_lines_and_chunk_overflow() {
        // A comment longer than a chunk exercises the partial-line/overflow paths.
        let mut s = String::from("1002  AMD\n");
        s.push_str(&"#".repeat(70_000));
        s.push('\n');
        s.push_str("\t744c  Navi 31\n");
        let p = write_tmp("longline", &s);
        assert_eq!(lookup_stream(&p, b"1002", b"744c").as_deref(), Some("Navi 31"));
    }

    #[test]
    fn final_line_without_newline() {
        let p = write_tmp("nonl", "1002  AMD\n\t744c  Navi 31");
        assert_eq!(lookup_stream(&p, b"1002", b"744c").as_deref(), Some("Navi 31"));
    }
}
