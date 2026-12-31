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
    AudioOutputDevice, AudioSessionVolume, BluetoothDeviceInfo, CaffeineStatus, MicrophoneStatus,
    PrivacyIndicatorState, QuickControlsState, RunningApp, ShellCustomizationConfig,
    SurfaceThemePreset, SystemStats, WifiNetwork, WindowsPinnedApp,
};
use limzshell_core::services::controls::PowerAction;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, BOOL, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ScreenToClient,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, GetCursorPos, GetWindowLongPtrW, KillTimer, LoadCursorW, PostMessageW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos,
    SetWindowsHookExW, ShowWindow, SystemParametersInfoW, TrackPopupMenu, UnhookWindowsHookEx,
    GWLP_USERDATA, HHOOK, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    MA_NOACTIVATE, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSLLHOOKSTRUCT, SPI_GETCLIENTAREAANIMATION,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WH_MOUSE_LL, WM_APP, WM_CAPTURECHANGED, WM_DESTROY,
    WM_DPICHANGED, WM_ENDSESSION, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_QUERYENDSESSION,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_AUDIO_OUTPUTS, CORE_EVENT_AUDIO_SESSIONS, CORE_EVENT_BT_LIST,
    CORE_EVENT_CAFFEINE, CORE_EVENT_DOCK_APPS, CORE_EVENT_FULLSCREEN, CORE_EVENT_HARDWARE_HUD,
    CORE_EVENT_MIC_STATUS, CORE_EVENT_NETWORK_RADIO, CORE_EVENT_PREVIEW_READY, CORE_EVENT_PRIVACY,
    CORE_EVENT_STATS, CORE_EVENT_WEATHER, CORE_EVENT_WIFI_LIST, WM_APP_CORE_EVENT,
};
use crate::dock_graphics::{DockGraphicsEngine, DockRenderState};
use crate::dock_layout::{
    center_dock_target_metrics, compute_dock_layout, compute_dock_region_rects,
    compute_dock_tooltip_rect, dock_target_island_metrics, dock_tooltip_target_rect,
    hit_test_dock_point, resting_bar_tooltip_label, right_settings_target_metrics,
    slider_ratio_from_x, DockHitTarget, DockLayout, DockTooltipSpec, DockTooltipState,
    DockTooltipTimerAction, IslandMorphState,
};
use crate::dock_state::{
    build_dock_slots, dock_island_radius, dock_resting_height, local_today, step_calendar_month,
    BarPosition, CenterDockExpandMode, ControlCenterSubView, DockAnimator, DockAppSlot,
    DockExpandMode, DockHoverPreviewState, IdleAutoHideState, IdleHideTimerAction, LocalDate,
    PendingPowerConfirm, PreviewTimerAction, BOTTOM_DOCK_CANVAS_HEIGHT,
    BOTTOM_DOCK_FLOATING_MARGIN_Y,
};
use crate::gpu::SharedGraphicsDevice;
use crate::layout::RectF;
use crate::spring::{DockCenterAnchorSnapshot, MAX_DT_SECS};
use crate::theme::ThemePalette;
use crate::window::{apply_window_region, decode_lparam_coords, RegionRect};

const DOCK_CLASS_NAME: PCWSTR = w!("LimzShellNativeBottomDock");
const DOCK_WINDOW_TITLE: PCWSTR = w!("LimzShell Native Bottom Dock");

const TIMER_PREVIEW_OPEN_ID: usize = 102;
const TIMER_PREVIEW_CLOSE_ID: usize = 103;
const TIMER_MIXER_POLL_ID: usize = 104;
const TIMER_IDLE_HIDE_ID: usize = 105;
const TIMER_IDLE_POLL_ID: usize = 106;
const TIMER_TOOLTIP_DWELL_ID: usize = 107;
const MIXER_POLL_INTERVAL_MS: u32 = 1500;
const IDLE_POLL_INTERVAL_MS: u32 = 120;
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

#[derive(Debug, Clone, Copy)]
pub struct CenterOverlaySyncResult {
    pub pill_anchor_x_dip: f32,
}

/// Live screen-space rect of an embedded body sub-rect for zero-gap WinSearch, Alt+Tab, or Settings.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedBodySnapshot {
    pub screen_x_px: i32,
    pub screen_y_px: i32,
    pub width_dip: f32,
    pub height_dip: f32,
    pub radius_dip: f32,
    pub expand_progress: f32,
    pub unfold_downward: bool,
}

const PIN_DRAG_THRESHOLD_DIP: f32 = 6.0;
const MENU_CMD_MOVE_LEFT: usize = 1001;
const MENU_CMD_MOVE_RIGHT: usize = 1002;
const MENU_CMD_TOGGLE_PIN: usize = 1003;
const MENU_CMD_CLOSE_WINDOW: usize = 1004;

