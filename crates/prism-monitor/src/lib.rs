//! Display detection, stable monitor identity, topology resolution, and framing math.

use prism_core::settings::{DisplayMode, FramingMode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW, ENUM_CURRENT_SETTINGS,
    HDC, HMONITOR, MONITORINFOEXW,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub stable_id: String,
    pub device_name: String,
    pub friendly_name: String,
    pub primary: bool,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub work_left: i32,
    pub work_top: i32,
    pub work_width: u32,
    pub work_height: u32,
    pub refresh_hz: u32,
}

impl MonitorInfo {
    pub fn rect(&self) -> RECT {
        RECT {
            left: self.left,
            top: self.top,
            right: self.left + self.width as i32,
            bottom: self.top + self.height as i32,
        }
    }

    pub fn work_rect(&self) -> RECT {
        RECT {
            left: self.work_left,
            top: self.work_top,
            right: self.work_left + self.work_width as i32,
            bottom: self.work_top + self.work_height as i32,
        }
    }
}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    unsafe extern "system" fn callback(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let list = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
        let mut mi = MONITORINFOEXW {
            monitorInfo: windows::Win32::Graphics::Gdi::MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        if GetMonitorInfoW(hmonitor, &mut mi as *mut _ as *mut _).as_bool() {
            let end = mi
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(mi.szDevice.len());
            let device_name = String::from_utf16_lossy(&mi.szDevice[..end]);

            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let refresh_hz = if EnumDisplaySettingsW(
                windows::core::PCWSTR(mi.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dm,
            )
            .as_bool()
                && dm.dmDisplayFrequency > 0
            {
                dm.dmDisplayFrequency
            } else {
                60
            };

            let r = mi.monitorInfo.rcMonitor;
            let w = (r.right - r.left).max(1) as u32;
            let h = (r.bottom - r.top).max(1) as u32;
            let wr = mi.monitorInfo.rcWork;
            let ww = (wr.right - wr.left).max(1) as u32;
            let wh = (wr.bottom - wr.top).max(1) as u32;
            let primary = (mi.monitorInfo.dwFlags & 1) != 0;

            // Stable identity combines device name + dimensions so reconnects match predictably.
            let stable_id = format!("{device_name}:{w}x{h}");
            let friendly_name = format!(
                "{} ({}x{} @ {}Hz){}",
                device_name.trim_start_matches(r"\\.\"),
                w,
                h,
                refresh_hz,
                if primary { " [Primary]" } else { "" }
            );

            list.push(MonitorInfo {
                stable_id,
                device_name,
                friendly_name,
                primary,
                left: r.left,
                top: r.top,
                width: w,
                height: h,
                work_left: wr.left,
                work_top: wr.top,
                work_width: ww,
                work_height: wh,
                refresh_hz,
            });
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM(&mut monitors as *mut _ as isize),
        );
    }

    monitors.sort_by(|a, b| b.primary.cmp(&a.primary).then(a.left.cmp(&b.left)));
    monitors
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayTarget {
    pub target_id: String,
    pub rect: RECT,
    pub refresh_hz: u32,
    pub assigned_monitor_id: String,
}

/// Resolves physical monitors into render targets according to `DisplayMode`.
pub fn resolve_display_targets(monitors: &[MonitorInfo], mode: DisplayMode) -> Vec<DisplayTarget> {
    if monitors.is_empty() {
        return Vec::new();
    }
    match mode {
        DisplayMode::PerMonitor | DisplayMode::Duplicate => monitors
            .iter()
            .map(|m| DisplayTarget {
                target_id: m.stable_id.clone(),
                rect: m.rect(),
                refresh_hz: m.refresh_hz,
                assigned_monitor_id: if mode == DisplayMode::Duplicate {
                    monitors[0].stable_id.clone()
                } else {
                    m.stable_id.clone()
                },
            })
            .collect(),
        DisplayMode::Span => {
            let mut min_l = i32::MAX;
            let mut min_t = i32::MAX;
            let mut max_r = i32::MIN;
            let mut max_b = i32::MIN;
            let mut min_hz = u32::MAX;
            for m in monitors {
                let r = m.rect();
                min_l = min_l.min(r.left);
                min_t = min_t.min(r.top);
                max_r = max_r.max(r.right);
                max_b = max_b.max(r.bottom);
                min_hz = min_hz.min(m.refresh_hz);
            }
            vec![DisplayTarget {
                target_id: "span".to_string(),
                rect: RECT {
                    left: min_l,
                    top: min_t,
                    right: max_r,
                    bottom: max_b,
                },
                refresh_hz: min_hz.max(30),
                assigned_monitor_id: monitors[0].stable_id.clone(),
            }]
        }
    }
}

/// Computes normalized source crop `(sx, sy, sw, sh)` and destination rect `(dx, dy, dw, dh)` in pixels
/// for fitting a `(src_w, src_h)` texture onto `(dst_w, dst_h)` under `FramingMode`.
pub fn compute_framing(
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    mode: FramingMode,
) -> ([f32; 4], [i32; 4]) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return ([0.0, 0.0, 1.0, 1.0], [0, 0, dst_w as i32, dst_h as i32]);
    }
    let sw = src_w as f32;
    let sh = src_h as f32;
    let dw = dst_w as f32;
    let dh = dst_h as f32;
    let src_aspect = sw / sh;
    let dst_aspect = dw / dh;

    match mode {
        FramingMode::Stretch => ([0.0, 0.0, 1.0, 1.0], [0, 0, dst_w as i32, dst_h as i32]),
        FramingMode::Fill => {
            if src_aspect > dst_aspect {
                let frac = dst_aspect / src_aspect;
                let x = (1.0 - frac) * 0.5;
                ([x, 0.0, frac, 1.0], [0, 0, dst_w as i32, dst_h as i32])
            } else {
                let frac = src_aspect / dst_aspect;
                let y = (1.0 - frac) * 0.5;
                ([0.0, y, 1.0, frac], [0, 0, dst_w as i32, dst_h as i32])
            }
        }
        FramingMode::Fit => {
            if src_aspect > dst_aspect {
                let out_h = (dw / src_aspect).round() as i32;
                let y = ((dst_h as i32 - out_h) / 2).max(0);
                ([0.0, 0.0, 1.0, 1.0], [0, y, dst_w as i32, out_h])
            } else {
                let out_w = (dh * src_aspect).round() as i32;
                let x = ((dst_w as i32 - out_w) / 2).max(0);
                ([0.0, 0.0, 1.0, 1.0], [x, 0, out_w, dst_h as i32])
            }
        }
        FramingMode::Center => {
            let x = (dst_w as i32 - src_w as i32) / 2;
            let y = (dst_h as i32 - src_h as i32) / 2;
            ([0.0, 0.0, 1.0, 1.0], [x, y, src_w as i32, src_h as i32])
        }
    }
}

/// Attempts to match a disconnected/reconnected monitor ID against currently active monitors.
pub fn recover_monitor_assignment<'a, T>(
    assignments: &'a HashMap<String, T>,
    monitor: &MonitorInfo,
) -> Option<&'a T> {
    if let Some(exact) = assignments.get(&monitor.stable_id) {
        return Some(exact);
    }
    let prefix = monitor.device_name.as_str();
    assignments
        .iter()
        .find(|(k, _)| k.starts_with(prefix))
        .map(|(_, v)| v)
}
