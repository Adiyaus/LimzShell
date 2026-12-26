use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use limzshell_core::events::WeatherSnapshot;
use limzshell_core::models::{
    BatteryDevice, BatterySourceKind, BottomDockLayoutMode, CaffeineStatus, PrivacyIndicatorState,
    RunningApp, ShellCustomizationConfig, SurfaceThemePreset, SystemStats, WindowsPinnedApp,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ScreenToClient,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, KillTimer,
    LoadCursorW, PostMessageW, RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW,
    SetWindowPos, SetWindowsHookExW, ShowWindow, SystemParametersInfoW, UnhookWindowsHookEx,
    GWLP_USERDATA, HHOOK, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    MA_NOACTIVATE, MSLLHOOKSTRUCT, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WH_MOUSE_LL, WM_APP, WM_CAPTURECHANGED, WM_DESTROY,
    WM_DPICHANGED, WM_ENDSESSION, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_QUERYENDSESSION,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_BATTERY, CORE_EVENT_CAFFEINE, CORE_EVENT_DOCK_APPS,
    CORE_EVENT_FULLSCREEN, CORE_EVENT_HARDWARE_HUD, CORE_EVENT_PREVIEW_READY, CORE_EVENT_PRIVACY,
    CORE_EVENT_STATS, CORE_EVENT_WEATHER, WM_APP_CORE_EVENT,
};
use crate::dock_graphics::{DockGraphicsEngine, DockRenderState};
use crate::dock_layout::{
    compute_dock_layout, compute_dock_region_rects, hit_test_dock_point, slider_ratio_from_x,
    DockHitTarget, DockLayout,
};
use crate::dock_state::{
    build_dock_slots, cycle_dock_layout_mode, dock_resting_height, DockAnimator, DockAppSlot,
    DockFlyoutMode, DockHoverPreviewState, PreviewTimerAction, BOTTOM_DOCK_CANVAS_HEIGHT,
    BOTTOM_DOCK_FLOATING_CANVAS_WIDTH, BOTTOM_DOCK_FLOATING_MARGIN_Y,
};
use crate::gpu::SharedGraphicsDevice;
use crate::layout::RectF;
use crate::spring::MAX_DT_SECS;
use crate::theme::ThemePalette;
use crate::window::{apply_window_region, decode_lparam_coords, RegionRect};

const DOCK_CLASS_NAME: PCWSTR = w!("LimzShellNativeBottomDock");
const DOCK_WINDOW_TITLE: PCWSTR = w!("LimzShell Native Bottom Dock");

const TIMER_DOCK_CLOCK_ID: usize = 101;
const TIMER_PREVIEW_OPEN_ID: usize = 102;
const TIMER_PREVIEW_CLOSE_ID: usize = 103;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DISPLAYCHANGE: u32 = 0x007E;
const WM_APP_DOCK_CLICK_OUTSIDE: u32 = WM_APP + 3;

const SLIDER_DISPATCH_MIN_INTERVAL: Duration = Duration::from_millis(24);

