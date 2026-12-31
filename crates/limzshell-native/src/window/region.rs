use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint,
    MonitorFromWindow, SetWindowRgn, HRGN, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, RGN_OR,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use crate::dock_state::BarPosition;
use crate::layout::RectF;
use crate::spring::MAX_DT_SECS;
use crate::state_machine::{TOP_PILL_CANVAS_HEIGHT, TOP_PILL_CANVAS_WIDTH};

use super::GPU_TRIM_COOLDOWN_MS;

pub const WINDOW_REGION_MARGIN_PX: i32 = 2;

/// Physical-pixel region primitive relative to window origin for `SetWindowRgn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub corner_diameter: i32,
}

impl RegionRect {
    pub fn from_logical(
        rect: RectF,
        margin_px: i32,
        corner_radius_dip: f32,
        scale: f32,
    ) -> Option<Self> {
        if rect.width <= 0.5 || rect.height <= 0.5 {
            return None;
        }
        let s = if scale.is_finite() && scale > 0.25 {
            scale
        } else {
            1.0
        };
        let left = ((rect.x * s).floor() as i32 - margin_px).max(0);
        let top = ((rect.y * s).floor() as i32 - margin_px).max(0);
        let right = (rect.right() * s).ceil() as i32 + margin_px;
        let bottom = (rect.bottom() * s).ceil() as i32 + margin_px;
        if right <= left || bottom <= top {
            return None;
        }
        let max_diam = (right - left).min(bottom - top);
        let corner_diameter =
            ((corner_radius_dip.max(0.0) * 2.0 * s).round() as i32).clamp(0, max_diam);
        Some(Self {
            left,
            top,
            right,
            bottom,
            corner_diameter,
        })
    }

    #[cfg(test)]
    pub fn contains_px(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// Applies a cached multi-rect HRGN via `SetWindowRgn` for true cross-process click-through.
/// OS owns `combined` on success; intermediate and failed HRGNs are freed immediately.
pub fn apply_window_region(hwnd: HWND, rects: &[RegionRect], last_sig: &mut Vec<RegionRect>) {
    if last_sig.as_slice() == rects {
        return;
    }
    unsafe {
        let combined: HRGN = if rects.is_empty() {
            CreateRectRgn(0, 0, 0, 0)
        } else {
            let mut acc = HRGN::default();
            for r in rects {
                let part = if r.corner_diameter > 2 {
                    CreateRoundRectRgn(
                        r.left,
                        r.top,
                        r.right + 1,
                        r.bottom + 1,
                        r.corner_diameter,
                        r.corner_diameter,
                    )
                } else {
                    CreateRectRgn(r.left, r.top, r.right, r.bottom)
                };
                if part.is_invalid() {
                    continue;
                }
                if acc.is_invalid() {
                    acc = part;
                } else {
                    let _ = CombineRgn(acc, acc, part, RGN_OR);
                    let _ = DeleteObject(part);
                }
            }
            if acc.is_invalid() {
                CreateRectRgn(0, 0, 0, 0)
            } else {
                acc
            }
        };

        if combined.is_invalid() {
            return;
        }
        if SetWindowRgn(hwnd, combined, false) == 0 {
            let _ = DeleteObject(combined);
        } else {
            last_sig.clear();
            last_sig.extend_from_slice(rects);
        }
    }
}

pub fn compute_top_pill_region_rects(
    pill_rect: RectF,
    bottom_radius_dip: f32,
    scale: f32,
) -> Vec<RegionRect> {
    let mut out = Vec::with_capacity(1);
    if let Some(main) =
        RegionRect::from_logical(pill_rect, WINDOW_REGION_MARGIN_PX, bottom_radius_dip, scale)
    {
        out.push(main);
    }
    out
}

pub fn compute_dock_overlay_region_rects(
    capsule: RectF,
    radius_dip: f32,
    scale: f32,
) -> Vec<RegionRect> {
    let mut out = Vec::with_capacity(1);
    if let Some(main) =
        RegionRect::from_logical(capsule, WINDOW_REGION_MARGIN_PX, radius_dip, scale)
    {
        out.push(main);
    }
    out
}

pub fn compute_pill_window_bounds(
    mon_rect: RECT,
    center_x_dip: Option<f32>,
    scale: f32,
    bar_position: BarPosition,
) -> (i32, i32, u32, u32) {
    let s = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    let width = (TOP_PILL_CANVAS_WIDTH * s).round().max(1.0) as u32;
    let height = (TOP_PILL_CANVAS_HEIGHT * s).round().max(1.0) as u32;
    let x = match center_x_dip {
        Some(cx) => mon_rect.left + ((cx - TOP_PILL_CANVAS_WIDTH * 0.5) * s).round() as i32,
        None => mon_rect.left + ((mon_rect.right - mon_rect.left) - width as i32) / 2,
    };
    let y = match bar_position {
        BarPosition::Top => mon_rect.top,
        BarPosition::Bottom => mon_rect.bottom - height as i32,
    };
    (x, y, width, height)
}

pub fn decode_lparam_coords(lparam: LPARAM) -> (i32, i32) {
    let raw = lparam.0 as usize;
    let x = (raw & 0xFFFF) as u16 as i16 as i32;
    let y = ((raw >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GpuTrimCommand {
    None,
    ArmTimer(u32),
    CancelTimer,
    ExecuteTrim,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct GpuTrimScheduler {
    rendered_since_trim: bool,
    timer_armed: bool,
}

impl GpuTrimScheduler {
    pub(super) fn on_frame_rendered(&mut self) -> GpuTrimCommand {
        self.rendered_since_trim = true;
        if self.timer_armed {
            self.timer_armed = false;
            GpuTrimCommand::CancelTimer
        } else {
            GpuTrimCommand::None
        }
    }

    pub(super) fn on_interaction(&mut self) -> GpuTrimCommand {
        if self.timer_armed {
            self.timer_armed = false;
            GpuTrimCommand::CancelTimer
        } else {
            GpuTrimCommand::None
        }
    }

    pub(super) fn on_settled_idle(&mut self) -> GpuTrimCommand {
        if self.rendered_since_trim && !self.timer_armed {
            self.timer_armed = true;
            GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
        } else {
            GpuTrimCommand::None
        }
    }

    pub(super) fn on_timer_fired(&mut self, is_animating: bool) -> GpuTrimCommand {
        self.timer_armed = false;
        if is_animating || !self.rendered_since_trim {
            return GpuTrimCommand::None;
        }
        self.rendered_since_trim = false;
        GpuTrimCommand::ExecuteTrim
    }
}

pub(super) fn primary_monitor_rect_and_scale() -> (RECT, f32) {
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
    let scale = if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
        .is_ok()
        && dpi_x > 0
    {
        dpi_x as f32 / 96.0
    } else {
        1.0
    };
    (rect, scale)
}

pub(super) fn monitor_rect_for_window(hwnd: HWND) -> RECT {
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

pub(super) fn query_nominal_frame_dt_secs() -> f32 {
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

pub(super) fn query_reduced_motion() -> bool {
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
