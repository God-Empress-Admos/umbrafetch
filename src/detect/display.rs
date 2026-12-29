use std::fs;
use std::os::unix::io::AsRawFd;

use crate::theme;
use super::Row;

// DRM ioctls: resources -> connector -> CRTC for the live mode.

#[repr(C)]
#[derive(Clone, Default)]
struct ModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    type_: u32,
    name: [u8; 32],
}

#[repr(C)]
#[derive(Clone, Default)]
struct CardRes {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Clone, Default)]
struct GetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Default)]
struct GetCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: ModeInfo,
}

extern "C" {
    fn ioctl(fd: i32, request: u64, ...) -> i32;
}

/// _IOWR('d', nr, size) with _IOC_READ|_IOC_WRITE = 3.
const fn iowr(nr: u32, size: u64) -> u64 {
    (3u64 << 30) | ((b'd' as u64) << 8) | (size << 16) | nr as u64
}

const GETRESOURCES: u64 = iowr(0xa0, std::mem::size_of::<CardRes>() as u64);
const GETCONNECTOR: u64 = iowr(0xa7, std::mem::size_of::<GetConnector>() as u64);
const GETCRTC: u64 = iowr(0xa1, std::mem::size_of::<GetCrtc>() as u64);

const TYPE_PREFERRED: u32 = 1 << 3;
const STATUS_CONNECTED: u32 = 1;
// LVDS, eDP, VIRTUAL, WRITEBACK: internal/headless; everything else is external.
const INTERNAL_TYPES: [u32; 4] = [7, 14, 15, 16];

pub fn detect() -> Vec<Row> {
    let rows = drm_detect();
    if rows.is_empty() {
        sysfs_detect()
    } else {
        rows
    }
}

fn drm_detect() -> Vec<Row> {
    let Ok(rd) = fs::read_dir("/dev/dri") else {
        return vec![];
    };
    let mut cards: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().starts_with("card"))
                .unwrap_or(false)
        })
        .collect();
    cards.sort();

    let mut rows = Vec::new();
    let mut star = false;
    for card in cards {
        // Card nodes carry the connector/CRTC data the DRM ioctls read.
        let Ok(file) = fs::OpenOptions::new().read(true).write(true).open(&card) else {
            continue;
        };
        let fd = file.as_raw_fd();

        let mut res = CardRes::default();
        if unsafe { ioctl(fd, GETRESOURCES, &mut res) } != 0 || res.count_connectors == 0 {
            continue;
        }
        let mut connectors = vec![0u32; res.count_connectors as usize];
        let mut crtcs = vec![0u32; res.count_crtcs as usize];
        res.connector_id_ptr = connectors.as_mut_ptr() as u64;
        res.crtc_id_ptr = crtcs.as_mut_ptr() as u64;
        // The fb/encoder counts are zeroed; only the connector/CRTC arrays are passed.
        res.count_fbs = 0;
        res.count_encoders = 0;
        if unsafe { ioctl(fd, GETRESOURCES, &mut res) } != 0 {
            continue;
        }

        // Atomic drivers leave encoder.crtc_id unset: CRTCs are walked for the scanning-out ones.
        struct ActiveCrtc {
            x: u32,
            y: u32,
            w: u32,
            h: u32,
            hz: u32,
            used: bool,
        }
        let mut active: Vec<ActiveCrtc> = Vec::new();
        for &crtc_id in &crtcs {
            let mut crtc = GetCrtc {
                crtc_id,
                ..Default::default()
            };
            if unsafe { ioctl(fd, GETCRTC, &mut crtc) } != 0 {
                continue;
            }
            let (w, h) = (u32::from(crtc.mode.hdisplay), u32::from(crtc.mode.vdisplay));
            if w != 0 && h != 0 {
                active.push(ActiveCrtc {
                    x: crtc.x,
                    y: crtc.y,
                    w,
                    h,
                    hz: crtc.mode.vrefresh,
                    used: false,
                });
            }
        }
        active.sort_by_key(|c| (c.y, c.x));

        for cid in connectors {
            let mut conn = GetConnector {
                connector_id: cid,
                ..Default::default()
            };
            let rc = unsafe { ioctl(fd, GETCONNECTOR, &mut conn) };
            if rc != 0 || conn.connection != STATUS_CONNECTED {
                continue;
            }

            // Connector modes: match the live CRTC below, else preferred mode.
            let mut modes: Vec<ModeInfo> = Vec::new();
            if conn.count_modes > 0 {
                modes = vec![ModeInfo::default(); conn.count_modes as usize];
                let mut q = GetConnector {
                    connector_id: cid,
                    modes_ptr: modes.as_mut_ptr() as u64,
                    count_modes: conn.count_modes,
                    ..Default::default()
                };
                if unsafe { ioctl(fd, GETCONNECTOR, &mut q) } != 0 {
                    modes.clear();
                }
            }

            // Live mode: the unused CRTC scanning out one of the connector's modes.
            let (mut w, mut h, mut hz, mut primary) = (0u32, 0u32, 0u32, false);
            if let Some(c) = active.iter_mut().find(|c| {
                !c.used
                    && modes
                        .iter()
                        .any(|m| u32::from(m.hdisplay) == c.w && u32::from(m.vdisplay) == c.h)
            }) {
                c.used = true;
                w = c.w;
                h = c.h;
                hz = c.hz;
                // The CRTC at the origin (0,0) is the primary display.
                primary = c.x == 0 && c.y == 0;
            }

            // Fallback: the connector's preferred mode.
            if w == 0 {
                let m = modes
                    .iter()
                    .find(|m| m.type_ & TYPE_PREFERRED != 0)
                    .or(modes.first());
                if let Some(m) = m {
                    w = u32::from(m.hdisplay);
                    h = u32::from(m.vdisplay);
                    hz = m.vrefresh;
                }
            }
            if w == 0 || h == 0 {
                continue;
            }

            let kind = if INTERNAL_TYPES.contains(&conn.connector_type) {
                "Internal"
            } else {
                "External"
            };
            let mut value = format!("{w}x{h} @ {hz} Hz");
            if conn.mm_width > 0 && conn.mm_height > 0 {
                let inches =
                    ((conn.mm_width as f64).powi(2) + (conn.mm_height as f64).powi(2)).sqrt() / 25.4;
                value.push_str(&format!(" in {inches:.0}\""));
            }
            value.push_str(&format!(" [{kind}]"));
            if primary && !star {
                value.push_str(" *");
                star = true;
            }
            rows.push(Row::new("\u{f108}", theme::hardware(), "Display(s)", value));
        }
    }
    rows
}