// Lock-free atomics for the on-demand click-outside WH_MOUSE_LL hook (active ONLY while a flyout is open).
static DOCK_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
static DOCK_FLY_L: AtomicI32 = AtomicI32::new(0);
static DOCK_FLY_T: AtomicI32 = AtomicI32::new(0);
static DOCK_FLY_R: AtomicI32 = AtomicI32::new(0);
static DOCK_FLY_B: AtomicI32 = AtomicI32::new(0);
static DOCK_TRIG_L: AtomicI32 = AtomicI32::new(0);
static DOCK_TRIG_T: AtomicI32 = AtomicI32::new(0);
static DOCK_TRIG_R: AtomicI32 = AtomicI32::new(0);
static DOCK_TRIG_B: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn dock_click_outside_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
            let raw_hwnd = DOCK_HOOK_HWND.load(Ordering::Acquire);
            if raw_hwnd != 0 && lparam.0 != 0 {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let in_fly = info.pt.x >= DOCK_FLY_L.load(Ordering::Relaxed)
                    && info.pt.x <= DOCK_FLY_R.load(Ordering::Relaxed)
                    && info.pt.y >= DOCK_FLY_T.load(Ordering::Relaxed)
                    && info.pt.y <= DOCK_FLY_B.load(Ordering::Relaxed);
                let in_trig = info.pt.x >= DOCK_TRIG_L.load(Ordering::Relaxed)
                    && info.pt.x <= DOCK_TRIG_R.load(Ordering::Relaxed)
                    && info.pt.y >= DOCK_TRIG_T.load(Ordering::Relaxed)
                    && info.pt.y <= DOCK_TRIG_B.load(Ordering::Relaxed);
                if !in_fly && !in_trig {
                    let hwnd = HWND(raw_hwnd as *mut c_void);
                    let _ = PostMessageW(hwnd, WM_APP_DOCK_CLICK_OUTSIDE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveSliderDrag {
    None,
    Volume,
    Brightness,
}

pub fn compute_dock_window_bounds(
    mon_rect: RECT,
    scale: f32,
    layout_mode: BottomDockLayoutMode,
) -> (i32, i32, u32, u32, f32) {
    let safe_scale = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    let mon_w = (mon_rect.right - mon_rect.left).max(320);
    let mon_h = (mon_rect.bottom - mon_rect.top).max(240);
    let full_width = matches!(
        layout_mode,
        BottomDockLayoutMode::FullWidthBar | BottomDockLayoutMode::TopFloatingSplit
    );
    let logical_w = if full_width {
        (mon_w as f32 / safe_scale).max(320.0)
    } else {
        BOTTOM_DOCK_FLOATING_CANVAS_WIDTH.min((mon_w as f32 / safe_scale).max(320.0))
    };
    let w_px = if full_width {
        mon_w as u32
    } else {
        (logical_w * safe_scale).round().max(1.0) as u32
    };
    let h_px = ((BOTTOM_DOCK_CANVAS_HEIGHT * safe_scale).round() as i32)
        .min(mon_h)
        .max(1) as u32;
    let x = if full_width {
        mon_rect.left
    } else {
        mon_rect.left + (mon_w - w_px as i32) / 2
    };
    let y = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        mon_rect.top
    } else {
        mon_rect.bottom - h_px as i32
    };
    (x, y, w_px, h_px, logical_w)
}

struct BottomDockState {
    hwnd: HWND,
    scale: f32,
    logical_width: f32,
    logical_height: f32,
    config: ShellCustomizationConfig,
    palette: ThemePalette,
    reduced_motion: bool,
    tracking_mouse: bool,
    hovered: DockHitTarget,
    pressed: DockHitTarget,
    slider_drag: ActiveSliderDrag,
    last_slider_dispatch: Instant,
    dirty: bool,
    animation_just_woke: bool,
    nominal_frame_dt: f32,
    last_frame: Instant,
    clock_text: String,
    pinned_apps: Vec<WindowsPinnedApp>,
    running_apps: Vec<RunningApp>,
    slots: Vec<DockAppSlot>,
    separator_idx: Option<usize>,
    stats: SystemStats,
    weather: WeatherSnapshot,
    privacy: PrivacyIndicatorState,
    caffeine: CaffeineStatus,
    batteries: Vec<BatteryDevice>,
    volume_percent: u8,
    volume_muted: bool,
    brightness_supported: bool,
    brightness_percent: u8,
    fullscreen_hidden: bool,
    live_pill_width_dip: f32,
    active_flyout: DockFlyoutMode,
    preview: DockHoverPreviewState,
    layout: DockLayout,
    animator: DockAnimator,
    graphics: DockGraphicsEngine,
    core: Rc<RefCell<CoreBridge>>,
    last_region_sig: Vec<RegionRect>,
    outside_hook: Option<HHOOK>,
    pending_collapse_top_pill: bool,
}

impl BottomDockState {
    fn refresh_clock(&mut self) {
        let st = unsafe { GetLocalTime() };
        self.clock_text = format!("{:02}:{:02}", st.wHour, st.wMinute);
        let elapsed_ms = (st.wSecond as u32) * 1000 + (st.wMilliseconds as u32);
        let next_ms = 60_000_u32
            .saturating_sub(elapsed_ms)
            .saturating_add(40)
            .max(1000);
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_DOCK_CLOCK_ID, next_ms, None);
        }
    }

    fn laptop_battery(&self) -> Option<(u8, bool)> {
        self.batteries
            .iter()
            .find(|b| b.source == BatterySourceKind::Laptop)
            .map(|b| (b.percentage, b.is_charging))
    }

    fn rebuild_slots_and_icons(&mut self) {
        let (slots, sep) = build_dock_slots(&self.pinned_apps, &self.running_apps);
        let mut active_keys = HashSet::new();
        {
            let core = self.core.borrow();
            for slot in &slots {
                if let Some(ref key) = slot.icon_cache_key {
                    active_keys.insert(key.clone());
                    if !self.graphics.has_icon(key) {
                        let hwnd = slot.primary_hwnd.map(|h| HWND(h as *mut c_void));
                        if let Some(png_bytes) = core.get_app_icon_png_bytes(key, hwnd) {
                            self.graphics.upload_icon_from_png(key, &png_bytes);
                        }
                    }
                }
            }
        }
        self.graphics.prune_unused_icons(&active_keys);
        self.slots = slots;
        self.separator_idx = sep;
        self.recompute_layout();
    }

    fn set_flyout_mode(&mut self, next: DockFlyoutMode) {
        if self.active_flyout == next {
            return;
        }
        self.active_flyout = next;
        let is_open = next.is_open();

        // Mutual exclusion: close Hover Preview and request TopPill collapse when opening a flyout.
        if is_open {
            self.pending_collapse_top_pill = true;
            if self.preview.force_close() {
                self.animator
                    .set_preview_visible(false, self.preview.anchor_center_x, true);
                self.graphics.clear_preview_bitmap();
            }
        }

        // Enable sysinfo process enumeration ONLY while SystemWeather flyout is open.
        self.core
            .borrow()
            .set_stats_process_detail_enabled(next == DockFlyoutMode::SystemWeather);

        if next == DockFlyoutMode::QuickControls {
            let (vol, muted) = self.core.borrow().volume_snapshot();
            let (b_ok, b_val) = self.core.borrow().brightness_snapshot();
            self.volume_percent = vol;
            self.volume_muted = muted;
            self.brightness_supported = b_ok;
            self.brightness_percent = b_val;
        }

        self.animator.set_flyout_open(is_open, self.reduced_motion);
        self.last_frame = Instant::now();
        self.recompute_layout();
        self.sync_click_outside_hook();
    }

    fn sync_window_region(&mut self) {
        let hidden = self.fullscreen_hidden && self.animator.hide_progress.position > 0.85;
        let flyout_open =
            self.active_flyout.is_open() && self.animator.flyout_progress.position > 0.01;
        let preview_open = self.active_flyout == DockFlyoutMode::None
            && self.animator.preview_opacity.position > 0.01;
        let rects = compute_dock_region_rects(
            &self.layout,
            self.config.shape_profile,
            hidden,
            flyout_open,
            preview_open,
            self.scale,
        );
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    fn sync_click_outside_hook(&mut self) {
        if self.active_flyout.is_open() {
            self.update_click_outside_rects();
            if self.outside_hook.is_none() {
                DOCK_HOOK_HWND.store(self.hwnd.0 as isize, Ordering::Release);
                if let Ok(hook) = unsafe {
                    SetWindowsHookExW(WH_MOUSE_LL, Some(dock_click_outside_proc), None, 0)
                } {
                    self.outside_hook = Some(hook);
                }
            }
        } else {
            self.uninstall_click_outside_hook();
        }
    }

    fn update_click_outside_rects(&self) {
        let to_screen = |r: RectF| -> (i32, i32, i32, i32) {
            let mut tl = POINT {
                x: (r.x * self.scale).floor() as i32,
                y: (r.y * self.scale).floor() as i32,
            };
            let mut br = POINT {
                x: (r.right() * self.scale).ceil() as i32,
                y: (r.bottom() * self.scale).ceil() as i32,
            };
            unsafe {
                let _ = ClientToScreen(self.hwnd, &mut tl);
                let _ = ClientToScreen(self.hwnd, &mut br);
            }
            (tl.x, tl.y, br.x, br.y)
        };

        let fly_rect = self.layout.active_flyout_card().unwrap_or_default();
        let trig_rect = match self.active_flyout {
            DockFlyoutMode::SystemWeather => self.layout.left_island,
            DockFlyoutMode::QuickControls => self.layout.right_island,
            DockFlyoutMode::None => RectF::default(),
        };
        let (fl, ft, fr, fb) = to_screen(fly_rect);
        let (tl, tt, tr, tb) = to_screen(trig_rect);
        DOCK_FLY_L.store(fl, Ordering::Relaxed);
        DOCK_FLY_T.store(ft, Ordering::Relaxed);
        DOCK_FLY_R.store(fr, Ordering::Relaxed);
        DOCK_FLY_B.store(fb, Ordering::Relaxed);
        DOCK_TRIG_L.store(tl, Ordering::Relaxed);
        DOCK_TRIG_T.store(tt, Ordering::Relaxed);
        DOCK_TRIG_R.store(tr, Ordering::Relaxed);
        DOCK_TRIG_B.store(tb, Ordering::Relaxed);
    }

    fn uninstall_click_outside_hook(&mut self) {
        DOCK_HOOK_HWND.store(0, Ordering::Release);
        if let Some(hook) = self.outside_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
    }

    fn recompute_layout(&mut self) {
        let hide_travel = dock_resting_height(
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
            self.config.bottom_dock_layout_mode,
        ) + BOTTOM_DOCK_FLOATING_MARGIN_Y
            + 20.0;
        let hide_offset_y = self.animator.hide_progress.position * hide_travel;
        let preview_anchor =
            if self.preview.visible || self.animator.preview_opacity.position > 0.02 {
                Some(self.animator.preview_x.position)
            } else {
                None
            };
        let has_privacy = self.privacy.mic_active || self.privacy.camera_active;

        self.layout = compute_dock_layout(
            self.logical_width,
            self.logical_height,
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
            self.config.bottom_dock_layout_mode,
            self.slots.len(),
            self.separator_idx,
            has_privacy,
            self.live_pill_width_dip,
            preview_anchor,
            self.active_flyout,
            self.animator.flyout_progress.position,
            hide_offset_y,
        );
        self.sync_window_region();
        if self.active_flyout.is_open() {
            self.update_click_outside_rects();
        }
        self.dirty = true;
    }

    fn apply_preview_action(&mut self, action: PreviewTimerAction) {
        unsafe {
            match action {
                PreviewTimerAction::None => {}
                PreviewTimerAction::ArmOpen(ms) => {
                    let _ = KillTimer(self.hwnd, TIMER_PREVIEW_CLOSE_ID);
                    let _ = SetTimer(self.hwnd, TIMER_PREVIEW_OPEN_ID, ms, None);
                }
                PreviewTimerAction::ArmClose(ms) => {
                    let _ = KillTimer(self.hwnd, TIMER_PREVIEW_OPEN_ID);
                    let _ = SetTimer(self.hwnd, TIMER_PREVIEW_CLOSE_ID, ms, None);
                }
                PreviewTimerAction::CancelAll => {
                    let _ = KillTimer(self.hwnd, TIMER_PREVIEW_OPEN_ID);
                    let _ = KillTimer(self.hwnd, TIMER_PREVIEW_CLOSE_ID);
                }
                PreviewTimerAction::SwitchImmediate(hwnd) => {
                    let _ = KillTimer(self.hwnd, TIMER_PREVIEW_CLOSE_ID);
                    self.animator
                        .set_preview_visible(true, self.preview.anchor_center_x, false);
                    self.core.borrow().request_window_preview_async(hwnd);
                    self.recompute_layout();
                }
            }
        }
    }

    fn handle_slider_value_at_x(&mut self, lx: f32, force_dispatch: bool) {
        let Some(ref ctrl) = self.layout.controls_flyout else {
            return;
        };
        let now = Instant::now();
        let should_dispatch = force_dispatch
            || now.saturating_duration_since(self.last_slider_dispatch)
                >= SLIDER_DISPATCH_MIN_INTERVAL;

        match self.slider_drag {
            ActiveSliderDrag::Volume => {
                let ratio = slider_ratio_from_x(lx, ctrl.vol_slider_track);
                let pct = (ratio * 100.0).round().clamp(0.0, 100.0) as u8;
                let changed = pct != self.volume_percent || (pct > 0 && self.volume_muted);
                self.volume_percent = pct;
                if pct > 0 {
                    self.volume_muted = false;
                }
                if changed || force_dispatch {
                    self.dirty = true;
                    if should_dispatch {
                        self.last_slider_dispatch = now;
                        self.core.borrow().set_master_volume_async(pct);
                    }
                }
            }
            ActiveSliderDrag::Brightness => {
                if !self.brightness_supported {
                    return;
                }
                let ratio = slider_ratio_from_x(lx, ctrl.bright_slider_track);
                let pct = (ratio * 100.0).round().clamp(0.0, 100.0) as u8;
                let changed = pct != self.brightness_percent;
                self.brightness_percent = pct;
                if changed || force_dispatch {
                    self.dirty = true;
                    if should_dispatch {
                        self.last_slider_dispatch = now;
                        self.core.borrow().set_brightness_async(pct);
                    }
                }
            }
            ActiveSliderDrag::None => {}
        }
    }

    fn sync_from_core_event(&mut self, kind: usize) {
        match kind {
            CORE_EVENT_DOCK_APPS => {
                self.running_apps = self.core.borrow().dock_apps_snapshot();
                self.rebuild_slots_and_icons();
            }
            CORE_EVENT_STATS => {
                self.stats = self.core.borrow().stats_snapshot();
                self.dirty = true;
            }
            CORE_EVENT_WEATHER => {
                self.weather = self.core.borrow().weather_snapshot();
                self.dirty = true;
            }
            CORE_EVENT_PRIVACY => {
                self.privacy = self.core.borrow().privacy_snapshot();
                self.recompute_layout();
            }
            CORE_EVENT_CAFFEINE => {
                self.caffeine = self.core.borrow().caffeine_snapshot();
                self.dirty = true;
            }
            CORE_EVENT_BATTERY => {
                self.batteries = self.core.borrow().battery_snapshot();
                self.dirty = true;
            }
            CORE_EVENT_HARDWARE_HUD => {
                if self.slider_drag != ActiveSliderDrag::Volume {
                    let (level, muted) = self.core.borrow().volume_snapshot();
                    self.volume_percent = level;
                    self.volume_muted = muted;
                }
                if self.slider_drag != ActiveSliderDrag::Brightness {
                    let (b_ok, b_val) = self.core.borrow().brightness_snapshot();
                    self.brightness_supported = b_ok;
                    self.brightness_percent = b_val;
                }
                self.dirty = true;
            }
            CORE_EVENT_FULLSCREEN => {
                let fs = self.core.borrow().fullscreen_snapshot();
                let next_hidden = self.config.auto_hide_pill_in_fullscreen && fs.is_fullscreen;
                if self.fullscreen_hidden != next_hidden {
                    self.fullscreen_hidden = next_hidden;
                    if next_hidden {
                        self.set_flyout_mode(DockFlyoutMode::None);
                        if self.preview.force_close() {
                            self.animator.set_preview_visible(
                                false,
                                self.preview.anchor_center_x,
                                true,
                            );
                            self.graphics.clear_preview_bitmap();
                        }
                    }
                    self.animator.set_fullscreen_hidden(next_hidden);
                    self.last_frame = Instant::now();
                    self.recompute_layout();
                }
            }
            CORE_EVENT_PREVIEW_READY => {
                if let Some(frame) = self.core.borrow().take_ready_preview() {
                    if self.preview.target_hwnd == Some(frame.hwnd) {
                        self.preview.is_minimized = frame.is_minimized;
                        if !frame.title.is_empty() {
                            self.preview.target_title = frame.title.clone();
                        }
                        self.graphics.upload_preview_pbgra(&frame);
                        self.dirty = true;
                    }
                }
            }
            _ => {}
        }
    }

    fn apply_theme_live(&mut self, theme: SurfaceThemePreset) {
        self.config.surface_theme = theme;
        self.palette = ThemePalette::resolve(
            self.config.surface_theme,
            self.config.accent_color,
            self.config.border_style,
        );
        self.dirty = true;
    }

    fn reposition_and_resize(&mut self) {
        let mon_rect = monitor_rect_for_window(self.hwnd);
        let (x, y, w_px, h_px, logical_w) =
            compute_dock_window_bounds(mon_rect, self.scale, self.config.bottom_dock_layout_mode);
        self.logical_width = logical_w;
        self.logical_height = (h_px as f32) / self.scale;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w_px as i32,
                h_px as i32,
                SWP_NOACTIVATE,
            );
        }
        let _ = self.graphics.resize(w_px, h_px, self.scale);
        self.core
            .borrow()
            .sync_work_area_for_layout(&self.config, mon_rect.into(), self.scale);
        self.recompute_layout();
    }

    fn cycle_layout_mode_live(&mut self) -> BottomDockLayoutMode {
        self.config.bottom_dock_layout_mode =
            cycle_dock_layout_mode(self.config.bottom_dock_layout_mode);
        self.set_flyout_mode(DockFlyoutMode::None);
        if self.preview.force_close() {
            self.animator
                .set_preview_visible(false, self.preview.anchor_center_x, true);
            self.graphics.clear_preview_bitmap();
        }
        self.reposition_and_resize();
        self.config.bottom_dock_layout_mode
    }

    fn on_animation_wakeup(&mut self) {
        self.animation_just_woke = true;
        self.last_frame = Instant::now();
    }

    fn step_and_render(&mut self) -> bool {
        let now = Instant::now();
        let dt = if self.animation_just_woke {
            self.animation_just_woke = false;
            self.nominal_frame_dt
        } else {
            now.saturating_duration_since(self.last_frame).as_secs_f32()
        };
        self.last_frame = now;

        if self.animator.is_active() {
            self.animator.step(dt, self.reduced_motion);
            self.recompute_layout();
        }
        self.render_if_dirty()
    }

    fn render_if_dirty(&mut self) -> bool {
        if !self.dirty {
            return false;
        }
        self.dirty = false;
        let state = DockRenderState {
            palette: self.palette,
            shape: self.config.shape_profile,
            layout: &self.layout,
            stats: &self.stats,
            weather: &self.weather,
            privacy: &self.privacy,
            caffeine: self.caffeine,
            slots: &self.slots,
            volume_percent: self.volume_percent,
            volume_muted: self.volume_muted,
            brightness_supported: self.brightness_supported,
            brightness_percent: self.brightness_percent,
            clock_text: &self.clock_text,
            battery_percent: self.laptop_battery(),
            hovered: self.hovered,
            pressed: self.pressed,
            hover_lift: self.animator.hover_lift.position,
            flyout_opacity: self.animator.flyout_progress.position,
            preview_opacity: self.animator.preview_opacity.position,
            preview_title: &self.preview.target_title,
            preview_minimized: self.preview.is_minimized,
            preview_hwnd: self.preview.target_hwnd,
        };
        self.graphics.render(&state).is_ok()
    }
}

