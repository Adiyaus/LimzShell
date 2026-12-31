use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;

use limzshell_core::models::{sanitize_target_monitor_id, MonitorInfo, TARGET_MONITOR_PRIMARY};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use crate::dock_state::{BarPosition, BOTTOM_DOCK_CANVAS_HEIGHT};
use crate::spring::MAX_DT_SECS;

const MONITORINFOF_PRIMARY: u32 = 0x1;

#[derive(Debug, Clone)]
pub struct ResolvedMonitor {
    pub info: MonitorInfo,
    pub rect: RECT,
    #[allow(dead_code)]
    pub work_rect: RECT,
    pub scale: f32,
    #[allow(dead_code)]
    pub hmonitor_raw: isize,
}

pub fn clamp_dpi_scale(dpi_x: u32) -> f32 {
    if dpi_x == 0 {
        1.0
    } else {
        (dpi_x as f32 / 96.0).clamp(0.5, 4.0)
    }
}

pub fn format_monitor_id(device_name: &str, rect: RECT) -> String {
    let cleaned_dev: String = device_name
        .split('\0')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    let dev = if cleaned_dev.is_empty() {
        "DISPLAY"
    } else {
        cleaned_dev.as_str()
    };
    let width = (rect.right - rect.left).max(0);
    let height = (rect.bottom - rect.top).max(0);
    sanitize_target_monitor_id(&format!(
        "{dev}@{},{}:{}x{}",
        rect.left, rect.top, width, height
    ))
}

pub fn sort_resolved_monitors(monitors: &mut [ResolvedMonitor]) {
    monitors.sort_by(|a, b| {
        b.info
            .is_primary
            .cmp(&a.info.is_primary)
            .then_with(|| a.rect.left.cmp(&b.rect.left))
            .then_with(|| a.rect.top.cmp(&b.rect.top))
            .then_with(|| a.info.id.cmp(&b.info.id))
    });
    for (idx, mon) in monitors.iter_mut().enumerate() {
        mon.info.name = format!("Display {}", idx + 1);
    }
}

pub fn select_target_monitor_index(
    monitors: &[MonitorInfo],
    target_monitor_id: &str,
) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }
    let primary_idx = monitors.iter().position(|m| m.is_primary).unwrap_or(0);
    let sanitized = sanitize_target_monitor_id(target_monitor_id);
    if sanitized == TARGET_MONITOR_PRIMARY {
        return Some(primary_idx);
    }
    monitors
        .iter()
        .position(|m| m.id == sanitized)
        .or(Some(primary_idx))
}

unsafe extern "system" fn enum_display_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _clip_rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    if lparam.0 == 0 || hmon.is_invalid() {
        return BOOL(1);
    }
    let out = &mut *(lparam.0 as *mut Vec<ResolvedMonitor>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if !GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
        return BOOL(1);
    }

    let rect = info.monitorInfo.rcMonitor;
    let work_rect = info.monitorInfo.rcWork;
    let width = (rect.right - rect.left).max(0) as u32;
    let height = (rect.bottom - rect.top).max(0) as u32;
    if width == 0 || height == 0 {
        return BOOL(1);
    }

    let dev_len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    let device_name = String::from_utf16_lossy(&info.szDevice[..dev_len]);
    let id = format_monitor_id(&device_name, rect);

    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let scale = if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() {
        clamp_dpi_scale(dpi_x)
    } else {
        1.0
    };
    let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;

    out.push(ResolvedMonitor {
        info: MonitorInfo {
            id,
            name: String::new(),
            width,
            height,
            x: rect.left,
            y: rect.top,
            scale_factor: scale as f64,
            is_primary,
        },
        rect,
        work_rect,
        scale,
        hmonitor_raw: hmon.0 as isize,
    });
    BOOL(1)
}

pub fn enumerate_resolved_monitors() -> Vec<ResolvedMonitor> {
    let mut monitors: Vec<ResolvedMonitor> = Vec::new();
    let ptr = &mut monitors as *mut Vec<ResolvedMonitor> as isize;
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_display_monitors_proc),
            LPARAM(ptr),
        );
    }
    sort_resolved_monitors(&mut monitors);
    monitors
}

pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    enumerate_resolved_monitors()
        .into_iter()
        .map(|m| m.info)
        .collect()
}

pub fn resolve_target_monitor_rect_and_scale(target_monitor_id: &str) -> (RECT, f32) {
    let resolved = enumerate_resolved_monitors();
    let infos: Vec<MonitorInfo> = resolved.iter().map(|m| m.info.clone()).collect();
    if let Some(idx) = select_target_monitor_index(&infos, target_monitor_id) {
        if let Some(mon) = resolved.get(idx) {
            return (mon.rect, mon.scale);
        }
    }
    primary_monitor_rect_and_scale()
}

pub fn compute_dock_window_bounds(
    mon_rect: RECT,
    scale: f32,
    bar_position: BarPosition,
) -> (i32, i32, u32, u32, f32) {
    let safe_scale = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    let mon_w = (mon_rect.right - mon_rect.left).max(320);
    let mon_h = (mon_rect.bottom - mon_rect.top).max(240);
    let logical_w = (mon_w as f32 / safe_scale).max(320.0);
    let w_px = mon_w as u32;
    let h_px = ((BOTTOM_DOCK_CANVAS_HEIGHT * safe_scale).round() as i32)
        .min(mon_h)
        .max(1) as u32;
    let x = mon_rect.left;
    let y = match bar_position {
        BarPosition::Top => mon_rect.top,
        BarPosition::Bottom => mon_rect.bottom - h_px as i32,
    };
    (x, y, w_px, h_px, logical_w)
}

pub fn primary_monitor_rect_and_scale() -> (RECT, f32) {
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let rect = if unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
        info.rcMonitor
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    };
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let scale =
        if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_ok() {
            clamp_dpi_scale(dpi_x)
        } else {
            1.0
        };
    (rect, scale)
}

pub(crate) fn monitor_rect_for_window(hwnd: HWND) -> RECT {
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
        info.rcMonitor
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }
}

pub(crate) fn query_nominal_frame_dt_secs() -> f32 {
    let mut info = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    if unsafe { DwmGetCompositionTimingInfo(HWND(null_mut()), &mut info) }.is_ok()
        && info.rateRefresh.uiNumerator > 0
        && info.rateRefresh.uiDenominator > 0
    {
        let hz = info.rateRefresh.uiNumerator as f32 / info.rateRefresh.uiDenominator as f32;
        if hz.is_finite() && (30.0..=480.0).contains(&hz) {
            return (1.0 / hz).clamp(1.0 / 240.0, MAX_DT_SECS);
        }
    }
    1.0 / 120.0
}

pub(crate) fn query_reduced_motion() -> bool {
    let mut animations_enabled = BOOL(1);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut animations_enabled as *mut BOOL).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    ok && !animations_enabled.as_bool()
}