// Fallback path: sysfs state, raw EDID for mode/size.

fn sysfs_detect() -> Vec<Row> {
    let Ok(rd) = fs::read_dir("/sys/class/drm") else {
        return vec![];
    };
    let mut rows = Vec::new();
    let mut star = false;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        // Connected display nodes only: the "card0-DP-1" pattern.
        if !name.starts_with("card") || !name.contains('-') {
            continue;
        }
        let path = entry.path();
        if fs::read_to_string(path.join("status")).map(|s| s.trim() != "connected").unwrap_or(true) {
            continue;
        }
        if fs::read_to_string(path.join("enabled")).map(|s| s.trim() != "enabled").unwrap_or(true) {
            continue;
        }
        let Ok(edid) = fs::read(path.join("edid")) else {
            continue;
        };
        let Some((mode, refresh, inches)) = describe_edid(&edid) else {
            continue;
        };
        let connector = name.split('-').nth(1).unwrap_or("");
        let kind = if connector.starts_with("eDP") || connector.starts_with("DSI") {
            "Internal"
        } else {
            "External"
        };
        let mut value = format!("{mode} @ {refresh} Hz in {inches:.0}\" [{kind}]");
        // Primary detection lives in the DRM path; the first row gets the star here.
        if !star {
            value.push_str(" *");
            star = true;
        }
        rows.push(Row::new("\u{f108}", theme::hardware(), "Display(s)", value));
    }
    // Deterministic order regardless of readdir order.
    rows.sort_by(|a, b| a.value.cmp(&b.value));
    rows
}

/// Base detailed timing (0x36) + image size (0x15/0x16); high bits in byte+4/+7.
fn describe_edid(edid: &[u8]) -> Option<(String, u32, f64)> {
    if edid.len() < 128 {
        return None;
    }
    let dt = &edid[54..72];
    let pixel_clock = u16::from_le_bytes([dt[0], dt[1]]) as f64 * 10_000.0;
    let h_active = u32::from(dt[2]) | ((u32::from(dt[4]) & 0xf0) << 4);
    let h_blanking = u32::from(dt[3]) | ((u32::from(dt[4]) & 0x0f) << 8);
    let v_active = u32::from(dt[5]) | ((u32::from(dt[7]) & 0xf0) << 4);
    let v_blanking = u32::from(dt[6]) | ((u32::from(dt[7]) & 0x0f) << 8);
    if pixel_clock == 0.0 || h_active == 0 || v_active == 0 {
        return None;
    }
    let refresh = (pixel_clock / (f64::from(h_active + h_blanking) * f64::from(v_active + v_blanking))).round() as u32;
    let h_cm = edid[21] as f64;
    let v_cm = edid[22] as f64;
    if h_cm == 0.0 || v_cm == 0.0 {
        return None;
    }
    let inches = (h_cm * h_cm + v_cm * v_cm).sqrt() / 2.54;
    Some((format!("{h_active}x{v_active}"), refresh, inches))
}