pub struct BottomDockHost {
    hwnd: HWND,
    state: *mut BottomDockState,
}

impl BottomDockHost {
    pub fn create(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        core: Rc<RefCell<CoreBridge>>,
        config: ShellCustomizationConfig,
    ) -> Result<Self, String> {
        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }
            .map_err(|e| format!("LoadCursorW failed: {e}"))?;

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(dock_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: DOCK_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0 {
            return Err(String::from("RegisterClassExW(BottomDock) failed"));
        }

        let (mon_rect, initial_scale) = primary_monitor_rect_and_scale();
        let (x, y, w_px, h_px, _logical_w) =
            compute_dock_window_bounds(mon_rect, initial_scale, config.bottom_dock_layout_mode);

        let ex_style =
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                DOCK_CLASS_NAME,
                DOCK_WINDOW_TITLE,
                WS_POPUP,
                x,
                y,
                w_px as i32,
                h_px as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW(BottomDock) failed: {e}"))?;

        let actual_dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if actual_dpi > 0 {
            actual_dpi as f32 / 96.0
        } else {
            initial_scale
        };
        let (x, y, w_px, h_px, logical_w) =
            compute_dock_window_bounds(mon_rect, scale, config.bottom_dock_layout_mode);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                w_px as i32,
                h_px as i32,
                SWP_NOACTIVATE,
            );
        }

        let graphics = DockGraphicsEngine::new(gpu, hwnd, w_px, h_px, scale)?;
        core.borrow().register_bottom_dock_hwnd(hwnd);

        let (
            pinned_apps,
            running_apps,
            stats,
            weather,
            privacy,
            caffeine,
            batteries,
            (vol, muted),
            (bright_ok, bright_val),
        ) = {
            let c = core.borrow();
            (
                c.load_initial_pinned_apps(),
                c.dock_apps_snapshot(),
                c.stats_snapshot(),
                c.weather_snapshot(),
                c.privacy_snapshot(),
                c.caffeine_snapshot(),
                c.battery_snapshot(),
                c.volume_snapshot(),
                c.brightness_snapshot(),
            )
        };
        let anim_style = config.animation_style;

        let mut boxed = Box::new(BottomDockState {
            hwnd,
            scale,
            logical_width: logical_w,
            logical_height: (h_px as f32) / scale,
            config,
            palette,
            reduced_motion: query_reduced_motion(),
            tracking_mouse: false,
            hovered: DockHitTarget::Outside,
            pressed: DockHitTarget::Outside,
            slider_drag: ActiveSliderDrag::None,
            last_slider_dispatch: Instant::now(),
            dirty: true,
            animation_just_woke: false,
            nominal_frame_dt: query_nominal_frame_dt_secs(),
            last_frame: Instant::now(),
            clock_text: String::new(),
            pinned_apps,
            running_apps,
            slots: Vec::new(),
            separator_idx: None,
            stats,
            weather,
            privacy,
            caffeine,
            batteries,
            volume_percent: vol,
            volume_muted: muted,
            brightness_supported: bright_ok,
            brightness_percent: bright_val,
            fullscreen_hidden: false,
            live_pill_width_dip: 188.0,
            active_flyout: DockFlyoutMode::None,
            preview: DockHoverPreviewState::default(),
            layout: DockLayout::default(),
            animator: DockAnimator::new(anim_style),
            graphics,
            core,
            last_region_sig: Vec::new(),
            outside_hook: None,
            pending_collapse_top_pill: false,
        });

        boxed.refresh_clock();
        boxed.rebuild_slots_and_icons();

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }

        let host = Self {
            hwnd,
            state: state_ptr,
        };
        let _ = host.render_if_dirty();
        Ok(host)
    }

    pub fn layout_mode(&self) -> BottomDockLayoutMode {
        unsafe { (*self.state).config.bottom_dock_layout_mode }
    }

    pub fn top_split_resting_height_dip(&self) -> f32 {
        unsafe {
            let st = &*self.state;
            dock_resting_height(
                st.config.bottom_dock_size,
                st.config.bottom_dock_scale_percent,
                BottomDockLayoutMode::TopFloatingSplit,
            )
        }
    }

    pub fn sync_top_split_pill_width(&self, pill_width_dip: f32) -> Option<f32> {
        unsafe {
            let st = &mut *self.state;
            if st.config.bottom_dock_layout_mode != BottomDockLayoutMode::TopFloatingSplit {
                return None;
            }
            if (st.live_pill_width_dip - pill_width_dip).abs() > 0.25 {
                st.live_pill_width_dip = pill_width_dip;
                st.recompute_layout();
            }
            st.layout.top_split_pill_center_x()
        }
    }

    pub fn close_active_flyout(&self) {
        unsafe {
            let st = &mut *self.state;
            if st.active_flyout.is_open() {
                st.set_flyout_mode(DockFlyoutMode::None);
            }
        }
    }

    pub fn take_pending_collapse_top_pill(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_collapse_top_pill;
            st.pending_collapse_top_pill = false;
            val
        }
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).animator.is_active() }
    }

    pub fn on_animation_wakeup(&self) {
        unsafe { (*self.state).on_animation_wakeup() };
    }

    pub fn step_and_render(&self) -> bool {
        unsafe { (*self.state).step_and_render() }
    }

    pub fn render_if_dirty(&self) -> bool {
        unsafe { (*self.state).render_if_dirty() }
    }

    pub fn apply_theme_live(&self, theme: SurfaceThemePreset) {
        unsafe { (*self.state).apply_theme_live(theme) };
    }

    pub fn cycle_layout_mode_live(&self) -> BottomDockLayoutMode {
        unsafe { (*self.state).cycle_layout_mode_live() }
    }
}