#[derive(Debug, Clone, Copy, PartialEq)]
struct ActivePinDrag {
    from_idx: usize,
    target_idx: usize,
    start_x: f32,
    current_x: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveSliderDrag {
    None,
    Volume,
    Brightness,
    AppMixer(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DockHoverAction {
    InspectAppSlot(usize),
    KeepPreviewOpen,
    ClosePreview,
}

fn has_fullscreen_override_for(
    center_expand_mode: CenterDockExpandMode,
    search_open: bool,
    expand_mode: DockExpandMode,
) -> bool {
    center_expand_mode.is_open() || search_open || expand_mode == DockExpandMode::RightSettings
}

fn effective_fullscreen_hidden_for(
    fullscreen_hidden: bool,
    center_expand_mode: CenterDockExpandMode,
    search_open: bool,
    expand_mode: DockExpandMode,
) -> bool {
    fullscreen_hidden && !has_fullscreen_override_for(center_expand_mode, search_open, expand_mode)
}

fn effective_hidden_for(
    fullscreen_hidden: bool,
    idle_hidden: bool,
    center_expand_mode: CenterDockExpandMode,
    search_open: bool,
    expand_mode: DockExpandMode,
) -> bool {
    if has_fullscreen_override_for(center_expand_mode, search_open, expand_mode) {
        false
    } else {
        fullscreen_hidden || idle_hidden
    }
}

fn apply_idle_hide_timer_tick(
    idle_hide: &mut IdleAutoHideState,
    fullscreen_hidden: bool,
    keep_visible: bool,
) -> bool {
    if fullscreen_hidden {
        idle_hide.timer_armed = false;
        return false;
    }
    idle_hide.on_hide_timer_fired(keep_visible)
}

fn resolve_dock_hover_action(target: DockHitTarget) -> DockHoverAction {
    match target {
        DockHitTarget::AppSlot(idx) => DockHoverAction::InspectAppSlot(idx),
        DockHitTarget::PreviewCardBody | DockHitTarget::PreviewCloseButton => {
            DockHoverAction::KeepPreviewOpen
        }
        _ => DockHoverAction::ClosePreview,
    }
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
    last_cc_hud_dispatch: Option<Instant>,
    dirty: bool,
    animation_just_woke: bool,
    nominal_frame_dt: f32,
    last_frame: Instant,
    pinned_apps: Vec<WindowsPinnedApp>,
    running_apps: Vec<RunningApp>,
    slots: Vec<DockAppSlot>,
    separator_idx: Option<usize>,
    stats: SystemStats,
    weather: WeatherSnapshot,
    today: LocalDate,
    calendar_view_year: i32,
    calendar_view_month: u32,
    privacy: PrivacyIndicatorState,
    caffeine: CaffeineStatus,
    volume_percent: u8,
    volume_muted: bool,
    brightness_supported: bool,
    brightness_percent: u8,
    network: QuickControlsState,
    mic: MicrophoneStatus,
    audio_sessions: Vec<AudioSessionVolume>,
    audio_outputs: Vec<AudioOutputDevice>,
    mixer_scroll: usize,
    wifi_networks: Vec<WifiNetwork>,
    bt_devices: Vec<BluetoothDeviceInfo>,
    subview_scroll: usize,
    cc_subview: ControlCenterSubView,
    power_confirm: PendingPowerConfirm,
    fullscreen_hidden: bool,
    idle_hide: IdleAutoHideState,
    idle_poll_active: bool,
    external_keep_visible: bool,
    context_menu_open: bool,
    live_pill_width_dip: f32,
    expand_mode: DockExpandMode,
    center_expand_mode: CenterDockExpandMode,
    alttab_body_width_dip: f32,
    preview: DockHoverPreviewState,
    layout: DockLayout,
    animator: DockAnimator,
    graphics: DockGraphicsEngine,
    core: Rc<RefCell<CoreBridge>>,
    last_region_sig: Vec<RegionRect>,
    outside_hook: Option<HHOOK>,
    pending_collapse_top_pill: bool,
    pending_open_settings: bool,
    pending_toggle_search: bool,
    search_open: bool,
    pin_drag_candidate: Option<(usize, f32)>,
    active_pin_drag: Option<ActivePinDrag>,
    tooltip: DockTooltipState,
}

impl BottomDockState {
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
        self.sync_morph_targets(false);
        self.recompute_layout();
    }

    fn sync_morph_targets(&mut self, snap: bool) {
        let has_privacy = self.privacy.mic_active || self.privacy.camera_active;
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            self.expand_mode,
            self.cc_subview,
            self.audio_sessions.len(),
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
            self.config.shape_profile,
            has_privacy,
            self.logical_width,
            self.logical_height,
        );
        let (set_w, set_h, set_r) = right_settings_target_metrics(
            self.expand_mode,
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
            self.config.shape_profile,
            self.logical_width,
            self.logical_height,
        );
        let (cw, ch, cr) = center_dock_target_metrics(
            self.center_expand_mode,
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
            self.config.shape_profile,
            self.slots.len(),
            self.separator_idx,
            self.alttab_body_width_dip,
            self.logical_width,
            self.logical_height,
        );
        self.animator.sync_left_stats_morph(
            self.expand_mode == DockExpandMode::LeftSystem,
            sw,
            sh,
            sr,
            snap,
        );
        self.animator.sync_left_weather_morph(
            self.expand_mode == DockExpandMode::LeftWeather,
            ww,
            wh,
            wr,
            snap,
        );
        self.animator.sync_right_controls_morph(
            self.expand_mode == DockExpandMode::RightControls,
            rw,
            rh,
            rr,
            snap,
        );
        self.animator.sync_right_settings_morph(
            self.expand_mode == DockExpandMode::RightSettings,
            set_w,
            set_h,
            set_r,
            snap,
        );
        self.animator
            .sync_center_morph(self.center_expand_mode.is_open(), cw, ch, cr, snap);
    }

    fn reassert_topmost_and_region(&mut self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        self.last_region_sig.clear();
    }

    fn set_center_expand_mode(&mut self, mode: CenterDockExpandMode, alttab_body_w: f32) {
        let changed = self.center_expand_mode != mode
            || (mode == CenterDockExpandMode::AltTab
                && (self.alttab_body_width_dip - alttab_body_w).abs() > 1.0);
        if !changed {
            return;
        }
        self.center_expand_mode = mode;
        if mode == CenterDockExpandMode::AltTab {
            self.alttab_body_width_dip = alttab_body_w;
        }
        if mode.is_open() {
            self.dismiss_tooltip();
            self.pending_collapse_top_pill = true;
            if self.expand_mode.is_open() {
                self.set_expand_mode(DockExpandMode::None);
            }
            if self.preview.force_close() {
                self.animator
                    .set_preview_visible(false, self.preview.anchor_center_x, true);
                self.graphics.clear_preview_bitmap();
            }
            if self.fullscreen_hidden || self.idle_hide.hidden {
                let act = self.idle_hide.force_reveal();
                self.apply_idle_timer_action(act);
                // Snap hide_progress before anchor snapshot so WinSearch/Alt+Tab opens at on-screen Y.
                self.animator.hide_progress.snap_to(0.0);
                self.reassert_topmost_and_region();
            }
        } else if self.fullscreen_hidden {
            self.animator.set_fullscreen_hidden(self.effective_hidden());
        }
        self.sync_morph_targets(self.reduced_motion);
        self.last_frame = Instant::now();
        self.recompute_layout();
        self.sync_idle_auto_hide();
    }

    fn set_expand_mode(&mut self, next: DockExpandMode) {
        if self.expand_mode == next {
            return;
        }
        let prev = self.expand_mode;
        self.expand_mode = next;
        self.cc_subview = ControlCenterSubView::Main;
        self.power_confirm = PendingPowerConfirm::None;
        self.mixer_scroll = 0;
        self.subview_scroll = 0;
        let is_open = next.is_open();

        // Mutual exclusion: close Hover Preview, dismiss tooltip, and request TopPill collapse when expanding an island.
        if is_open {
            self.dismiss_tooltip();
            if next == DockExpandMode::LeftWeather {
                let now_date = local_today();
                self.today = now_date;
                self.calendar_view_year = now_date.year;
                self.calendar_view_month = now_date.month;
            }
            self.pending_collapse_top_pill = true;
            if self.preview.force_close() {
                self.animator
                    .set_preview_visible(false, self.preview.anchor_center_x, true);
                self.graphics.clear_preview_bitmap();
            }
            if next == DockExpandMode::RightSettings
                && (self.fullscreen_hidden || self.idle_hide.hidden)
            {
                let act = self.idle_hide.force_reveal();
                self.apply_idle_timer_action(act);
                self.animator.hide_progress.snap_to(0.0);
                self.reassert_topmost_and_region();
            }
        } else if prev == DockExpandMode::RightSettings && self.fullscreen_hidden {
            self.animator.set_fullscreen_hidden(self.effective_hidden());
        }

        // Enable sysinfo process enumeration ONLY while LeftSystem is open.
        self.core
            .borrow()
            .set_stats_process_detail_enabled(next == DockExpandMode::LeftSystem);

        // Poll per-app WASAPI audio sessions ONLY while RightControls is open.
        if next == DockExpandMode::RightControls {
            let c = self.core.borrow();
            let (vol, muted) = c.volume_snapshot();
            let (b_ok, b_val) = c.brightness_snapshot();
            self.volume_percent = vol;
            self.volume_muted = muted;
            self.brightness_supported = b_ok;
            self.brightness_percent = b_val;
            self.network = c.network_radio_snapshot();
            self.mic = c.mic_status_snapshot();
            self.audio_outputs = c.audio_output_devices_snapshot();
            c.refresh_network_and_mic_async();
            c.refresh_audio_sessions_async();
            c.refresh_audio_outputs_async();
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_MIXER_POLL_ID, MIXER_POLL_INTERVAL_MS, None);
            }
        } else {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_MIXER_POLL_ID);
            }
        }

        self.sync_morph_targets(self.reduced_motion);
        self.last_frame = Instant::now();
        self.recompute_layout();
        self.sync_click_outside_hook();
        self.sync_idle_auto_hide();
    }

    fn has_active_fullscreen_override(&self) -> bool {
        has_fullscreen_override_for(self.center_expand_mode, self.search_open, self.expand_mode)
    }

    fn effective_fullscreen_hidden(&self) -> bool {
        effective_fullscreen_hidden_for(
            self.fullscreen_hidden,
            self.center_expand_mode,
            self.search_open,
            self.expand_mode,
        )
    }

    fn effective_hidden(&self) -> bool {
        effective_hidden_for(
            self.fullscreen_hidden,
            self.idle_hide.hidden,
            self.center_expand_mode,
            self.search_open,
            self.expand_mode,
        )
    }

    fn current_hide_offset_y_dip(&self) -> f32 {
        let hide_travel = dock_resting_height(
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
        ) + BOTTOM_DOCK_FLOATING_MARGIN_Y
            + 20.0;
        self.animator.hide_progress.position * hide_travel
    }

    fn is_cursor_in_idle_reveal_strip(&self) -> bool {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return false;
        }
        if !unsafe { ScreenToClient(self.hwnd, &mut pt) }.as_bool() {
            return false;
        }
        let lx = pt.x as f32 / self.scale;
        let ly = pt.y as f32 / self.scale;
        self.layout
            .idle_reveal_strip
            .inflated(6.0, 4.0)
            .contains(lx, ly)
    }

    fn is_cursor_over_bar_or_reveal_zone(&self) -> bool {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return false;
        }
        if !unsafe { ScreenToClient(self.hwnd, &mut pt) }.as_bool() {
            return false;
        }
        let lx = pt.x as f32 / self.scale;
        let ly = pt.y as f32 / self.scale;
        if self
            .layout
            .idle_reveal_strip
            .inflated(6.0, 4.0)
            .contains(lx, ly)
        {
            return true;
        }
        if self.layout.pill_slot.inflated(4.0, 6.0).contains(lx, ly) {
            return true;
        }
        hit_test_dock_point(&self.layout, lx, ly) != DockHitTarget::Outside
    }

    fn should_keep_visible_for_idle_hide(&self) -> bool {
        self.external_keep_visible
            || self.expand_mode.is_open()
            || self.center_expand_mode.is_open()
            || self.slider_drag != ActiveSliderDrag::None
            || self.active_pin_drag.is_some()
            || self.context_menu_open
            || self.is_cursor_over_bar_or_reveal_zone()
    }

    fn sync_idle_poll_timer(&mut self) {
        let want = self.idle_hide.enabled && !self.fullscreen_hidden;
        if want == self.idle_poll_active {
            return;
        }
        self.idle_poll_active = want;
        unsafe {
            if want {
                let _ = SetTimer(self.hwnd, TIMER_IDLE_POLL_ID, IDLE_POLL_INTERVAL_MS, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_IDLE_POLL_ID);
            }
        }
    }

    fn apply_idle_timer_action(&self, action: IdleHideTimerAction) {
        unsafe {
            match action {
                IdleHideTimerAction::None => {}
                IdleHideTimerAction::ArmHide(ms) => {
                    let _ = SetTimer(self.hwnd, TIMER_IDLE_HIDE_ID, ms, None);
                }
                IdleHideTimerAction::CancelHide => {
                    let _ = KillTimer(self.hwnd, TIMER_IDLE_HIDE_ID);
                }
            }
        }
    }

    fn sync_idle_auto_hide(&mut self) {
        if self.fullscreen_hidden {
            return;
        }
        let was_hidden = self.effective_hidden();
        let keep_visible = self.should_keep_visible_for_idle_hide();
        let action = self.idle_hide.sync_activity(keep_visible);
        self.apply_idle_timer_action(action);
        let next_hidden = self.effective_hidden();
        if was_hidden != next_hidden {
            self.animator.set_fullscreen_hidden(next_hidden);
            self.last_frame = Instant::now();
            self.recompute_layout();
        }
    }

    fn reveal_from_idle(&mut self) {
        let was_hidden = self.effective_hidden();
        let action = self.idle_hide.force_reveal();
        self.apply_idle_timer_action(action);
        let next_hidden = self.effective_hidden();
        if was_hidden != next_hidden {
            self.animator.set_fullscreen_hidden(next_hidden);
            self.last_frame = Instant::now();
            self.recompute_layout();
        }
    }

    fn sync_window_region(&mut self) {
        let fs_hidden =
            self.effective_fullscreen_hidden() && self.animator.hide_progress.position > 0.85;
        let idle_hidden = !self.effective_fullscreen_hidden()
            && !self.has_active_fullscreen_override()
            && self.idle_hide.hidden
            && self.animator.hide_progress.position > 0.85;
        let preview_open = self.expand_mode == DockExpandMode::None
            && self.animator.preview_opacity.position > 0.01;
        let mut rects = compute_dock_region_rects(
            &self.layout,
            self.config.shape_profile,
            fs_hidden,
            idle_hidden,
            preview_open,
            self.scale,
        );
        if let Some(tt) = self.active_tooltip_spec() {
            if let Some(r) = RegionRect::from_logical(tt.rect, 2, 7.0, self.scale) {
                rects.push(r);
            }
        }
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    fn is_tooltip_blocked(&self) -> bool {
        self.expand_mode.is_open()
            || self.center_expand_mode != CenterDockExpandMode::None
            || self.search_open
            || self.external_keep_visible
            || self.preview.visible
            || self.animator.preview_opacity.position > 0.02
            || self.slider_drag != ActiveSliderDrag::None
            || self.active_pin_drag.is_some()
            || self.idle_hide.hidden
            || self.fullscreen_hidden
            || self.context_menu_open
    }

    fn apply_tooltip_timer_action(&self, action: DockTooltipTimerAction) {
        unsafe {
            match action {
                DockTooltipTimerAction::None => {}
                DockTooltipTimerAction::Arm(ms) => {
                    let _ = SetTimer(self.hwnd, TIMER_TOOLTIP_DWELL_ID, ms, None);
                }
                DockTooltipTimerAction::Cancel => {
                    let _ = KillTimer(self.hwnd, TIMER_TOOLTIP_DWELL_ID);
                }
            }
        }
    }

    fn dismiss_tooltip(&mut self) {
        if self.tooltip.dismiss() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TOOLTIP_DWELL_ID);
            }
            self.dirty = true;
            self.sync_window_region();
        }
    }

    fn active_tooltip_spec(&self) -> Option<DockTooltipSpec> {
        if self.is_tooltip_blocked() {
            return None;
        }
        let target = self.tooltip.visible_target()?;
        let text = resting_bar_tooltip_label(target, self.caffeine.active)?;
        let target_rect = dock_tooltip_target_rect(&self.layout, target)?;
        let rect = compute_dock_tooltip_rect(
            target_rect,
            text,
            self.layout.bar_position,
            self.logical_width,
            self.logical_height,
        );
        Some(DockTooltipSpec { text, rect })
    }

    fn sync_click_outside_hook(&mut self) {
        if self.expand_mode.is_open() {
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

        let active_rect = self
            .layout
            .active_expanded_rect(self.expand_mode)
            .unwrap_or_default();
        let (fl, ft, fr, fb) = to_screen(active_rect);
        DOCK_FLY_L.store(fl, Ordering::Relaxed);
        DOCK_FLY_T.store(ft, Ordering::Relaxed);
        DOCK_FLY_R.store(fr, Ordering::Relaxed);
        DOCK_FLY_B.store(fb, Ordering::Relaxed);
        DOCK_TRIG_L.store(fl, Ordering::Relaxed);
        DOCK_TRIG_T.store(ft, Ordering::Relaxed);
        DOCK_TRIG_R.store(fr, Ordering::Relaxed);
        DOCK_TRIG_B.store(fb, Ordering::Relaxed);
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
        let bar_pos = BarPosition::from_config(&self.config);
        let hide_offset_y = self.current_hide_offset_y_dip();
        let preview_anchor =
            if self.preview.visible || self.animator.preview_opacity.position > 0.02 {
                Some(self.animator.preview_x.position)
            } else {
                None
            };
        let has_privacy = self.privacy.mic_active || self.privacy.camera_active;
        let morph = IslandMorphState {
            left_stats_expand: self.animator.left_stats_expand.position,
            left_stats_width: self.animator.left_stats_width.position,
            left_stats_height: self.animator.left_stats_height.position,
            left_stats_radius: self.animator.left_stats_radius.position,
            left_weather_expand: self.animator.left_weather_expand.position,
            left_weather_width: self.animator.left_weather_width.position,
            left_weather_height: self.animator.left_weather_height.position,
            left_weather_radius: self.animator.left_weather_radius.position,
            right_controls_expand: self.animator.right_controls_expand.position,
            right_controls_width: self.animator.right_controls_width.position,
            right_controls_height: self.animator.right_controls_height.position,
            right_controls_radius: self.animator.right_controls_radius.position,
            right_settings_expand: self.animator.right_settings_expand.position,
            right_settings_width: self.animator.right_settings_width.position,
            right_settings_height: self.animator.right_settings_height.position,
            right_settings_radius: self.animator.right_settings_radius.position,
            center_expand: self.animator.center_expand.position,
            center_width: self.animator.center_width.position,
            center_height: self.animator.center_height.position,
            center_radius: self.animator.center_radius.position,
        };

        let mixer_vis = self
            .audio_sessions
            .len()
            .saturating_sub(self.mixer_scroll)
            .min(3);
        let subview_vis = match self.cc_subview {
            ControlCenterSubView::WifiList => self
                .wifi_networks
                .len()
                .saturating_sub(self.subview_scroll)
                .min(6),
            ControlCenterSubView::BluetoothList => self
                .bt_devices
                .len()
                .saturating_sub(self.subview_scroll)
                .min(6),
            ControlCenterSubView::AudioOutputs => self
                .audio_outputs
                .len()
                .saturating_sub(self.subview_scroll)
                .min(6),
            ControlCenterSubView::Main => 0,
        };

        let calendar_show_today = self.calendar_view_year != self.today.year
            || self.calendar_view_month != self.today.month;
        self.layout = compute_dock_layout(
            self.logical_width,
            self.logical_height,
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
            self.config.shape_profile,
            bar_pos,
            self.slots.len(),
            self.separator_idx,
            has_privacy,
            self.live_pill_width_dip,
            preview_anchor,
            self.expand_mode,
            self.center_expand_mode,
            self.cc_subview,
            self.power_confirm,
            mixer_vis,
            subview_vis,
            calendar_show_today,
            morph,
            hide_offset_y,
        );
        self.sync_window_region();
        if self.expand_mode.is_open() {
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
        let Some(ref ctrl) = self.layout.right_controls_panel else {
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
                        self.last_cc_hud_dispatch = Some(now);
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
                        self.last_cc_hud_dispatch = Some(now);
                        self.core.borrow().set_brightness_async(pct);
                    }
                }
            }
            ActiveSliderDrag::AppMixer(row_idx) => {
                let Some(row_lay) = ctrl.mixer_rows.get(row_idx) else {
                    return;
                };
                let sess_idx = self.mixer_scroll + row_idx;
                let Some(sess) = self.audio_sessions.get_mut(sess_idx) else {
                    return;
                };
                let ratio = slider_ratio_from_x(lx, row_lay.slider_track);
                let pct = (ratio * 100.0).round().clamp(0.0, 100.0) as u8;
                let changed = pct != sess.volume_percent || (pct > 0 && sess.is_muted);
                sess.volume_percent = pct;
                if pct > 0 {
                    sess.is_muted = false;
                }
                let sid = sess.session_id.clone();
                if changed || force_dispatch {
                    self.dirty = true;
                    if should_dispatch {
                        self.last_slider_dispatch = now;
                        self.core.borrow().set_app_session_volume_async(sid, pct);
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
                let now_date = local_today();
                if now_date != self.today {
                    if self.calendar_view_year == self.today.year
                        && self.calendar_view_month == self.today.month
                    {
                        self.calendar_view_year = now_date.year;
                        self.calendar_view_month = now_date.month;
                    }
                    self.today = now_date;
                }
                self.dirty = true;
            }
            CORE_EVENT_WEATHER => {
                self.weather = self.core.borrow().weather_snapshot();
                let now_date = local_today();
                if now_date != self.today {
                    if self.calendar_view_year == self.today.year
                        && self.calendar_view_month == self.today.month
                    {
                        self.calendar_view_year = now_date.year;
                        self.calendar_view_month = now_date.month;
                    }
                    self.today = now_date;
                }
                self.dirty = true;
            }
            CORE_EVENT_PRIVACY => {
                self.privacy = self.core.borrow().privacy_snapshot();
                self.sync_morph_targets(false);
                self.recompute_layout();
            }
            CORE_EVENT_CAFFEINE => {
                self.caffeine = self.core.borrow().caffeine_snapshot();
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
                if self.expand_mode == DockExpandMode::RightControls {
                    self.core.borrow().refresh_audio_outputs_async();
                }
                self.dirty = true;
            }
            CORE_EVENT_FULLSCREEN => {
                let fs = self.core.borrow().fullscreen_snapshot();
                let next_hidden = self.config.auto_hide_pill_in_fullscreen && fs.is_fullscreen;
                if self.fullscreen_hidden != next_hidden {
                    self.fullscreen_hidden = next_hidden;
                    if next_hidden {
                        // Cancel pending idle countdown so it cannot latch idle_hide.hidden during fullscreen.
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_IDLE_HIDE_ID);
                        }
                        self.idle_hide.timer_armed = false;
                        self.set_expand_mode(DockExpandMode::None);
                        if self.preview.force_close() {
                            self.animator.set_preview_visible(
                                false,
                                self.preview.anchor_center_x,
                                true,
                            );
                            self.graphics.clear_preview_bitmap();
                        }
                    } else {
                        let act = self.idle_hide.force_reveal();
                        self.apply_idle_timer_action(act);
                        self.reassert_topmost_and_region();
                    }
                    self.animator.set_fullscreen_hidden(self.effective_hidden());
                    self.last_frame = Instant::now();
                    self.recompute_layout();
                    if !next_hidden {
                        self.sync_idle_auto_hide();
                    }
                    self.sync_idle_poll_timer();
                }
            }
            CORE_EVENT_AUDIO_SESSIONS => {
                if !matches!(self.slider_drag, ActiveSliderDrag::AppMixer(_)) {
                    let prev_len = self.audio_sessions.len();
                    self.audio_sessions = self.core.borrow().audio_sessions_snapshot();
                    let max_scroll = self.audio_sessions.len().saturating_sub(3);
                    self.mixer_scroll = self.mixer_scroll.min(max_scroll);
                    if self.expand_mode == DockExpandMode::RightControls
                        && prev_len.clamp(1, 3) != self.audio_sessions.len().clamp(1, 3)
                    {
                        self.sync_morph_targets(false);
                        self.last_frame = Instant::now();
                    }
                    self.recompute_layout();
                }
            }
            CORE_EVENT_NETWORK_RADIO => {
                self.network = self.core.borrow().network_radio_snapshot();
                self.dirty = true;
            }
            CORE_EVENT_MIC_STATUS => {
                self.mic = self.core.borrow().mic_status_snapshot();
                self.dirty = true;
            }
            CORE_EVENT_WIFI_LIST => {
                self.wifi_networks = self.core.borrow().wifi_networks_snapshot();
                let max_scroll = self.wifi_networks.len().saturating_sub(6);
                self.subview_scroll = self.subview_scroll.min(max_scroll);
                self.recompute_layout();
            }
            CORE_EVENT_BT_LIST => {
                self.bt_devices = self.core.borrow().bluetooth_devices_snapshot();
                let max_scroll = self.bt_devices.len().saturating_sub(6);
                self.subview_scroll = self.subview_scroll.min(max_scroll);
                self.recompute_layout();
            }
            CORE_EVENT_AUDIO_OUTPUTS => {
                self.audio_outputs = self.core.borrow().audio_output_devices_snapshot();
                if self.cc_subview == ControlCenterSubView::AudioOutputs {
                    let max_scroll = self.audio_outputs.len().saturating_sub(6);
                    self.subview_scroll = self.subview_scroll.min(max_scroll);
                }
                self.recompute_layout();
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
        let bar_pos = BarPosition::from_config(&self.config);
        let (x, y, w_px, h_px, logical_w) =
            compute_dock_window_bounds(mon_rect, self.scale, bar_pos);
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
        self.last_region_sig.clear();
        self.sync_morph_targets(true);
        self.recompute_layout();
    }

    fn toggle_bar_position_live(&mut self) -> BarPosition {
        let next = BarPosition::from_config(&self.config).toggle();
        next.apply_to_config(&mut self.config);
        self.dismiss_tooltip();
        self.hovered = DockHitTarget::Outside;
        self.pressed = DockHitTarget::Outside;
        self.slider_drag = ActiveSliderDrag::None;
        self.active_pin_drag = None;
        self.pin_drag_candidate = None;
        self.set_expand_mode(DockExpandMode::None);
        if self.preview.force_close() {
            self.animator
                .set_preview_visible(false, self.preview.anchor_center_x, true);
            self.graphics.clear_preview_bitmap();
        }
        self.reposition_and_resize();
        let mon_rect = monitor_rect_for_window(self.hwnd);
        let hide_tb = self.core.borrow().taskbar_settings().hide_taskbar;
        self.core.borrow_mut().save_and_apply_customization(
            &self.config,
            hide_tb,
            mon_rect.into(),
            self.scale,
        );
        next
    }

    fn on_animation_wakeup(&mut self) {
        self.animation_just_woke = true;
        self.last_frame = Instant::now();
    }

    fn step_animation(&mut self) {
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
            today: self.today,
            calendar_view_year: self.calendar_view_year,
            calendar_view_month: self.calendar_view_month,
            privacy: &self.privacy,
            caffeine: self.caffeine,
            slots: &self.slots,
            volume_percent: self.volume_percent,
            volume_muted: self.volume_muted,
            brightness_supported: self.brightness_supported,
            brightness_percent: self.brightness_percent,
            network: &self.network,
            mic: &self.mic,
            audio_sessions: &self.audio_sessions,
            audio_outputs: &self.audio_outputs,
            mixer_scroll: self.mixer_scroll,
            wifi_networks: &self.wifi_networks,
            bt_devices: &self.bt_devices,
            subview_scroll: self.subview_scroll,
            power_confirm: self.power_confirm,
            hovered: self.hovered,
            pressed: self.pressed,
            hover_lift: self.animator.hover_lift.position,
            preview_opacity: self.animator.preview_opacity.position,
            preview_title: &self.preview.target_title,
            preview_minimized: self.preview.is_minimized,
            preview_hwnd: self.preview.target_hwnd,
            search_open: self.search_open,
            idle_indicator_opacity: if !self.fullscreen_hidden && self.idle_hide.hidden {
                ((self.animator.hide_progress.position - 0.55) / 0.45).clamp(0.0, 1.0)
            } else {
                0.0
            },
            pin_drag: self.active_pin_drag.map(|d| {
                (
                    d.from_idx,
                    d.target_idx,
                    (d.current_x - d.start_x).clamp(-160.0, 160.0),
                )
            }),
            tooltip: self.active_tooltip_spec(),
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
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW(BottomDock) failed"));
        }

        let bar_pos = BarPosition::from_config(&config);
        let (mon_rect, initial_scale) = primary_monitor_rect_and_scale();
        let (x, y, w_px, h_px, _logical_w) =
            compute_dock_window_bounds(mon_rect, initial_scale, bar_pos);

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
        let (x, y, w_px, h_px, logical_w) = compute_dock_window_bounds(mon_rect, scale, bar_pos);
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
                c.volume_snapshot(),
                c.brightness_snapshot(),
            )
        };
        let anim_style = config.animation_style;
        let idle_auto_hide_enabled = config.bottom_dock_idle_auto_hide;
        let today = local_today();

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
            last_cc_hud_dispatch: None,
            dirty: true,
            animation_just_woke: false,
            nominal_frame_dt: query_nominal_frame_dt_secs(),
            last_frame: Instant::now(),
            pinned_apps,
            running_apps,
            slots: Vec::new(),
            separator_idx: None,
            stats,
            weather,
            today,
            calendar_view_year: today.year,
            calendar_view_month: today.month,
            privacy,
            caffeine,
            volume_percent: vol,
            volume_muted: muted,
            brightness_supported: bright_ok,
            brightness_percent: bright_val,
            network: QuickControlsState::default(),
            mic: MicrophoneStatus::default(),
            audio_sessions: Vec::new(),
            audio_outputs: Vec::new(),
            mixer_scroll: 0,
            wifi_networks: Vec::new(),
            bt_devices: Vec::new(),
            subview_scroll: 0,
            cc_subview: ControlCenterSubView::Main,
            power_confirm: PendingPowerConfirm::None,
            fullscreen_hidden: false,
            idle_hide: IdleAutoHideState::new(idle_auto_hide_enabled),
            idle_poll_active: false,
            external_keep_visible: false,
            context_menu_open: false,
            live_pill_width_dip: 188.0,
            expand_mode: DockExpandMode::None,
            center_expand_mode: CenterDockExpandMode::None,
            alttab_body_width_dip: 0.0,
            preview: DockHoverPreviewState::default(),
            layout: DockLayout::default(),
            animator: DockAnimator::new(anim_style),
            graphics,
            core,
            last_region_sig: Vec::new(),
            outside_hook: None,
            pending_collapse_top_pill: false,
            pending_open_settings: false,
            pending_toggle_search: false,
            search_open: false,
            pin_drag_candidate: None,
            active_pin_drag: None,
            tooltip: DockTooltipState::default(),
        });

        boxed.sync_morph_targets(true);
        boxed.rebuild_slots_and_icons();
        boxed.sync_idle_auto_hide();
        boxed.sync_idle_poll_timer();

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

    pub fn sync_pill_width(&self, pill_width_dip: f32) -> f32 {
        unsafe {
            let st = &mut *self.state;
            if (st.live_pill_width_dip - pill_width_dip).abs() > 0.25 {
                st.live_pill_width_dip = pill_width_dip;
                st.recompute_layout();
            }
            st.layout.pill_center_x()
        }
    }

    pub fn close_active_flyout(&self) {
        unsafe {
            let st = &mut *self.state;
            if st.expand_mode.is_open() {
                st.set_expand_mode(DockExpandMode::None);
            }
        }
    }

    pub fn set_expand_mode(&self, mode: DockExpandMode) {
        unsafe {
            (*self.state).set_expand_mode(mode);
        }
    }

    pub fn expand_mode(&self) -> DockExpandMode {
        unsafe { (*self.state).expand_mode }
    }

    pub fn should_suppress_hardware_hud(&self) -> bool {
        unsafe {
            let st = &*self.state;
            crate::state_machine::should_suppress_hardware_hud(
                st.expand_mode == DockExpandMode::RightControls,
                st.slider_drag != ActiveSliderDrag::None,
                st.last_cc_hud_dispatch,
                Instant::now(),
            )
        }
    }

    /// Captures live screen-space geometry of Center Apps Dock for floating drawers (`WinSearch` & `Alt+Tab`).
    pub fn center_dock_anchor_snapshot(&self) -> DockCenterAnchorSnapshot {
        unsafe {
            let st = &*self.state;
            let mon_rect = monitor_rect_for_window(st.hwnd);
            let center = st.layout.center_island;
            let cx_client = ((center.x + center.width * 0.5) * st.scale).round() as i32;
            let mut top_pt = POINT {
                x: cx_client,
                y: (center.y * st.scale).round() as i32,
            };
            let mut bot_pt = POINT {
                x: cx_client,
                y: (center.bottom() * st.scale).round() as i32,
            };
            let _ = ClientToScreen(st.hwnd, &mut top_pt);
            let _ = ClientToScreen(st.hwnd, &mut bot_pt);
            let dock_radius_dip = dock_island_radius(st.layout.row_height, st.config.shape_profile);
            DockCenterAnchorSnapshot {
                monitor_rect: mon_rect,
                scale: st.scale,
                dock_center_x_px: top_pt.x,
                dock_top_y_px: top_pt.y,
                dock_bottom_y_px: bot_pt.y,
                dock_w_dip: center.width,
                dock_radius_dip,
                unfold_downward: BarPosition::from_config(&st.config).unfolds_downward(),
                animation_style: st.config.animation_style,
            }
        }
    }

    /// Returns the live `pill_slot` horizontal anchor without altering Center Apps Dock.
    pub fn sync_center_anchor(&self) -> CenterOverlaySyncResult {
        unsafe {
            let st = &*self.state;
            CenterOverlaySyncResult {
                pill_anchor_x_dip: st.layout.pill_center_x(),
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

    pub fn take_pending_open_settings(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_open_settings;
            st.pending_open_settings = false;
            val
        }
    }

    pub fn take_pending_toggle_search(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_toggle_search;
            st.pending_toggle_search = false;
            val
        }
    }

    pub fn set_search_open(&self, open: bool) {
        unsafe {
            let st = &mut *self.state;
            if st.search_open != open {
                st.search_open = open;
                if open {
                    st.dismiss_tooltip();
                } else if st.fullscreen_hidden {
                    st.animator.set_fullscreen_hidden(st.effective_hidden());
                }
                st.dirty = true;
            }
        }
    }

    pub fn set_center_expand_mode(&self, mode: CenterDockExpandMode, alttab_body_w: f32) {
        unsafe {
            (*self.state).set_center_expand_mode(mode, alttab_body_w);
        }
    }

    pub fn center_body_snapshot(&self) -> Option<EmbeddedBodySnapshot> {
        unsafe {
            let st = &*self.state;
            let body = st.layout.center_body_rect?;
            let mut tl = POINT {
                x: (body.x * st.scale).round() as i32,
                y: (body.y * st.scale).round() as i32,
            };
            let _ = ClientToScreen(st.hwnd, &mut tl);
            Some(EmbeddedBodySnapshot {
                screen_x_px: tl.x,
                screen_y_px: tl.y,
                width_dip: body.width,
                height_dip: body.height,
                radius_dip: st.layout.center_radius,
                expand_progress: st.layout.center_expand_progress,
                unfold_downward: st.layout.bar_position.unfolds_downward(),
            })
        }
    }

    pub fn settings_body_snapshot(&self) -> Option<EmbeddedBodySnapshot> {
        unsafe {
            let st = &*self.state;
            if st.expand_mode != DockExpandMode::RightSettings
                && st.layout.right_settings_expand_progress <= 0.02
            {
                return None;
            }
            let rect = st.layout.right_settings_island;
            let mut tl = POINT {
                x: (rect.x * st.scale).round() as i32,
                y: (rect.y * st.scale).round() as i32,
            };
            let _ = ClientToScreen(st.hwnd, &mut tl);
            Some(EmbeddedBodySnapshot {
                screen_x_px: tl.x,
                screen_y_px: tl.y,
                width_dip: rect.width,
                height_dip: rect.height,
                radius_dip: st.layout.right_settings_radius,
                expand_progress: st.layout.right_settings_expand_progress,
                unfold_downward: st.layout.bar_position.unfolds_downward(),
            })
        }
    }

    pub fn sync_external_idle_keep_visible(&self, keep_visible: bool) {
        unsafe {
            let st = &mut *self.state;
            if st.external_keep_visible != keep_visible {
                st.external_keep_visible = keep_visible;
                st.sync_idle_auto_hide();
            } else if keep_visible && st.idle_hide.hidden {
                st.reveal_from_idle();
            }
        }
    }

    pub fn hide_motion_snapshot(&self) -> (f32, bool) {
        unsafe {
            let st = &*self.state;
            let settled_hidden = st.effective_hidden() && st.animator.hide_progress.position > 0.85;
            (st.current_hide_offset_y_dip(), settled_hidden)
        }
    }

    pub fn apply_customization_live(&self, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            let bar_mode_changed =
                st.config.bottom_dock_layout_mode != config.bottom_dock_layout_mode;
            let sizing_changed = st.config.bottom_dock_size != config.bottom_dock_size
                || st.config.bottom_dock_scale_percent != config.bottom_dock_scale_percent;
            let idle_hide_changed =
                st.config.bottom_dock_idle_auto_hide != config.bottom_dock_idle_auto_hide;
            st.config = config.clone();
            st.palette = ThemePalette::resolve(
                st.config.surface_theme,
                st.config.accent_color,
                st.config.border_style,
            );
            st.animator.set_animation_style(st.config.animation_style);
            let fs = st.core.borrow().fullscreen_snapshot();
            let next_fs_hidden = st.config.auto_hide_pill_in_fullscreen && fs.is_fullscreen;
            if st.fullscreen_hidden != next_fs_hidden {
                st.fullscreen_hidden = next_fs_hidden;
                if next_fs_hidden {
                    let _ = KillTimer(st.hwnd, TIMER_IDLE_HIDE_ID);
                    st.idle_hide.timer_armed = false;
                } else {
                    let act = st.idle_hide.force_reveal();
                    st.apply_idle_timer_action(act);
                    st.reassert_topmost_and_region();
                }
                st.animator.set_fullscreen_hidden(st.effective_hidden());
                st.last_frame = Instant::now();
            }
            if idle_hide_changed {
                let act = st.idle_hide.set_enabled(config.bottom_dock_idle_auto_hide);
                st.apply_idle_timer_action(act);
                st.animator.set_fullscreen_hidden(st.effective_hidden());
                st.last_frame = Instant::now();
            }
            if bar_mode_changed {
                st.set_expand_mode(DockExpandMode::None);
                st.reposition_and_resize();
            } else {
                if sizing_changed || idle_hide_changed {
                    let mon_rect = monitor_rect_for_window(st.hwnd);
                    st.core.borrow().sync_work_area_for_layout(
                        &st.config,
                        mon_rect.into(),
                        st.scale,
                    );
                }
                st.sync_morph_targets(false);
                st.recompute_layout();
            }
            st.sync_idle_auto_hide();
            st.sync_idle_poll_timer();
        }
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).animator.is_active() }
    }

    pub fn on_animation_wakeup(&self) {
        unsafe { (*self.state).on_animation_wakeup() };
    }

    pub fn step_animation(&self) {
        unsafe { (*self.state).step_animation() };
    }

    pub fn render_if_dirty(&self) -> bool {
        unsafe { (*self.state).render_if_dirty() }
    }

    pub fn apply_theme_live(&self, theme: SurfaceThemePreset) {
        unsafe { (*self.state).apply_theme_live(theme) };
    }

    pub fn toggle_bar_position_live(&self) -> BarPosition {
        unsafe { (*self.state).toggle_bar_position_live() }
    }
}

impl Drop for BottomDockHost {
    fn drop(&mut self) {
        unsafe {
            for id in [
                TIMER_PREVIEW_OPEN_ID,
                TIMER_PREVIEW_CLOSE_ID,
                TIMER_MIXER_POLL_ID,
                TIMER_IDLE_HIDE_ID,
                TIMER_IDLE_POLL_ID,
                TIMER_TOOLTIP_DWELL_ID,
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
            if state.effective_fullscreen_hidden() && state.animator.hide_progress.position > 0.85 {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let (sx, sy) = decode_lparam_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            if !ScreenToClient(hwnd, &mut pt).as_bool() {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let lx = pt.x as f32 / state.scale;
            let ly = pt.y as f32 / state.scale;
            if !state.has_active_fullscreen_override()
                && state.idle_hide.hidden
                && state.animator.hide_progress.position > 0.85
            {
                return if state.layout.idle_reveal_strip.contains(lx, ly) {
                    LRESULT(HTCLIENT as isize)
                } else {
                    LRESULT(HTTRANSPARENT as isize)
                };
            }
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
                DockHitTarget::LeftCpuRamHit
                    | DockHitTarget::LeftWeatherHit
                    | DockHitTarget::LeftCaffeineHit
                    | DockHitTarget::WinSearchButton
                    | DockHitTarget::AppSlot(_)
                    | DockHitTarget::RightVolumeHit
                    | DockHitTarget::RightBrightnessHit
                    | DockHitTarget::RightStatusHit
                    | DockHitTarget::OpenSettings
                    | DockHitTarget::PreviewCardBody
                    | DockHitTarget::PreviewCloseButton
                    | DockHitTarget::PanelCollapseButton
                    | DockHitTarget::LeftTabSystem
                    | DockHitTarget::LeftTabWeather
                    | DockHitTarget::LeftSystemCaffeineButton
                    | DockHitTarget::LeftSystemTaskManagerButton
                    | DockHitTarget::LeftWeatherRefreshButton
                    | DockHitTarget::CalendarPrevMonth
                    | DockHitTarget::CalendarNextMonth
                    | DockHitTarget::CalendarToday
                    | DockHitTarget::RightControlsMuteButton
                    | DockHitTarget::RightControlsVolumeSlider
                    | DockHitTarget::RightControlsBrightnessSlider
                    | DockHitTarget::CcAudioOutputChip
                    | DockHitTarget::CcWifiToggle
                    | DockHitTarget::CcWifiExpand
                    | DockHitTarget::CcBtToggle
                    | DockHitTarget::CcBtExpand
                    | DockHitTarget::CcMicToggle
                    | DockHitTarget::CcSettingsButton
                    | DockHitTarget::CcAppMute(_)
                    | DockHitTarget::CcAppSlider(_)
                    | DockHitTarget::CcPowerLock
                    | DockHitTarget::CcPowerSleep
                    | DockHitTarget::CcPowerRestart
                    | DockHitTarget::CcPowerShutdown
                    | DockHitTarget::CcPowerConfirmYes
                    | DockHitTarget::CcPowerConfirmCancel
                    | DockHitTarget::CcSubViewBack
                    | DockHitTarget::CcSubViewScan
                    | DockHitTarget::CcSubViewRow(_)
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

            if state.idle_hide.hidden && !state.fullscreen_hidden {
                state.hovered = DockHitTarget::IdleEdgeReveal;
                if state.idle_hide.poll_reveal_dwell(true, Instant::now()) {
                    state
                        .animator
                        .set_fullscreen_hidden(state.effective_hidden());
                    state.last_frame = Instant::now();
                    state.recompute_layout();
                }
                return LRESULT(0);
            }
            state.sync_idle_auto_hide();

            if state.slider_drag != ActiveSliderDrag::None {
                state.handle_slider_value_at_x(lx, false);
                return LRESULT(0);
            }

            if let Some((from_idx, start_x)) = state.pin_drag_candidate {
                if state.active_pin_drag.is_none() && (lx - start_x).abs() > PIN_DRAG_THRESHOLD_DIP
                {
                    let _ = SetCapture(hwnd);
                    if state.preview.force_close() {
                        state.animator.set_preview_visible(
                            false,
                            state.preview.anchor_center_x,
                            true,
                        );
                        state.graphics.clear_preview_bitmap();
                    }
                    state.active_pin_drag = Some(ActivePinDrag {
                        from_idx,
                        target_idx: from_idx,
                        start_x,
                        current_x: lx,
                    });
                    state.dismiss_tooltip();
                }
            }
            if let Some(ref mut drag) = state.active_pin_drag {
                let pinned_count = state.pinned_apps.len().min(state.layout.app_slots.len());
                drag.current_x = lx;
                if pinned_count > 0 {
                    let mut best_idx = 0usize;
                    let mut best_dist = f32::MAX;
                    for (i, r) in state.layout.app_slots.iter().take(pinned_count).enumerate() {
                        let dist = (lx - (r.x + r.width * 0.5)).abs();
                        if dist < best_dist {
                            best_dist = dist;
                            best_idx = i;
                        }
                    }
                    drag.target_idx = best_idx;
                }
                state.dirty = true;
                return LRESULT(0);
            }

            let next_hit = hit_test_dock_point(&state.layout, lx, ly);
            if next_hit != state.hovered {
                state.hovered = next_hit;
                let over_slot = matches!(next_hit, DockHitTarget::AppSlot(_));
                state.animator.set_hover_slot_active(over_slot);
                state.last_frame = Instant::now();
                state.dirty = true;

                let blocked = state.is_tooltip_blocked();
                let had_tooltip = state.tooltip.visible_target().is_some();
                let tt_action = state.tooltip.on_hover_changed(next_hit, blocked);
                state.apply_tooltip_timer_action(tt_action);
                if had_tooltip && state.tooltip.visible_target().is_none() {
                    state.sync_window_region();
                }

                if !state.expand_mode.is_open() {
                    match resolve_dock_hover_action(next_hit) {
                        DockHoverAction::InspectAppSlot(idx) => {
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
                        DockHoverAction::KeepPreviewOpen => {
                            state.apply_preview_action(PreviewTimerAction::CancelAll);
                        }
                        DockHoverAction::ClosePreview => {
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
            state.dismiss_tooltip();
            let action = state.preview.on_hover_non_running_or_outside();
            state.apply_preview_action(action);
            state.sync_idle_auto_hide();
            state.dirty = true;
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            state.dismiss_tooltip();
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.idle_hide.hidden && !state.fullscreen_hidden {
                state.hovered = DockHitTarget::IdleEdgeReveal;
                state.reveal_from_idle();
                return LRESULT(0);
            }
            state.sync_idle_auto_hide();
            let target = hit_test_dock_point(&state.layout, lx, ly);

            if target == DockHitTarget::RightControlsVolumeSlider {
                state.slider_drag = ActiveSliderDrag::Volume;
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }
            if target == DockHitTarget::RightControlsBrightnessSlider && state.brightness_supported
            {
                state.slider_drag = ActiveSliderDrag::Brightness;
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }
            if let DockHitTarget::CcAppSlider(row_idx) = target {
                state.slider_drag = ActiveSliderDrag::AppMixer(row_idx);
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }

            if let DockHitTarget::AppSlot(idx) = target {
                if state.slots.get(idx).is_some_and(|s| s.is_pinned) {
                    state.pin_drag_candidate = Some((idx, lx));
                }
            }
            state.pressed = target;
            state.dirty = true;
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.idle_hide.hidden && !state.fullscreen_hidden {
                state.hovered = DockHitTarget::IdleEdgeReveal;
                state.reveal_from_idle();
                return LRESULT(0);
            }
            state.sync_idle_auto_hide();

            if state.slider_drag != ActiveSliderDrag::None {
                let was_hud_slider = matches!(
                    state.slider_drag,
                    ActiveSliderDrag::Volume | ActiveSliderDrag::Brightness
                );
                state.handle_slider_value_at_x(lx, true);
                if was_hud_slider {
                    state.last_cc_hud_dispatch = Some(Instant::now());
                }
                state.slider_drag = ActiveSliderDrag::None;
                state.pressed = DockHitTarget::Outside;
                let _ = ReleaseCapture();
                state.dirty = true;
                return LRESULT(0);
            }

            state.pin_drag_candidate = None;
            if let Some(drag) = state.active_pin_drag.take() {
                state.pressed = DockHitTarget::Outside;
                let _ = ReleaseCapture();
                if state.core.borrow().reorder_pinned_apps(
                    &mut state.pinned_apps,
                    drag.from_idx,
                    drag.target_idx,
                ) {
                    state.rebuild_slots_and_icons();
                } else {
                    state.dirty = true;
                }
                return LRESULT(0);
            }

            let target = hit_test_dock_point(&state.layout, lx, ly);
            let pressed = state.pressed;
            state.pressed = DockHitTarget::Outside;
            state.dirty = true;
            if target == pressed {
                match target {
                    DockHitTarget::PanelCollapseButton => {
                        state.set_expand_mode(DockExpandMode::None);
                    }
                    DockHitTarget::LeftTabSystem => {
                        state.set_expand_mode(DockExpandMode::LeftSystem);
                    }
                    DockHitTarget::LeftTabWeather => {
                        state.set_expand_mode(DockExpandMode::LeftWeather);
                    }
                    DockHitTarget::LeftCpuRamHit => {
                        let next = state.expand_mode.toggle(DockExpandMode::LeftSystem);
                        state.set_expand_mode(next);
                    }
                    DockHitTarget::LeftWeatherHit => {
                        let next = state.expand_mode.toggle(DockExpandMode::LeftWeather);
                        state.set_expand_mode(next);
                    }
                    DockHitTarget::LeftCaffeineHit | DockHitTarget::LeftSystemCaffeineButton => {
                        state.caffeine = state.core.borrow().toggle_caffeine();
                        state.dirty = true;
                    }
                    DockHitTarget::LeftSystemTaskManagerButton => {
                        state.core.borrow().launch_task_manager();
                        state.set_expand_mode(DockExpandMode::None);
                    }
                    DockHitTarget::LeftWeatherRefreshButton => {
                        state.core.borrow().refresh_weather_async();
                    }
                    DockHitTarget::CalendarPrevMonth => {
                        let (y, m) = step_calendar_month(
                            state.calendar_view_year,
                            state.calendar_view_month,
                            -1,
                        );
                        state.calendar_view_year = y;
                        state.calendar_view_month = m;
                        state.recompute_layout();
                    }
                    DockHitTarget::CalendarNextMonth => {
                        let (y, m) = step_calendar_month(
                            state.calendar_view_year,
                            state.calendar_view_month,
                            1,
                        );
                        state.calendar_view_year = y;
                        state.calendar_view_month = m;
                        state.recompute_layout();
                    }
                    DockHitTarget::CalendarToday => {
                        let now_date = local_today();
                        state.today = now_date;
                        state.calendar_view_year = now_date.year;
                        state.calendar_view_month = now_date.month;
                        state.recompute_layout();
                    }
                    DockHitTarget::RightVolumeHit
                    | DockHitTarget::RightBrightnessHit
                    | DockHitTarget::RightStatusHit => {
                        let next = state.expand_mode.toggle(DockExpandMode::RightControls);
                        state.set_expand_mode(next);
                    }
                    DockHitTarget::RightControlsMuteButton => {
                        state.last_cc_hud_dispatch = Some(Instant::now());
                        state.core.borrow().toggle_master_mute_async();
                    }
                    DockHitTarget::CcAudioOutputChip => {
                        state.cc_subview = ControlCenterSubView::AudioOutputs;
                        state.subview_scroll = 0;
                        state.core.borrow().refresh_audio_outputs_async();
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcWifiToggle => {
                        state.core.borrow().toggle_wifi_radio_async();
                    }
                    DockHitTarget::CcWifiExpand => {
                        state.cc_subview = ControlCenterSubView::WifiList;
                        state.subview_scroll = 0;
                        state.core.borrow().refresh_wifi_list_async(false);
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcBtToggle => {
                        state.core.borrow().toggle_bluetooth_radio_async();
                    }
                    DockHitTarget::CcBtExpand => {
                        state.cc_subview = ControlCenterSubView::BluetoothList;
                        state.subview_scroll = 0;
                        state.core.borrow().refresh_bt_list_async();
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcMicToggle => {
                        state.core.borrow().toggle_microphone_mute_async();
                    }
                    DockHitTarget::CcSettingsButton | DockHitTarget::OpenSettings => {
                        state.pending_open_settings = true;
                    }
                    DockHitTarget::CcAppMute(row_idx) => {
                        if let Some(sess) =
                            state.audio_sessions.get_mut(state.mixer_scroll + row_idx)
                        {
                            let next_muted = !sess.is_muted;
                            sess.is_muted = next_muted;
                            let sid = sess.session_id.clone();
                            state
                                .core
                                .borrow()
                                .set_app_session_mute_async(sid, next_muted);
                            state.dirty = true;
                        }
                    }
                    DockHitTarget::CcPowerLock => {
                        state.set_expand_mode(DockExpandMode::None);
                        state
                            .core
                            .borrow()
                            .execute_power_action_async(PowerAction::Lock);
                    }
                    DockHitTarget::CcPowerSleep => {
                        state.set_expand_mode(DockExpandMode::None);
                        state
                            .core
                            .borrow()
                            .execute_power_action_async(PowerAction::Sleep);
                    }
                    DockHitTarget::CcPowerRestart => {
                        state.power_confirm = PendingPowerConfirm::Restart;
                        state.recompute_layout();
                    }
                    DockHitTarget::CcPowerShutdown => {
                        state.power_confirm = PendingPowerConfirm::Shutdown;
                        state.recompute_layout();
                    }
                    DockHitTarget::CcPowerConfirmYes => {
                        let act = match state.power_confirm {
                            PendingPowerConfirm::Restart => Some(PowerAction::Restart),
                            PendingPowerConfirm::Shutdown => Some(PowerAction::Shutdown),
                            PendingPowerConfirm::None => None,
                        };
                        state.power_confirm = PendingPowerConfirm::None;
                        state.set_expand_mode(DockExpandMode::None);
                        if let Some(a) = act {
                            state.core.borrow().execute_power_action_async(a);
                        }
                    }
                    DockHitTarget::CcPowerConfirmCancel => {
                        state.power_confirm = PendingPowerConfirm::None;
                        state.recompute_layout();
                    }
                    DockHitTarget::CcSubViewBack => {
                        state.cc_subview = ControlCenterSubView::Main;
                        state.subview_scroll = 0;
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcSubViewScan => {
                        if state.cc_subview == ControlCenterSubView::WifiList {
                            state.core.borrow().refresh_wifi_list_async(true);
                        } else if state.cc_subview == ControlCenterSubView::BluetoothList {
                            state.core.borrow().refresh_bt_list_async();
                        } else if state.cc_subview == ControlCenterSubView::AudioOutputs {
                            state.core.borrow().refresh_audio_outputs_async();
                        }
                    }
                    DockHitTarget::CcSubViewRow(idx) => {
                        if state.cc_subview == ControlCenterSubView::WifiList {
                            if let Some(net) = state.wifi_networks.get(state.subview_scroll + idx) {
                                if net.is_connected {
                                    state.core.borrow().disconnect_wifi_async();
                                } else {
                                    state.core.borrow().connect_wifi_async(net.ssid.clone());
                                }
                            }
                        } else if state.cc_subview == ControlCenterSubView::AudioOutputs {
                            let target_id = state
                                .audio_outputs
                                .get(state.subview_scroll + idx)
                                .map(|d| d.id.clone());
                            if let Some(id) = target_id {
                                for dev in &mut state.audio_outputs {
                                    dev.is_default = dev.id == id;
                                }
                                state.core.borrow().set_default_audio_output_async(id);
                                state.dirty = true;
                            }
                        }
                    }
                    DockHitTarget::WinSearchButton => {
                        state.set_expand_mode(DockExpandMode::None);
                        state.pending_toggle_search = true;
                    }
                    DockHitTarget::AppSlot(idx) => {
                        state.set_expand_mode(DockExpandMode::None);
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
            if state.slider_drag != ActiveSliderDrag::None
                || state.active_pin_drag.is_some()
                || state.pin_drag_candidate.is_some()
            {
                state.slider_drag = ActiveSliderDrag::None;
                state.active_pin_drag = None;
                state.pin_drag_candidate = None;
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
                    let mut pt = POINT { x: cx, y: cy };
                    let _ = ClientToScreen(hwnd, &mut pt);
                    if let Ok(hmenu) = CreatePopupMenu() {
                        if slot.is_pinned {
                            let left_flags = if idx == 0 {
                                MF_STRING | MF_GRAYED
                            } else {
                                MF_STRING
                            };
                            let right_flags = if idx + 1 >= state.pinned_apps.len() {
                                MF_STRING | MF_GRAYED
                            } else {
                                MF_STRING
                            };
                            let _ =
                                AppendMenuW(hmenu, left_flags, MENU_CMD_MOVE_LEFT, w!("Move Left"));
                            let _ = AppendMenuW(
                                hmenu,
                                right_flags,
                                MENU_CMD_MOVE_RIGHT,
                                w!("Move Right"),
                            );
                            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                            let _ = AppendMenuW(
                                hmenu,
                                MF_STRING,
                                MENU_CMD_TOGGLE_PIN,
                                w!("Unpin from Dock"),
                            );
                        } else {
                            let _ = AppendMenuW(
                                hmenu,
                                MF_STRING,
                                MENU_CMD_TOGGLE_PIN,
                                w!("Pin to Dock"),
                            );
                        }
                        if slot.primary_hwnd.is_some() {
                            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                            let _ = AppendMenuW(
                                hmenu,
                                MF_STRING,
                                MENU_CMD_CLOSE_WINDOW,
                                w!("Close Window"),
                            );
                        }
                        let _ = SetForegroundWindow(hwnd);
                        state.context_menu_open = true;
                        state.sync_idle_auto_hide();
                        let cmd = TrackPopupMenu(
                            hmenu,
                            TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            None,
                        );
                        state.context_menu_open = false;
                        state.sync_idle_auto_hide();
                        let _ = DestroyMenu(hmenu);
                        match cmd.0 as usize {
                            MENU_CMD_MOVE_LEFT if idx > 0 => {
                                if state.core.borrow().reorder_pinned_apps(
                                    &mut state.pinned_apps,
                                    idx,
                                    idx - 1,
                                ) {
                                    state.rebuild_slots_and_icons();
                                }
                            }
                            MENU_CMD_MOVE_RIGHT if idx + 1 < state.pinned_apps.len() => {
                                if state.core.borrow().reorder_pinned_apps(
                                    &mut state.pinned_apps,
                                    idx,
                                    idx + 1,
                                ) {
                                    state.rebuild_slots_and_icons();
                                }
                            }
                            MENU_CMD_TOGGLE_PIN => {
                                state.core.borrow().toggle_pin_app(
                                    &mut state.pinned_apps,
                                    &slot.app_key,
                                    &slot.name,
                                    slot.launch_path.as_deref(),
                                );
                                state.rebuild_slots_and_icons();
                            }
                            MENU_CMD_CLOSE_WINDOW => {
                                if let Some(target_hwnd) = slot.primary_hwnd {
                                    state.core.borrow().close_window(target_hwnd);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            if matches!(
                state.hovered,
                DockHitTarget::RightVolumeHit | DockHitTarget::RightControlsVolumeSlider
            ) {
                if state.expand_mode == DockExpandMode::RightControls
                    || state.hovered == DockHitTarget::RightControlsVolumeSlider
                {
                    state.last_cc_hud_dispatch = Some(Instant::now());
                }
                let step = if delta > 0 { 2 } else { -2 };
                state.core.borrow().adjust_master_volume_delta_async(step);
            } else if matches!(
                state.hovered,
                DockHitTarget::RightBrightnessHit | DockHitTarget::RightControlsBrightnessSlider
            ) {
                if state.expand_mode == DockExpandMode::RightControls
                    || state.hovered == DockHitTarget::RightControlsBrightnessSlider
                {
                    state.last_cc_hud_dispatch = Some(Instant::now());
                }
                let step = if delta > 0 { 5 } else { -5 };
                state.core.borrow().adjust_brightness_delta_async(step);
            } else if state.expand_mode == DockExpandMode::RightControls {
                if state.cc_subview == ControlCenterSubView::Main && state.audio_sessions.len() > 3
                {
                    let max_s = state.audio_sessions.len().saturating_sub(3);
                    if delta < 0 {
                        state.mixer_scroll = (state.mixer_scroll + 1).min(max_s);
                    } else {
                        state.mixer_scroll = state.mixer_scroll.saturating_sub(1);
                    }
                    state.recompute_layout();
                } else if state.cc_subview != ControlCenterSubView::Main {
                    let total = match state.cc_subview {
                        ControlCenterSubView::WifiList => state.wifi_networks.len(),
                        ControlCenterSubView::BluetoothList => state.bt_devices.len(),
                        ControlCenterSubView::AudioOutputs => state.audio_outputs.len(),
                        ControlCenterSubView::Main => 0,
                    };
                    let max_s = total.saturating_sub(6);
                    if delta < 0 {
                        state.subview_scroll = (state.subview_scroll + 1).min(max_s);
                    } else {
                        state.subview_scroll = state.subview_scroll.saturating_sub(1);
                    }
                    state.recompute_layout();
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && state.expand_mode.is_open() {
                state.set_expand_mode(DockExpandMode::None);
            }
            LRESULT(0)
        }
        WM_APP_DOCK_CLICK_OUTSIDE => {
            if state.expand_mode.is_open() {
                state.set_expand_mode(DockExpandMode::None);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_MIXER_POLL_ID => {
                    if state.expand_mode == DockExpandMode::RightControls
                        && state.cc_subview == ControlCenterSubView::Main
                    {
                        state.core.borrow().refresh_audio_sessions_async();
                    } else {
                        let _ = KillTimer(hwnd, TIMER_MIXER_POLL_ID);
                    }
                }
                TIMER_PREVIEW_OPEN_ID => {
                    let _ = KillTimer(hwnd, TIMER_PREVIEW_OPEN_ID);
                    if !state.expand_mode.is_open() {
                        if let Some(target_hwnd) = state.preview.on_open_timer_fired() {
                            state.dismiss_tooltip();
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
                TIMER_IDLE_HIDE_ID => {
                    let _ = KillTimer(hwnd, TIMER_IDLE_HIDE_ID);
                    if state.fullscreen_hidden {
                        state.idle_hide.timer_armed = false;
                        return LRESULT(0);
                    }
                    let keep_visible = state.should_keep_visible_for_idle_hide();
                    if apply_idle_hide_timer_tick(
                        &mut state.idle_hide,
                        state.fullscreen_hidden,
                        keep_visible,
                    ) {
                        state
                            .animator
                            .set_fullscreen_hidden(state.effective_hidden());
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                }
                TIMER_IDLE_POLL_ID => {
                    if !state.idle_hide.enabled || state.fullscreen_hidden {
                        state.sync_idle_poll_timer();
                    } else if state.idle_hide.hidden {
                        let in_strip = state.is_cursor_in_idle_reveal_strip();
                        if state.idle_hide.poll_reveal_dwell(in_strip, Instant::now()) {
                            state
                                .animator
                                .set_fullscreen_hidden(state.effective_hidden());
                            state.last_frame = Instant::now();
                            state.recompute_layout();
                        }
                    } else {
                        state.sync_idle_auto_hide();
                    }
                }
                TIMER_TOOLTIP_DWELL_ID => {
                    let _ = KillTimer(hwnd, TIMER_TOOLTIP_DWELL_ID);
                    let blocked = state.is_tooltip_blocked();
                    if state.tooltip.on_timer_fired(blocked) {
                        state.dirty = true;
                        state.sync_window_region();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock_layout::dock_target_island_metrics;
    use crate::dock_state::dock_island_gap;
    use crate::layout::compute_morph_pill_rect;
    use crate::window::compute_pill_window_bounds;
    use limzshell_core::models::{ShellAnimationStyle, ShellShapeProfile, ShellSizePreset};

    #[test]
    fn winsearch_hover_closes_preview_without_toggling_search() {
        assert_eq!(
            resolve_dock_hover_action(DockHitTarget::WinSearchButton),
            DockHoverAction::ClosePreview
        );
        assert_eq!(
            resolve_dock_hover_action(DockHitTarget::AppSlot(2)),
            DockHoverAction::InspectAppSlot(2)
        );
        assert_eq!(
            resolve_dock_hover_action(DockHitTarget::PreviewCardBody),
            DockHoverAction::KeepPreviewOpen
        );
        assert_eq!(
            resolve_dock_hover_action(DockHitTarget::PreviewCloseButton),
            DockHoverAction::KeepPreviewOpen
        );
    }

    #[test]
    fn fullscreen_override_bypasses_hidden_for_search_alttab_and_settings_and_restores_on_close() {
        // Without override in fullscreen, both effective flags stay hidden.
        assert!(effective_fullscreen_hidden_for(
            true,
            CenterDockExpandMode::None,
            false,
            DockExpandMode::None,
        ));
        assert!(effective_hidden_for(
            true,
            true,
            CenterDockExpandMode::None,
            false,
            DockExpandMode::None,
        ));

        // WinSearch active overrides fullscreen + idle hide.
        assert!(!effective_fullscreen_hidden_for(
            true,
            CenterDockExpandMode::WinSearch,
            true,
            DockExpandMode::None,
        ));
        assert!(!effective_hidden_for(
            true,
            true,
            CenterDockExpandMode::WinSearch,
            true,
            DockExpandMode::None,
        ));

        // AltTab active overrides fullscreen + idle hide.
        assert!(!effective_fullscreen_hidden_for(
            true,
            CenterDockExpandMode::AltTab,
            false,
            DockExpandMode::None,
        ));
        assert!(!effective_hidden_for(
            true,
            true,
            CenterDockExpandMode::AltTab,
            false,
            DockExpandMode::None,
        ));

        // Embedded RightSettings active overrides fullscreen + idle hide.
        assert!(!effective_fullscreen_hidden_for(
            true,
            CenterDockExpandMode::None,
            false,
            DockExpandMode::RightSettings,
        ));
        assert!(!effective_hidden_for(
            true,
            true,
            CenterDockExpandMode::None,
            false,
            DockExpandMode::RightSettings,
        ));

        // Closing back to None in fullscreen restores hidden state.
        assert!(effective_fullscreen_hidden_for(
            true,
            CenterDockExpandMode::None,
            false,
            DockExpandMode::None,
        ));
        assert!(effective_hidden_for(
            true,
            false,
            CenterDockExpandMode::None,
            false,
            DockExpandMode::None,
        ));
    }

    #[test]
    fn idle_hide_timer_guard_ignores_fire_during_fullscreen() {
        let mut idle = IdleAutoHideState::new(true);
        assert_eq!(
            idle.sync_activity(false),
            IdleHideTimerAction::ArmHide(crate::dock_state::IDLE_AUTO_HIDE_DELAY_MS)
        );
        // Timer firing while fullscreen must not latch idle_hide.hidden = true.
        assert!(!apply_idle_hide_timer_tick(&mut idle, true, false));
        assert!(!idle.hidden);

        // Outside fullscreen, firing the timer hides as expected.
        assert!(apply_idle_hide_timer_tick(&mut idle, false, false));
        assert!(idle.hidden);
    }

    #[test]
    fn bottom_position_aligns_all_four_islands_within_1px_and_keeps_hrgn_in_bounds() {
        let mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        for scale in [1.0_f32, 1.25, 1.5, 1.75] {
            let (dock_x, dock_y, dock_w_px, dock_h_px, logical_w) =
                compute_dock_window_bounds(mon, scale, BarPosition::Bottom);
            let logical_h = (dock_h_px as f32) / scale;
            assert_eq!(dock_x, mon.left);
            assert!(dock_y >= mon.top);
            assert_eq!(dock_y + dock_h_px as i32, mon.bottom);

            let resting_h = dock_resting_height(ShellSizePreset::Default, 100);
            let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
                DockExpandMode::None,
                ControlCenterSubView::Main,
                0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                false,
                logical_w,
                logical_h,
            );
            let layout = compute_dock_layout(
                logical_w,
                logical_h,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                BarPosition::Bottom,
                6,
                Some(3),
                false,
                188.0,
                None,
                DockExpandMode::None,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                IslandMorphState {
                    left_stats_expand: 0.0,
                    left_stats_width: sw,
                    left_stats_height: sh,
                    left_stats_radius: sr,
                    left_weather_expand: 0.0,
                    left_weather_width: ww,
                    left_weather_height: wh,
                    left_weather_radius: wr,
                    right_controls_expand: 0.0,
                    right_controls_width: rw,
                    right_controls_height: rh,
                    right_controls_radius: rr,
                    ..Default::default()
                },
                0.0,
            );

            let (_, pill_y, _, pill_h_px) = compute_pill_window_bounds(
                mon,
                Some(layout.pill_center_x()),
                scale,
                BarPosition::Bottom,
            );
            assert_eq!(pill_y + pill_h_px as i32, mon.bottom);

            let pill_rect = compute_morph_pill_rect(
                crate::state_machine::TOP_PILL_CANVAS_WIDTH,
                188.0,
                resting_h,
                BarPosition::Bottom,
            );

            let expected_bottom_px = mon.bottom as f32 - BOTTOM_DOCK_FLOATING_MARGIN_Y * scale;
            let expected_top_px = expected_bottom_px - resting_h * scale;

            let stats_top_px = dock_y as f32 + layout.left_stats_island.y * scale;
            let stats_bot_px = dock_y as f32 + layout.left_stats_island.bottom() * scale;
            let weather_top_px = dock_y as f32 + layout.left_weather_island.y * scale;
            let weather_bot_px = dock_y as f32 + layout.left_weather_island.bottom() * scale;
            let center_top_px = dock_y as f32 + layout.center_island.y * scale;
            let center_bot_px = dock_y as f32 + layout.center_island.bottom() * scale;
            let controls_top_px = dock_y as f32 + layout.right_controls_island.y * scale;
            let controls_bot_px = dock_y as f32 + layout.right_controls_island.bottom() * scale;
            let settings_top_px = dock_y as f32 + layout.right_settings_island.y * scale;
            let settings_bot_px = dock_y as f32 + layout.right_settings_island.bottom() * scale;
            let pill_top_px = pill_y as f32 + pill_rect.y * scale;
            let pill_bot_px = pill_y as f32 + pill_rect.bottom() * scale;

            for (name, top, bot) in [
                ("LeftStats", stats_top_px, stats_bot_px),
                ("LeftWeather", weather_top_px, weather_bot_px),
                ("TopPillHost", pill_top_px, pill_bot_px),
                ("CenterAppsDock", center_top_px, center_bot_px),
                ("RightControls", controls_top_px, controls_bot_px),
                ("RightSettings", settings_top_px, settings_bot_px),
            ] {
                assert!(
                    (top - expected_top_px).abs() <= 1.0,
                    "{name} top misaligned at scale {scale}: got {top}, expected {expected_top_px}"
                );
                assert!(
                    (bot - expected_bottom_px).abs() <= 1.0,
                    "{name} bottom misaligned at scale {scale}: got {bot}, expected {expected_bottom_px}"
                );
                assert!(top >= mon.top as f32 && bot <= mon.bottom as f32);
            }

            let rects = compute_dock_region_rects(
                &layout,
                ShellShapeProfile::Pill,
                false,
                false,
                false,
                scale,
            );
            assert_eq!(rects.len(), 5);
            for r in &rects {
                assert!(r.left >= 0 && r.top >= 0, "negative HRGN rect: {r:?}");
                assert!(
                    r.right <= dock_w_px as i32 && r.bottom <= dock_h_px as i32,
                    "HRGN rect exceeds HWND bounds ({dock_w_px}x{dock_h_px}): {r:?}"
                );
            }
        }
    }

    #[test]
    fn top_bottom_top_cycle_and_left_right_expand_keeps_pill_and_center_in_lockstep() {
        let mut config = ShellCustomizationConfig::default();
        BarPosition::Top.apply_to_config(&mut config);
        assert_eq!(BarPosition::from_config(&config), BarPosition::Top);
        BarPosition::Bottom.apply_to_config(&mut config);
        assert_eq!(BarPosition::from_config(&config), BarPosition::Bottom);
        BarPosition::Top.apply_to_config(&mut config);
        assert_eq!(BarPosition::from_config(&config), BarPosition::Top);

        let gap = dock_island_gap(ShellSizePreset::Default);
        let mut anim = DockAnimator::new(ShellAnimationStyle::Smooth);
        let ((rest_sw, rest_sh, rest_sr), (rest_ww, rest_wh, rest_wr), (rest_rw, rest_rh, rest_rr)) =
            dock_target_island_metrics(
                DockExpandMode::None,
                ControlCenterSubView::Main,
                0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                false,
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
            );
        anim.sync_left_stats_morph(false, rest_sw, rest_sh, rest_sr, true);
        anim.sync_left_weather_morph(false, rest_ww, rest_wh, rest_wr, true);
        anim.sync_right_controls_morph(false, rest_rw, rest_rh, rest_rr, true);
        assert!(!anim.is_active());

        for mode in [
            DockExpandMode::LeftSystem,
            DockExpandMode::LeftWeather,
            DockExpandMode::RightControls,
        ] {
            let ((tsw, tsh, tsr), (tww, twh, twr), (trw, trh, trr)) = dock_target_island_metrics(
                mode,
                ControlCenterSubView::Main,
                2,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                false,
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
            );
            anim.sync_left_stats_morph(mode == DockExpandMode::LeftSystem, tsw, tsh, tsr, false);
            anim.sync_left_weather_morph(mode == DockExpandMode::LeftWeather, tww, twh, twr, false);
            anim.sync_right_controls_morph(
                mode == DockExpandMode::RightControls,
                trw,
                trh,
                trr,
                false,
            );
            assert!(
                anim.is_active(),
                "animator must activate when expanding {mode:?}"
            );

            let mut max_region_h = 0i32;
            for _ in 0..180 {
                anim.step(1.0 / 120.0, false);
                let morph = IslandMorphState {
                    left_stats_expand: anim.left_stats_expand.position,
                    left_stats_width: anim.left_stats_width.position,
                    left_stats_height: anim.left_stats_height.position,
                    left_stats_radius: anim.left_stats_radius.position,
                    left_weather_expand: anim.left_weather_expand.position,
                    left_weather_width: anim.left_weather_width.position,
                    left_weather_height: anim.left_weather_height.position,
                    left_weather_radius: anim.left_weather_radius.position,
                    right_controls_expand: anim.right_controls_expand.position,
                    right_controls_width: anim.right_controls_width.position,
                    right_controls_height: anim.right_controls_height.position,
                    right_controls_radius: anim.right_controls_radius.position,
                    ..Default::default()
                };
                let lay = compute_dock_layout(
                    1920.0,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                    ShellSizePreset::Default,
                    100,
                    ShellShapeProfile::Pill,
                    BarPosition::Top,
                    6,
                    None,
                    false,
                    188.0,
                    None,
                    mode,
                    CenterDockExpandMode::None,
                    ControlCenterSubView::Main,
                    PendingPowerConfirm::None,
                    2,
                    0,
                    false,
                    morph,
                    0.0,
                );
                assert!(
                    ((lay.left_weather_island.x - lay.left_stats_island.right()) - gap).abs() < 0.5,
                    "stats-to-weather gap drifted during {mode:?}"
                );
                assert!(
                    ((lay.pill_slot.x - lay.left_weather_island.right()) - gap).abs() < 0.5,
                    "weather-to-pill gap drifted during {mode:?}"
                );
                assert!(
                    ((lay.center_island.x - lay.pill_slot.right()) - gap).abs() < 0.5,
                    "pill-to-center gap drifted during {mode:?}"
                );
                assert!(
                    ((lay.right_controls_island.x - lay.center_island.right()) - gap).abs() < 0.5,
                    "center-to-controls gap drifted during {mode:?}"
                );
                assert!(
                    ((lay.right_settings_island.x - lay.right_controls_island.right()) - gap).abs()
                        < 0.5,
                    "controls-to-settings gap drifted during {mode:?}"
                );
                let rects = compute_dock_region_rects(
                    &lay,
                    ShellShapeProfile::Pill,
                    false,
                    false,
                    false,
                    1.0,
                );
                for r in &rects {
                    max_region_h = max_region_h.max(r.bottom - r.top);
                }
                if !anim.is_active() {
                    break;
                }
            }
            assert!(!anim.is_active(), "animator must settle for {mode:?}");
            assert!(
                max_region_h > 150,
                "HRGN must expand vertically for {mode:?}, got {max_region_h}px"
            );

            // Collapse back to resting.
            anim.sync_left_stats_morph(false, rest_sw, rest_sh, rest_sr, false);
            anim.sync_left_weather_morph(false, rest_ww, rest_wh, rest_wr, false);
            anim.sync_right_controls_morph(false, rest_rw, rest_rh, rest_rr, false);
            for _ in 0..180 {
                anim.step(1.0 / 120.0, false);
                if !anim.is_active() {
                    break;
                }
            }
            assert!(!anim.is_active());
        }
    }
}