impl Drop for BottomDockHost {
    fn drop(&mut self) {
        unsafe {
            for id in [
                TIMER_DOCK_CLOCK_ID,
                TIMER_PREVIEW_OPEN_ID,
                TIMER_PREVIEW_CLOSE_ID,
            ] {
                let _ = KillTimer(self.hwnd, id);
            }
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let mut boxed = Box::from_raw(self.state);
                boxed.uninstall_click_outside_hook();
                boxed.core.borrow().set_stats_process_detail_enabled(false);
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn dock_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BottomDockState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_NCHITTEST => {
            if state.fullscreen_hidden && state.animator.hide_progress.position > 0.85 {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let (sx, sy) = decode_lparam_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            if !ScreenToClient(hwnd, &mut pt).as_bool() {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let lx = pt.x as f32 / state.scale;
            let ly = pt.y as f32 / state.scale;
            let hit = hit_test_dock_point(&state.layout, lx, ly);
            if hit == DockHitTarget::Outside {
                // Keep hover bridge inside center_island <-> preview_card interactive while preview is open.
                if state.preview.visible {
                    if let Some(ref preview) = state.layout.preview_card {
                        let min_y = preview.card.y.min(state.layout.center_island.y);
                        let max_y = preview
                            .card
                            .bottom()
                            .max(state.layout.center_island.bottom());
                        let bx0 = preview.card.x.min(state.layout.center_island.x);
                        let bx1 = preview.card.right().max(state.layout.center_island.right());
                        if lx >= bx0 && lx <= bx1 && ly >= min_y && ly <= max_y {
                            return LRESULT(HTCLIENT as isize);
                        }
                    }
                }
                LRESULT(HTTRANSPARENT as isize)
            } else {
                LRESULT(HTCLIENT as isize)
            }
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let interactive = matches!(
                state.hovered,
                DockHitTarget::LeftIslandBody
                    | DockHitTarget::CaffeineButton
                    | DockHitTarget::AppSlot(_)
                    | DockHitTarget::RightIslandBody
                    | DockHitTarget::VolumeButton
                    | DockHitTarget::PreviewCardBody
                    | DockHitTarget::PreviewCloseButton
                    | DockHitTarget::FlyoutWeatherRefreshButton
                    | DockHitTarget::FlyoutCaffeineButton
                    | DockHitTarget::FlyoutVolumeMuteButton
                    | DockHitTarget::FlyoutVolumeSlider
                    | DockHitTarget::FlyoutBrightnessSlider
            ) || state.slider_drag != ActiveSliderDrag::None;
            let cursor_id = if interactive { IDC_HAND } else { IDC_ARROW };
            if let Ok(cur) = LoadCursorW(None, cursor_id) {
                let _ = SetCursor(cur);
            }
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            if !state.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    state.tracking_mouse = true;
                }
            }
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.slider_drag != ActiveSliderDrag::None {
                state.handle_slider_value_at_x(lx, false);
                return LRESULT(0);
            }

            let next_hit = hit_test_dock_point(&state.layout, lx, ly);
            if next_hit != state.hovered {
                state.hovered = next_hit;
                let over_slot = matches!(next_hit, DockHitTarget::AppSlot(_));
                state.animator.set_hover_slot_active(over_slot);
                state.last_frame = Instant::now();
                state.dirty = true;

                if !state.active_flyout.is_open() {
                    match next_hit {
                        DockHitTarget::AppSlot(idx) => {
                            if let (Some(slot), Some(slot_rect)) =
                                (state.slots.get(idx), state.layout.app_slots.get(idx))
                            {
                                if let Some(target_hwnd) = slot.primary_hwnd {
                                    let center_x = slot_rect.x + slot_rect.width * 0.5;
                                    let action = state.preview.on_hover_running_slot(
                                        &slot.app_key,
                                        target_hwnd,
                                        &slot.active_title,
                                        slot.is_minimized,
                                        center_x,
                                    );
                                    state.apply_preview_action(action);
                                } else {
                                    let action = state.preview.on_hover_non_running_or_outside();
                                    state.apply_preview_action(action);
                                }
                            }
                        }
                        DockHitTarget::PreviewCardBody | DockHitTarget::PreviewCloseButton => {
                            state.apply_preview_action(PreviewTimerAction::CancelAll);
                        }
                        _ => {
                            let action = state.preview.on_hover_non_running_or_outside();
                            state.apply_preview_action(action);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            state.hovered = DockHitTarget::Outside;
            state.pressed = DockHitTarget::Outside;
            state.animator.set_hover_slot_active(false);
            let action = state.preview.on_hover_non_running_or_outside();
            state.apply_preview_action(action);
            state.dirty = true;
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;
            let target = hit_test_dock_point(&state.layout, lx, ly);

            if target == DockHitTarget::FlyoutVolumeSlider {
                state.slider_drag = ActiveSliderDrag::Volume;
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }
            if target == DockHitTarget::FlyoutBrightnessSlider && state.brightness_supported {
                state.slider_drag = ActiveSliderDrag::Brightness;
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }

            state.pressed = target;
            state.dirty = true;
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.slider_drag != ActiveSliderDrag::None {
                state.handle_slider_value_at_x(lx, true);
                state.slider_drag = ActiveSliderDrag::None;
                state.pressed = DockHitTarget::Outside;
                let _ = ReleaseCapture();
                state.dirty = true;
                return LRESULT(0);
            }

            let target = hit_test_dock_point(&state.layout, lx, ly);
            let pressed = state.pressed;
            state.pressed = DockHitTarget::Outside;
            state.dirty = true;
            if target == pressed {
                match target {
                    DockHitTarget::LeftIslandBody => {
                        let next = state.active_flyout.toggle(DockFlyoutMode::SystemWeather);
                        state.set_flyout_mode(next);
                    }
                    DockHitTarget::CaffeineButton | DockHitTarget::FlyoutCaffeineButton => {
                        state.caffeine = state.core.borrow().toggle_caffeine();
                        state.dirty = true;
                    }
                    DockHitTarget::FlyoutWeatherRefreshButton => {
                        state.core.borrow().refresh_weather_async();
                    }
                    DockHitTarget::VolumeButton | DockHitTarget::RightIslandBody => {
                        let next = state.active_flyout.toggle(DockFlyoutMode::QuickControls);
                        state.set_flyout_mode(next);
                    }
                    DockHitTarget::FlyoutVolumeMuteButton => {
                        state.core.borrow().toggle_master_mute_async();
                    }
                    DockHitTarget::AppSlot(idx) => {
                        state.set_flyout_mode(DockFlyoutMode::None);
                        if let Some(slot) = state.slots.get(idx) {
                            if let Some(target_hwnd) = slot.primary_hwnd {
                                state.core.borrow().focus_or_toggle_window(target_hwnd);
                            } else if let Some(ref lp) = slot.launch_path {
                                state
                                    .core
                                    .borrow()
                                    .launch_app_async(lp.clone(), slot.args.clone());
                            }
                        }
                    }
                    DockHitTarget::PreviewCardBody => {
                        if let Some(target_hwnd) = state.preview.target_hwnd {
                            state.core.borrow().activate_window(target_hwnd);
                            if state.preview.force_close() {
                                state.animator.set_preview_visible(
                                    false,
                                    state.preview.anchor_center_x,
                                    false,
                                );
                                state.recompute_layout();
                            }
                        }
                    }
                    DockHitTarget::PreviewCloseButton => {
                        if let Some(target_hwnd) = state.preview.target_hwnd {
                            state.core.borrow().close_window(target_hwnd);
                            if state.preview.force_close() {
                                state.animator.set_preview_visible(
                                    false,
                                    state.preview.anchor_center_x,
                                    false,
                                );
                                state.graphics.clear_preview_bitmap();
                                state.recompute_layout();
                            }
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if state.slider_drag != ActiveSliderDrag::None {
                state.slider_drag = ActiveSliderDrag::None;
                state.pressed = DockHitTarget::Outside;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target = hit_test_dock_point(
                &state.layout,
                cx as f32 / state.scale,
                cy as f32 / state.scale,
            );
            if let DockHitTarget::AppSlot(idx) = target {
                if let Some(target_hwnd) = state.slots.get(idx).and_then(|s| s.primary_hwnd) {
                    state.core.borrow().close_window(target_hwnd);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target = hit_test_dock_point(
                &state.layout,
                cx as f32 / state.scale,
                cy as f32 / state.scale,
            );
            if let DockHitTarget::AppSlot(idx) = target {
                if let Some(slot) = state.slots.get(idx).cloned() {
                    state.core.borrow().toggle_pin_app(
                        &mut state.pinned_apps,
                        &slot.app_key,
                        &slot.name,
                        slot.launch_path.as_deref(),
                    );
                    state.rebuild_slots_and_icons();
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            if matches!(
                state.hovered,
                DockHitTarget::VolumeButton
                    | DockHitTarget::RightIslandBody
                    | DockHitTarget::FlyoutVolumeSlider
            ) {
                let step = if delta > 0 { 2 } else { -2 };
                state.core.borrow().adjust_master_volume_delta_async(step);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && state.active_flyout.is_open() {
                state.set_flyout_mode(DockFlyoutMode::None);
            }
            LRESULT(0)
        }
        WM_APP_DOCK_CLICK_OUTSIDE => {
            if state.active_flyout.is_open() {
                state.set_flyout_mode(DockFlyoutMode::None);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_DOCK_CLOCK_ID => {
                    state.refresh_clock();
                    state.dirty = true;
                }
                TIMER_PREVIEW_OPEN_ID => {
                    let _ = KillTimer(hwnd, TIMER_PREVIEW_OPEN_ID);
                    if !state.active_flyout.is_open() {
                        if let Some(target_hwnd) = state.preview.on_open_timer_fired() {
                            state.animator.set_preview_visible(
                                true,
                                state.preview.anchor_center_x,
                                true,
                            );
                            state
                                .core
                                .borrow()
                                .request_window_preview_async(target_hwnd);
                            state.last_frame = Instant::now();
                            state.recompute_layout();
                        }
                    }
                }
                TIMER_PREVIEW_CLOSE_ID => {
                    let _ = KillTimer(hwnd, TIMER_PREVIEW_CLOSE_ID);
                    if state.preview.on_close_timer_fired() {
                        state.animator.set_preview_visible(
                            false,
                            state.preview.anchor_center_x,
                            false,
                        );
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_CORE_EVENT => {
            state.sync_from_core_event(wparam.0);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if new_dpi > 0 {
                state.scale = new_dpi as f32 / 96.0;
                state.nominal_frame_dt = query_nominal_frame_dt_secs();
                state.reposition_and_resize();
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            state.nominal_frame_dt = query_nominal_frame_dt_secs();
            state.reposition_and_resize();
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            state.reduced_motion = query_reduced_motion();
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            state.core.borrow_mut().shutdown();
            LRESULT(1)
        }
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                state.core.borrow_mut().shutdown();
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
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

fn monitor_rect_for_window(hwnd: HWND) -> RECT {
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

fn query_nominal_frame_dt_secs() -> f32 {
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

fn query_reduced_motion() -> bool {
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
