use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use limzshell_core::events::HardwareHudKind;
use limzshell_core::models::{
    BatteryDevice, BatterySourceKind, ClipboardItem, MediaState, NotificationsState, PomodoroPhase,
    ShellCustomizationConfig, StashItem, SurfaceThemePreset, TopPillLayoutMode,
};
use limzshell_core::services::dropzone::is_supported_dropzone_image_ext;
use limzshell_core::services::media::{format_mm_ss, progress_ratio, MediaAction};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW,
    MonitorFromPoint, MonitorFromWindow, ScreenToClient, SetWindowRgn, HRGN, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, RGN_OR,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, TrackMouseEvent, UnregisterHotKey, MOD_ALT,
    MOD_CONTROL, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_LEFT, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, KillTimer,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, SetCursor, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, SystemParametersInfoW,
    UnhookWindowsHookEx, GWLP_USERDATA, HHOOK, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW,
    IDC_HAND, MA_NOACTIVATE, MSLLHOOKSTRUCT, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
    SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WH_MOUSE_LL, WM_APP, WM_CAPTURECHANGED,
    WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_POWERBROADCAST,
    WM_QUERYENDSESSION, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_BATTERY, CORE_EVENT_CLIPBOARD, CORE_EVENT_DROPZONE_FEEDBACK,
    CORE_EVENT_FULLSCREEN, CORE_EVENT_HARDWARE_HUD, CORE_EVENT_INCOMING_NOTIFICATION,
    CORE_EVENT_MEDIA, CORE_EVENT_NOTIFICATIONS, CORE_EVENT_STASH, WM_APP_CORE_EVENT,
};
use crate::dock_state::{ATTACHED_WING_HEIGHT, ATTACHED_WING_WIDTH, BOTTOM_DOCK_FLOATING_MARGIN_Y};
use crate::drop_target::{
    DropTargetGuard, DROP_EVENT_DROPPED, DROP_EVENT_ENTER, DROP_EVENT_LEAVE, WM_APP_DROP_EVENT,
};
use crate::gpu::SharedGraphicsDevice;
use crate::graphics::{GraphicsEngine, RenderState, StashListEntry};
use crate::layout::{
    compute_alert_layout, compute_drag_over_layout, compute_expanded_layout,
    compute_hardware_hud_layout, compute_idle_layout, compute_idle_width,
    compute_incoming_notif_layout, compute_morph_pill_rect, compute_toast_layout, hit_test_point,
    max_list_scroll_y, seek_ratio_from_x, AlertLayout, DragOverLayout, ExpandedLayout,
    HardwareHudLayout, HitTarget, IdleLayout, IncomingNotifLayout, RectF, ToastLayout,
};
use crate::pomodoro::{
    play_completion_chime, stop_completion_chime, PomodoroEngine, FOCUS_PRESET_MINUTES,
    LONG_BREAK_MINUTES, SHORT_BREAK_MINUTES,
};
use crate::spring::{PillAnimator, MAX_DT_SECS};
use crate::state_machine::{
    compute_morph_target, detect_battery_toast_event, resolve_shape_radius, ActiveTab,
    PillToastKind, PillToastPayload, PomodoroAlertPayload, StashFilter, TimerAction, TopPillMode,
    TopPillStateMachine, TOP_PILL_CANVAS_HEIGHT, TOP_PILL_CANVAS_WIDTH, TOP_PILL_NOTCH_WING_HEIGHT,
    TOP_PILL_NOTCH_WING_WIDTH,
};
use crate::theme::{
    cycle_surface_theme, toggle_layout_mode, ThemePalette, PILL_TOP_INSET_FLOATING,
    TOP_MARGIN_FLOATING,
};

const CLASS_NAME: PCWSTR = w!("LimzShellNativeTopPill");
const WINDOW_TITLE: PCWSTR = w!("LimzShell Native Top Pill");

const TIMER_CLOCK_ID: usize = 1;
const TIMER_HOVER_EXPAND_ID: usize = 2;
const TIMER_HOVER_COLLAPSE_ID: usize = 3;
const TIMER_TOAST_EXPIRE_ID: usize = 4;
const TIMER_POMODORO_TICK_ID: usize = 5;
const TIMER_NOTIF_EXPIRE_ID: usize = 6;
const TIMER_HUD_EXPIRE_ID: usize = 7;
const TIMER_GPU_TRIM_ID: usize = 8;

const GPU_TRIM_COOLDOWN_MS: u32 = 8000;
const WM_DISPLAYCHANGE: u32 = 0x007E;

const HOTKEY_QUIT_ID: i32 = 1;
const HOTKEY_TOGGLE_ID: i32 = 2;
const HOTKEY_THEME_ID: i32 = 3;
const HOTKEY_NOTCH_ID: i32 = 4;
const HOTKEY_DOCK_LAYOUT_ID: i32 = 5;
const HOTKEY_SEARCH_ID: i32 = 6;
const HOTKEY_SETTINGS_ID: i32 = 7;
const VK_OEM_COMMA_U32: u32 = 0xBC;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APP_CLICK_OUTSIDE: u32 = WM_APP + 2;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

// Lock-free atomics for the on-demand click-outside WH_MOUSE_LL hook (active only when pinned expanded).
static HOOK_TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static HOOK_RECT_LEFT: AtomicI32 = AtomicI32::new(0);
static HOOK_RECT_TOP: AtomicI32 = AtomicI32::new(0);
static HOOK_RECT_RIGHT: AtomicI32 = AtomicI32::new(0);
static HOOK_RECT_BOTTOM: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn click_outside_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
            let raw_hwnd = HOOK_TARGET_HWND.load(Ordering::Acquire);
            if raw_hwnd != 0 && lparam.0 != 0 {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let l = HOOK_RECT_LEFT.load(Ordering::Relaxed);
                let t = HOOK_RECT_TOP.load(Ordering::Relaxed);
                let r = HOOK_RECT_RIGHT.load(Ordering::Relaxed);
                let b = HOOK_RECT_BOTTOM.load(Ordering::Relaxed);
                let inside = info.pt.x >= l && info.pt.x <= r && info.pt.y >= t && info.pt.y <= b;
                if !inside {
                    let hwnd = HWND(raw_hwnd as *mut c_void);
                    let _ = PostMessageW(hwnd, WM_APP_CLICK_OUTSIDE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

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
    is_notch: bool,
    scale: f32,
) -> Vec<RegionRect> {
    let mut out = Vec::with_capacity(if is_notch { 2 } else { 1 });
    let radius = if is_notch { 0.0 } else { bottom_radius_dip };
    if let Some(main) = RegionRect::from_logical(pill_rect, WINDOW_REGION_MARGIN_PX, radius, scale)
    {
        out.push(main);
    }
    if is_notch {
        let wing_rect = RectF {
            x: (pill_rect.x - TOP_PILL_NOTCH_WING_WIDTH).max(0.0),
            y: 0.0,
            width: pill_rect.width + TOP_PILL_NOTCH_WING_WIDTH * 2.0,
            height: TOP_PILL_NOTCH_WING_HEIGHT,
        };
        if let Some(wings) =
            RegionRect::from_logical(wing_rect, WINDOW_REGION_MARGIN_PX, 0.0, scale)
        {
            out.push(wings);
        }
    }
    out
}

pub fn compute_dock_overlay_region_rects(
    capsule: RectF,
    radius_dip: f32,
    attached_bottom: bool,
    scale: f32,
) -> Vec<RegionRect> {
    let mut out = Vec::with_capacity(if attached_bottom { 2 } else { 1 });
    let radius = if attached_bottom { 0.0 } else { radius_dip };
    if let Some(main) = RegionRect::from_logical(capsule, WINDOW_REGION_MARGIN_PX, radius, scale) {
        out.push(main);
    }
    if attached_bottom {
        let wing_rect = RectF {
            x: (capsule.x - ATTACHED_WING_WIDTH).max(0.0),
            y: (capsule.bottom() - ATTACHED_WING_HEIGHT).max(0.0),
            width: capsule.width + ATTACHED_WING_WIDTH * 2.0,
            height: ATTACHED_WING_HEIGHT,
        };
        if let Some(wings) =
            RegionRect::from_logical(wing_rect, WINDOW_REGION_MARGIN_PX, 0.0, scale)
        {
            out.push(wings);
        }
    }
    out
}

pub fn compute_top_split_window_pos(
    mon_left: i32,
    mon_top: i32,
    center_x_dip: f32,
    dock_top_margin_dip: f32,
    scale: f32,
) -> (i32, i32) {
    let s = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    let x = mon_left + ((center_x_dip - TOP_PILL_CANVAS_WIDTH * 0.5) * s).round() as i32;
    let y = mon_top + ((dock_top_margin_dip - PILL_TOP_INSET_FLOATING).max(0.0) * s).round() as i32;
    (x, y)
}

pub fn decode_lparam_coords(lparam: LPARAM) -> (i32, i32) {
    let raw = lparam.0 as usize;
    let x = (raw & 0xFFFF) as u16 as i16 as i32;
    let y = ((raw >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

pub fn compute_top_center_bounds(
    mon_left: i32,
    mon_top: i32,
    mon_width: i32,
    scale: f32,
    layout_mode: TopPillLayoutMode,
) -> (i32, i32, u32, u32) {
    let safe_scale = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    let width = (TOP_PILL_CANVAS_WIDTH * safe_scale).round().max(1.0) as u32;
    let height = (TOP_PILL_CANVAS_HEIGHT * safe_scale).round().max(1.0) as u32;
    let margin = if layout_mode == TopPillLayoutMode::Notch {
        0
    } else {
        (TOP_MARGIN_FLOATING * safe_scale).round() as i32
    };
    let x = mon_left + (mon_width - width as i32) / 2;
    let y = mon_top + margin;
    (x, y, width, height)
}

pub fn resolve_top_pill_window_bounds(
    mon_left: i32,
    mon_top: i32,
    mon_width: i32,
    scale: f32,
    layout_mode: TopPillLayoutMode,
    top_split_anchor_x_dip: Option<f32>,
    dock_top_margin_dip: f32,
) -> (i32, i32, u32, u32) {
    let safe_scale = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    if let Some(center_x_dip) = top_split_anchor_x_dip {
        let width = (TOP_PILL_CANVAS_WIDTH * safe_scale).round().max(1.0) as u32;
        let height = (TOP_PILL_CANVAS_HEIGHT * safe_scale).round().max(1.0) as u32;
        let (x, floating_y) = compute_top_split_window_pos(
            mon_left,
            mon_top,
            center_x_dip,
            dock_top_margin_dip,
            safe_scale,
        );
        let y = if layout_mode == TopPillLayoutMode::Notch {
            mon_top
        } else {
            floating_y
        };
        (x, y, width, height)
    } else {
        compute_top_center_bounds(mon_left, mon_top, mon_width, safe_scale, layout_mode)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GpuTrimCommand {
    None,
    ArmTimer(u32),
    CancelTimer,
    ExecuteTrim,
}

#[derive(Debug, Clone, Copy, Default)]
struct GpuTrimScheduler {
    rendered_since_trim: bool,
    timer_armed: bool,
}

impl GpuTrimScheduler {
    fn on_frame_rendered(&mut self) -> GpuTrimCommand {
        self.rendered_since_trim = true;
        if self.timer_armed {
            self.timer_armed = false;
            GpuTrimCommand::CancelTimer
        } else {
            GpuTrimCommand::None
        }
    }

    fn on_interaction(&mut self) -> GpuTrimCommand {
        if self.timer_armed {
            self.timer_armed = false;
            GpuTrimCommand::CancelTimer
        } else {
            GpuTrimCommand::None
        }
    }

    fn on_settled_idle(&mut self) -> GpuTrimCommand {
        if self.rendered_since_trim && !self.timer_armed {
            self.timer_armed = true;
            GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
        } else {
            GpuTrimCommand::None
        }
    }

    fn on_timer_fired(&mut self, is_animating: bool) -> GpuTrimCommand {
        self.timer_armed = false;
        if is_animating || !self.rendered_since_trim {
            return GpuTrimCommand::None;
        }
        self.rendered_since_trim = false;
        GpuTrimCommand::ExecuteTrim
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IdleLayoutKey {
    width_bits: u32,
    height_bits: u32,
    has_media: bool,
    show_pomo: bool,
    show_bat: bool,
    show_notif: bool,
    layout_mode: TopPillLayoutMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExpandedLayoutKey {
    width_bits: u32,
    height_bits: u32,
    layout_mode: TopPillLayoutMode,
    active_tab: ActiveTab,
    battery_count: usize,
    notif_count: usize,
    stash_flags: Vec<(bool, bool)>,
}

struct TopPillState {
    hwnd: HWND,
    scale: f32,
    config: ShellCustomizationConfig,
    palette: ThemePalette,
    reduced_motion: bool,
    tracking_mouse: bool,
    cursor_inside_pill: bool,
    hovered: HitTarget,
    pressed: HitTarget,
    seeking: bool,
    seek_preview_ratio: f32,
    dirty: bool,
    gpu_trim: GpuTrimScheduler,
    animation_just_woke: bool,
    nominal_frame_dt: f32,
    last_frame: Instant,
    clock_text: String,
    date_time_text: String,
    media: MediaState,
    batteries: Vec<BatteryDevice>,
    had_initial_battery: bool,
    notifications: NotificationsState,
    notif_scroll_target: f32,
    stash_items: Vec<StashItem>,
    clipboard_items: Vec<ClipboardItem>,
    stash_scroll_target: f32,
    pomodoro: PomodoroEngine,
    machine: TopPillStateMachine,
    idle_width: f32,
    last_idle_layout_key: Option<IdleLayoutKey>,
    last_expanded_layout_key: Option<ExpandedLayoutKey>,
    idle_layout: IdleLayout,
    expanded_layout: ExpandedLayout,
    alert_layout: AlertLayout,
    incoming_layout: IncomingNotifLayout,
    hud_layout: HardwareHudLayout,
    drag_over_layout: DragOverLayout,
    toast_layout: ToastLayout,
    animator: PillAnimator,
    graphics: GraphicsEngine,
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    core: Rc<RefCell<CoreBridge>>,
    drop_target: DropTargetGuard,
    outside_hook: Option<HHOOK>,
    last_region_sig: Vec<RegionRect>,
    top_split_idle_height: Option<f32>,
    top_split_anchor_x_dip: Option<f32>,
    last_window_pos: Option<(i32, i32)>,
    fullscreen_hidden: bool,
    pending_theme_sync: Option<SurfaceThemePreset>,
    pending_pill_layout_sync: Option<TopPillLayoutMode>,
    pending_dock_layout_cycle: bool,
    pending_toggle_search: bool,
    pending_toggle_settings: bool,
}

fn collect_filtered_stash_entries<'a>(
    filter: StashFilter,
    stash: &'a [StashItem],
    clipboard: &'a [ClipboardItem],
) -> Vec<StashListEntry<'a>> {
    let mut out = Vec::new();
    match filter {
        StashFilter::All => {
            for f in stash {
                out.push(StashListEntry::File(f));
            }
            for c in clipboard {
                out.push(StashListEntry::Clipboard(c));
            }
        }
        StashFilter::Files => {
            for f in stash {
                out.push(StashListEntry::File(f));
            }
        }
        StashFilter::Clipboard => {
            for c in clipboard {
                out.push(StashListEntry::Clipboard(c));
            }
        }
    }
    out
}

impl TopPillState {
    fn effective_pill_layout_mode(&self) -> TopPillLayoutMode {
        if self.top_split_idle_height.is_some() {
            TopPillLayoutMode::Floating
        } else {
            self.config.top_pill_layout_mode
        }
    }

    fn compute_effective_morph_target(
        &self,
        mode: TopPillMode,
    ) -> crate::state_machine::TopPillMorphTarget {
        let layout_mode = self.effective_pill_layout_mode();
        let mut target = compute_morph_target(
            mode,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            layout_mode,
        );
        if mode == TopPillMode::Idle {
            if let Some(forced_h) = self.top_split_idle_height {
                target.height = forced_h;
                let r = resolve_shape_radius(self.config.shape_profile, forced_h * 0.5, false)
                    .min(forced_h * 0.5);
                target.top_radius = r;
                target.bottom_radius = r;
            }
        }
        target
    }

    fn current_pill_rect(&self) -> RectF {
        compute_morph_pill_rect(
            TOP_PILL_CANVAS_WIDTH,
            self.animator.width.position,
            self.animator.height.position,
            self.effective_pill_layout_mode(),
        )
    }

    fn sync_window_region(&mut self) {
        if self.fullscreen_hidden {
            apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
            return;
        }
        let is_notch = self.effective_pill_layout_mode() == TopPillLayoutMode::Notch;
        let rects = compute_top_pill_region_rects(
            self.current_pill_rect(),
            self.animator.bottom_radius.position,
            is_notch,
            self.scale,
        );
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    fn laptop_battery(&self) -> Option<&BatteryDevice> {
        self.batteries
            .iter()
            .find(|d| d.source == BatterySourceKind::Laptop)
    }

    fn idle_battery_info(&self) -> Option<(u8, bool)> {
        if !self.config.show_idle_battery {
            return None;
        }
        self.laptop_battery().map(|b| (b.percentage, b.is_charging))
    }

    fn filtered_stash_entries(&self) -> Vec<StashListEntry<'_>> {
        collect_filtered_stash_entries(
            self.machine.stash_filter,
            &self.stash_items,
            &self.clipboard_items,
        )
    }

    fn apply_gpu_trim_command(&self, cmd: GpuTrimCommand) {
        match cmd {
            GpuTrimCommand::None => {}
            GpuTrimCommand::ArmTimer(ms) => unsafe {
                let _ = SetTimer(self.hwnd, TIMER_GPU_TRIM_ID, ms, None);
            },
            GpuTrimCommand::CancelTimer => unsafe {
                let _ = KillTimer(self.hwnd, TIMER_GPU_TRIM_ID);
            },
            GpuTrimCommand::ExecuteTrim => {
                self.gpu.borrow().trim();
            }
        }
    }

    fn note_user_interaction(&mut self) {
        let cmd = self.gpu_trim.on_interaction();
        self.apply_gpu_trim_command(cmd);
    }

    fn switch_active_tab(&mut self, next: ActiveTab) {
        let prev = self.machine.active_tab;
        if prev == next {
            return;
        }
        let prev_idx = ActiveTab::ALL.iter().position(|&t| t == prev).unwrap_or(0) as i32;
        let next_idx = ActiveTab::ALL.iter().position(|&t| t == next).unwrap_or(0) as i32;
        let dir = if next_idx > prev_idx { 1.0 } else { -1.0 };

        self.machine.active_tab = next;
        if next == ActiveTab::Notifications && self.notifications.unread_count > 0 {
            self.notifications = self.core.borrow().mark_notifications_read();
        }
        self.recompute_layouts_and_targets(false);
        self.animator
            .trigger_tab_transition(dir, self.reduced_motion);
    }

    fn recompute_layouts_and_targets(&mut self, snap: bool) {
        let mode = self.machine.mode();
        let eff_layout = self.effective_pill_layout_mode();
        let has_media = self.media.has_session;
        let show_pomo = self.pomodoro.is_active_in_idle();
        let show_bat = self.idle_battery_info().is_some();
        let show_notif = self.notifications.dnd_enabled || self.notifications.unread_count > 0;

        self.idle_width = compute_idle_width(
            has_media,
            show_pomo,
            show_bat,
            show_notif,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            eff_layout,
        );

        let idle_target = self.compute_effective_morph_target(TopPillMode::Idle);
        let idle_key = IdleLayoutKey {
            width_bits: idle_target.width.to_bits(),
            height_bits: idle_target.height.to_bits(),
            has_media,
            show_pomo,
            show_bat,
            show_notif,
            layout_mode: eff_layout,
        };
        if self.last_idle_layout_key != Some(idle_key) {
            if let Ok(layout) = compute_idle_layout(
                TOP_PILL_CANVAS_WIDTH,
                idle_target.width,
                idle_target.height,
                has_media,
                show_pomo,
                show_bat,
                show_notif,
                eff_layout,
            ) {
                self.idle_layout = layout;
                self.last_idle_layout_key = Some(idle_key);
            }
        }

        let notif_total = self.notifications.items.len();
        let stash_flags: Vec<(bool, bool)> = self
            .filtered_stash_entries()
            .into_iter()
            .map(|entry| match entry {
                StashListEntry::File(f) => (
                    true,
                    !f.is_dir && is_supported_dropzone_image_ext(Path::new(&f.path)),
                ),
                StashListEntry::Clipboard(_) => (false, false),
            })
            .collect();

        let exp_target = self.compute_effective_morph_target(TopPillMode::ManualExpanded {
            pinned_manual: true,
        });
        let exp_key = ExpandedLayoutKey {
            width_bits: exp_target.width.to_bits(),
            height_bits: exp_target.height.to_bits(),
            layout_mode: eff_layout,
            active_tab: self.machine.active_tab,
            battery_count: self.batteries.len(),
            notif_count: notif_total,
            stash_flags: stash_flags.clone(),
        };
        if self.last_expanded_layout_key.as_ref() != Some(&exp_key) {
            if let Ok(layout) = compute_expanded_layout(
                TOP_PILL_CANVAS_WIDTH,
                exp_target.width,
                exp_target.height,
                eff_layout,
                self.machine.active_tab,
                self.batteries.len(),
                notif_total,
                &stash_flags,
            ) {
                self.expanded_layout = layout;
                self.last_expanded_layout_key = Some(exp_key);
            }
        }

        let max_notif_scroll = max_list_scroll_y(
            notif_total,
            self.expanded_layout.notifications.row_height,
            self.expanded_layout.notifications.row_gap,
            self.expanded_layout.notifications.list_rect.height,
        );
        self.notif_scroll_target = self.notif_scroll_target.clamp(0.0, max_notif_scroll);
        self.animator
            .set_notif_scroll_target(self.notif_scroll_target, snap || self.reduced_motion);

        let max_stash_scroll = max_list_scroll_y(
            stash_flags.len(),
            self.expanded_layout.stash.row_height,
            self.expanded_layout.stash.row_gap,
            self.expanded_layout.stash.list_rect.height,
        );
        self.stash_scroll_target = self.stash_scroll_target.clamp(0.0, max_stash_scroll);
        self.animator
            .set_stash_scroll_target(self.stash_scroll_target, snap || self.reduced_motion);

        let active_tab_rect = self.expanded_layout.tab_rect(self.machine.active_tab);
        self.animator.set_tab_indicator(
            active_tab_rect.x,
            active_tab_rect.width,
            snap || self.reduced_motion || !self.machine.is_expanded(),
        );

        let pomo_rem = (1.0 - self.pomodoro.progress_ratio()).clamp(0.0, 1.0);
        self.animator
            .set_pomodoro_progress(pomo_rem, snap || self.reduced_motion);

        let (pos_secs, dur_secs) = self.core.borrow().live_timeline_secs();
        let media_ratio = if self.seeking {
            self.seek_preview_ratio
        } else {
            progress_ratio(pos_secs, dur_secs)
        };
        self.animator
            .set_media_progress(media_ratio, snap || self.seeking || self.reduced_motion);

        let alert_target = self.compute_effective_morph_target(TopPillMode::PomodoroAlert);
        self.alert_layout = compute_alert_layout(
            TOP_PILL_CANVAS_WIDTH,
            alert_target.width,
            alert_target.height,
            eff_layout,
        );

        let inc_target = self.compute_effective_morph_target(TopPillMode::IncomingNotification);
        self.incoming_layout = compute_incoming_notif_layout(
            TOP_PILL_CANVAS_WIDTH,
            inc_target.width,
            inc_target.height,
            eff_layout,
        );

        let hud_target = self.compute_effective_morph_target(TopPillMode::HardwareHud);
        self.hud_layout = compute_hardware_hud_layout(
            TOP_PILL_CANVAS_WIDTH,
            hud_target.width,
            hud_target.height,
            eff_layout,
        );

        let drag_target = self.compute_effective_morph_target(TopPillMode::DragOverActive);
        self.drag_over_layout = compute_drag_over_layout(
            TOP_PILL_CANVAS_WIDTH,
            drag_target.width,
            drag_target.height,
            eff_layout,
        );

        let toast_target = self.compute_effective_morph_target(TopPillMode::SystemToast);
        self.toast_layout = compute_toast_layout(
            TOP_PILL_CANVAS_WIDTH,
            toast_target.width,
            toast_target.height,
            eff_layout,
        );

        let active_target = self.compute_effective_morph_target(mode);
        let content_progress = if mode == TopPillMode::Idle { 0.0 } else { 1.0 };
        if snap {
            self.animator.snap_target(active_target, content_progress);
        } else {
            self.animator.set_target(active_target, content_progress);
        }
        self.last_frame = Instant::now();
        self.dirty = true;
        self.sync_window_region();
        self.sync_click_outside_hook();
        self.schedule_clock_timer();
    }

    fn apply_timer_action(&self, action: TimerAction) {
        unsafe {
            match action {
                TimerAction::None => {}
                TimerAction::ArmHoverExpand(ms) => {
                    let _ = SetTimer(self.hwnd, TIMER_HOVER_EXPAND_ID, ms, None);
                }
                TimerAction::CancelHoverExpand => {
                    let _ = KillTimer(self.hwnd, TIMER_HOVER_EXPAND_ID);
                }
                TimerAction::ArmAutoCollapse(ms) => {
                    let _ = SetTimer(self.hwnd, TIMER_HOVER_COLLAPSE_ID, ms, None);
                }
                TimerAction::CancelAutoCollapse => {
                    let _ = KillTimer(self.hwnd, TIMER_HOVER_COLLAPSE_ID);
                }
                TimerAction::ArmNotificationExpire(ms) => {
                    let _ = SetTimer(self.hwnd, TIMER_NOTIF_EXPIRE_ID, ms, None);
                }
                TimerAction::CancelNotificationExpire => {
                    let _ = KillTimer(self.hwnd, TIMER_NOTIF_EXPIRE_ID);
                }
                TimerAction::ArmHudExpire(ms) => {
                    let _ = SetTimer(self.hwnd, TIMER_HUD_EXPIRE_ID, ms, None);
                }
                TimerAction::CancelHudExpire => {
                    let _ = KillTimer(self.hwnd, TIMER_HUD_EXPIRE_ID);
                }
                TimerAction::ArmToastExpire(ms) => {
                    let _ = SetTimer(self.hwnd, TIMER_TOAST_EXPIRE_ID, ms, None);
                }
                TimerAction::CancelToastExpire => {
                    let _ = KillTimer(self.hwnd, TIMER_TOAST_EXPIRE_ID);
                }
            }
        }
    }

    fn sync_click_outside_hook(&mut self) {
        let need_hook = self.machine.is_pinned_manual();
        if need_hook {
            self.update_hook_screen_rect();
            if self.outside_hook.is_none() {
                HOOK_TARGET_HWND.store(self.hwnd.0 as isize, Ordering::Release);
                if let Ok(hook) = unsafe {
                    SetWindowsHookExW(WH_MOUSE_LL, Some(click_outside_mouse_proc), None, 0)
                } {
                    self.outside_hook = Some(hook);
                }
            }
        } else {
            self.uninstall_click_outside_hook();
        }
    }

    fn update_hook_screen_rect(&self) {
        let eff_layout = self.effective_pill_layout_mode();
        let target = self.compute_effective_morph_target(self.machine.mode());
        let pill = compute_morph_pill_rect(
            TOP_PILL_CANVAS_WIDTH,
            target.width,
            target.height,
            eff_layout,
        );
        let mut tl = POINT {
            x: (pill.x * self.scale).floor() as i32,
            y: (pill.y * self.scale).floor() as i32,
        };
        let mut br = POINT {
            x: (pill.right() * self.scale).ceil() as i32,
            y: (pill.bottom() * self.scale).ceil() as i32,
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut tl);
            let _ = ClientToScreen(self.hwnd, &mut br);
        }
        HOOK_RECT_LEFT.store(tl.x, Ordering::Relaxed);
        HOOK_RECT_TOP.store(tl.y, Ordering::Relaxed);
        HOOK_RECT_RIGHT.store(br.x, Ordering::Relaxed);
        HOOK_RECT_BOTTOM.store(br.y, Ordering::Relaxed);
    }

    fn uninstall_click_outside_hook(&mut self) {
        HOOK_TARGET_HWND.store(0, Ordering::Release);
        if let Some(hook) = self.outside_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
    }

    fn sync_pomodoro_timer(&self) {
        unsafe {
            if self.pomodoro.is_running {
                let _ = SetTimer(self.hwnd, TIMER_POMODORO_TICK_ID, 1000, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_POMODORO_TICK_ID);
            }
        }
    }

    fn refresh_clock_strings(&mut self) {
        let st = unsafe { GetLocalTime() };
        self.clock_text = format!("{:02}:{:02}", st.wHour, st.wMinute);
        let weekday = WEEKDAYS
            .get(st.wDayOfWeek as usize)
            .copied()
            .unwrap_or("Day");
        let month = MONTHS
            .get((st.wMonth as usize).saturating_sub(1))
            .copied()
            .unwrap_or("Mon");
        self.date_time_text = format!(
            "{weekday} {:02} {month}  {:02}:{:02}",
            st.wDay, st.wHour, st.wMinute
        );
    }

    fn schedule_clock_timer(&self) {
        let live_media_tick = self.machine.is_expanded()
            && self.machine.active_tab == ActiveTab::Media
            && self.media.has_session
            && self.media.is_playing;
        let interval_ms = if live_media_tick {
            1000
        } else {
            let st = unsafe { GetLocalTime() };
            let elapsed_ms = (st.wSecond as u32) * 1000 + (st.wMilliseconds as u32);
            60_000_u32
                .saturating_sub(elapsed_ms)
                .saturating_add(40)
                .max(1000)
        };
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_CLOCK_ID, interval_ms, None);
        }
    }

    fn sync_media_from_bridge(&mut self) {
        self.media = self.core.borrow().media_snapshot();
        let thumb = if self.media.has_session {
            self.core.borrow().media_thumbnail_rgba()
        } else {
            None
        };
        self.graphics.sync_album_art(thumb.as_deref());
        self.recompute_layouts_and_targets(false);
    }

    fn sync_batteries_from_bridge(&mut self) {
        let next = self.core.borrow().battery_snapshot();
        if let Some(toast) =
            detect_battery_toast_event(&self.batteries, &next, self.had_initial_battery)
        {
            let action = self.machine.receive_system_toast(toast);
            self.apply_timer_action(action);
        }
        self.batteries = next;
        self.had_initial_battery = true;
        self.recompute_layouts_and_targets(false);
    }

    fn sync_notifications_from_bridge(&mut self) {
        self.notifications = self.core.borrow().notifications_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    fn handle_incoming_notification_from_bridge(&mut self) {
        let Some(notif) = self.core.borrow().take_incoming_notification() else {
            return;
        };
        if !self.config.notification_expand_enabled {
            return;
        }
        let duration_ms = self.config.notification_banner_duration_ms as u32;
        let action = self.machine.receive_incoming_notification(
            notif,
            self.notifications.dnd_enabled,
            duration_ms,
        );
        if action != TimerAction::None {
            self.apply_timer_action(action);
            self.recompute_layouts_and_targets(false);
        }
    }

    fn sync_stash_from_bridge(&mut self) {
        self.stash_items = self.core.borrow().stash_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    fn sync_clipboard_from_bridge(&mut self) {
        self.clipboard_items = self.core.borrow().clipboard_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    fn handle_hardware_hud_from_bridge(&mut self) {
        let Some(hud) = self.core.borrow().take_hardware_hud() else {
            return;
        };
        if !self.config.hardware_hud_enabled {
            return;
        }
        let was_same_hud = self
            .machine
            .hardware_hud
            .is_some_and(|prev| prev.kind == hud.kind)
            && self.machine.mode() == TopPillMode::HardwareHud;
        let action = self.machine.receive_hardware_hud(hud);
        if action != TimerAction::None {
            let ratio = if hud.kind == HardwareHudKind::Volume && hud.muted {
                0.0
            } else {
                (hud.level.min(100) as f32) / 100.0
            };
            self.animator
                .set_hud_level(ratio, !was_same_hud || self.reduced_motion);
            self.apply_timer_action(action);
            self.recompute_layouts_and_targets(false);
        }
    }

    fn handle_dropzone_feedback_from_bridge(&mut self) {
        let Some((title, subtitle)) = self.core.borrow().take_dropzone_feedback() else {
            return;
        };
        let action = self.machine.receive_system_toast(PillToastPayload {
            kind: PillToastKind::DropzoneAction,
            title,
            subtitle,
            percentage: None,
        });
        if action != TimerAction::None {
            self.apply_timer_action(action);
            self.recompute_layouts_and_targets(false);
        }
    }

    fn handle_pomodoro_tick(&mut self) {
        if let Some(done) = self.pomodoro.tick_one_sec() {
            self.sync_pomodoro_timer();
            play_completion_chime(
                self.config.pomodoro_chime_enabled,
                self.config.pomodoro_chime_volume,
            );
            let action = self.machine.trigger_pomodoro_alert(PomodoroAlertPayload {
                finished_phase: done.finished_phase,
                completed_sessions: done.completed_sessions,
            });
            self.apply_timer_action(action);
            self.recompute_layouts_and_targets(false);
        } else {
            self.recompute_layouts_and_targets(false);
        }
    }

    fn cycle_theme_live(&mut self) {
        self.config.surface_theme = cycle_surface_theme(self.config.surface_theme);
        self.palette = ThemePalette::resolve(
            self.config.surface_theme,
            self.config.accent_color,
            self.config.border_style,
        );
        self.pending_theme_sync = Some(self.config.surface_theme);
        self.dirty = true;
    }

    fn sync_window_visibility(&mut self) {
        let hide = self.fullscreen_hidden;
        unsafe {
            let _ = ShowWindow(self.hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
        }
        self.sync_window_region();
    }

    fn handle_fullscreen_from_bridge(&mut self) {
        let fs = self.core.borrow().fullscreen_snapshot();
        let next_hidden = self.config.auto_hide_pill_in_fullscreen && fs.is_fullscreen;
        if self.fullscreen_hidden != next_hidden {
            self.fullscreen_hidden = next_hidden;
            if next_hidden {
                let _ = self.machine.close_manual();
            }
            self.sync_window_visibility();
        }
    }

    fn reposition_window(&mut self) {
        if self.top_split_idle_height.is_some() && self.top_split_anchor_x_dip.is_none() {
            return;
        }
        let mon_rect = monitor_rect_for_window(self.hwnd);
        let (x, y, w, h) = resolve_top_pill_window_bounds(
            mon_rect.left,
            mon_rect.top,
            mon_rect.right - mon_rect.left,
            self.scale,
            self.effective_pill_layout_mode(),
            self.top_split_anchor_x_dip,
            BOTTOM_DOCK_FLOATING_MARGIN_Y,
        );
        self.last_window_pos = Some((x, y));
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w as i32,
                h as i32,
                SWP_NOACTIVATE,
            );
        }
        self.sync_window_region();
    }

    fn toggle_notch_live(&mut self) {
        self.config.top_pill_layout_mode = toggle_layout_mode(self.config.top_pill_layout_mode);
        self.pending_pill_layout_sync = Some(self.config.top_pill_layout_mode);
        self.reposition_window();
        self.recompute_layouts_and_targets(false);
    }

    fn on_animation_wakeup(&mut self) {
        self.animation_just_woke = true;
        self.last_frame = Instant::now();
        self.note_user_interaction();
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
            self.sync_window_region();
            self.dirty = true;
        }
        self.render_if_dirty()
    }

    fn render_if_dirty(&mut self) -> bool {
        if !self.dirty {
            return false;
        }
        self.dirty = false;
        let (pos_secs, dur_secs) = self.core.borrow().live_timeline_secs();
        let ratio = if self.seeking {
            self.seek_preview_ratio
        } else {
            self.animator.media_display_progress.position
        };
        let shown_pos = if self.seeking && dur_secs > 0.0 {
            dur_secs * (self.seek_preview_ratio as f64)
        } else {
            pos_secs
        };
        let (time_pos_text, time_dur_text) = if self.media.has_session && dur_secs > 0.0 {
            (format_mm_ss(shown_pos), format_mm_ss(dur_secs))
        } else {
            (String::from("--:--"), String::from("--:--"))
        };
        let source_app = self.media.source_app.as_deref().unwrap_or("");
        let thumb = if self.media.has_session {
            self.core.borrow().media_thumbnail_rgba()
        } else {
            None
        };

        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let stash_entries = collect_filtered_stash_entries(
            self.machine.stash_filter,
            &self.stash_items,
            &self.clipboard_items,
        );

        let state = RenderState {
            palette: self.palette,
            shape: self.config.shape_profile,
            is_notch: self.effective_pill_layout_mode() == TopPillLayoutMode::Notch,
            mode: self.machine.mode(),
            active_tab: self.machine.active_tab,
            stash_filter: self.machine.stash_filter,
            pill_rect: self.current_pill_rect(),
            bottom_radius: self.animator.bottom_radius.position,
            expand_progress: self.animator.expand_progress.position,
            tab_indicator_x: self.animator.tab_indicator_x.position,
            tab_indicator_w: self.animator.tab_indicator_w.position,
            tab_content_t: self.animator.tab_content_t.position,
            tab_slide_dir: self.animator.tab_slide_dir,
            hud_display_level: self.animator.hud_display_level.position,
            pomodoro_ring_progress: self.animator.pomodoro_ring_progress.position,
            hover_t: self.animator.hover_t.position,
            clock_text: &self.clock_text,
            date_time_text: &self.date_time_text,
            now_ms,
            idle_battery: self.idle_battery_info(),
            media_title: &self.media.title,
            media_artist: &self.media.artist,
            source_app,
            has_session: self.media.has_session,
            is_playing: self.media.is_playing,
            can_seek: self.media.has_session && self.media.can_seek && dur_secs > 0.0,
            is_seeking: self.seeking,
            progress_ratio: ratio,
            time_pos_text: &time_pos_text,
            time_dur_text: &time_dur_text,
            pomodoro: self.pomodoro,
            batteries: &self.batteries,
            notifications: &self.notifications,
            notification_access: self.core.borrow().notification_access_status(),
            notif_scroll_y: self.animator.notif_scroll_y.position,
            stash_entries: &stash_entries,
            stash_scroll_y: self.animator.stash_scroll_y.position,
            pomodoro_alert: self.machine.pomodoro_alert,
            incoming_notification: self.machine.incoming_notification.as_ref(),
            hardware_hud: self.machine.hardware_hud,
            system_toast: self.machine.system_toast.as_ref(),
            hovered: self.hovered,
            pressed: self.pressed,
            idle_layout: &self.idle_layout,
            expanded_layout: &self.expanded_layout,
            alert_layout: &self.alert_layout,
            incoming_layout: &self.incoming_layout,
            hud_layout: &self.hud_layout,
            drag_over_layout: &self.drag_over_layout,
            toast_layout: &self.toast_layout,
        };
        if self.graphics.render(&state, thumb.as_deref()).is_ok() {
            let cmd = self.gpu_trim.on_frame_rendered();
            self.apply_gpu_trim_command(cmd);
            true
        } else {
            false
        }
    }

    fn schedule_gpu_trim_if_idle(&mut self) {
        if !self.dirty && !self.animator.is_active() {
            let cmd = self.gpu_trim.on_settled_idle();
            self.apply_gpu_trim_command(cmd);
        }
    }

    fn hit_test_client_logical(&self, lx: f32, ly: f32) -> HitTarget {
        hit_test_point(
            lx,
            ly,
            self.current_pill_rect(),
            self.machine.mode(),
            self.machine.active_tab,
            Some(&self.expanded_layout),
            Some(&self.alert_layout),
            Some(&self.incoming_layout),
            Some(&self.toast_layout),
            self.animator.notif_scroll_y.position,
            self.animator.stash_scroll_y.position,
        )
    }

    fn handle_dpi_changed(&mut self, new_dpi: u32) {
        if new_dpi == 0 {
            return;
        }
        let next_scale = new_dpi as f32 / 96.0;
        self.scale = next_scale;
        let mon_rect = monitor_rect_for_window(self.hwnd);
        let (x, y, w, h) = resolve_top_pill_window_bounds(
            mon_rect.left,
            mon_rect.top,
            mon_rect.right - mon_rect.left,
            next_scale,
            self.effective_pill_layout_mode(),
            self.top_split_anchor_x_dip,
            BOTTOM_DOCK_FLOATING_MARGIN_Y,
        );
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                w as i32,
                h as i32,
                SWP_NOACTIVATE,
            );
        }
        let _ = self.graphics.resize(w, h, next_scale);
        self.last_window_pos = Some((x, y));
        self.sync_window_region();
        self.sync_click_outside_hook();
        self.dirty = true;
        self.render_if_dirty();
    }
}

pub struct TopPillHost {
    hwnd: HWND,
    state: *mut TopPillState,
}

impl TopPillHost {
    pub fn create(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        core: Rc<RefCell<CoreBridge>>,
        config: ShellCustomizationConfig,
    ) -> Result<Self, String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }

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
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0 {
            return Err(String::from("RegisterClassExW failed"));
        }

        let (mon_rect, initial_scale) = primary_monitor_rect_and_scale();
        let (x, y, w, h) = compute_top_center_bounds(
            mon_rect.left,
            mon_rect.top,
            mon_rect.right - mon_rect.left,
            initial_scale,
            config.top_pill_layout_mode,
        );

        let ex_style =
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                CLASS_NAME,
                WINDOW_TITLE,
                WS_POPUP,
                x,
                y,
                w as i32,
                h as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        let actual_dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if actual_dpi > 0 {
            actual_dpi as f32 / 96.0
        } else {
            initial_scale
        };
        let (x, y, w, h) = compute_top_center_bounds(
            mon_rect.left,
            mon_rect.top,
            mon_rect.right - mon_rect.left,
            scale,
            config.top_pill_layout_mode,
        );
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w as i32, h as i32, SWP_NOACTIVATE);
        }

        let idle_width = compute_idle_width(
            false,
            false,
            false,
            false,
            config.top_pill_size,
            config.top_pill_scale_percent,
            config.top_pill_layout_mode,
        );
        let initial_target = compute_morph_target(
            TopPillMode::Idle,
            idle_width,
            config.top_pill_size,
            config.top_pill_scale_percent,
            config.shape_profile,
            config.top_pill_layout_mode,
        );
        let idle_layout = compute_idle_layout(
            TOP_PILL_CANVAS_WIDTH,
            initial_target.width,
            initial_target.height,
            false,
            false,
            false,
            false,
            config.top_pill_layout_mode,
        )?;
        let exp_target = compute_morph_target(
            TopPillMode::ManualExpanded {
                pinned_manual: true,
            },
            idle_width,
            config.top_pill_size,
            config.top_pill_scale_percent,
            config.shape_profile,
            config.top_pill_layout_mode,
        );
        let expanded_layout = compute_expanded_layout(
            TOP_PILL_CANVAS_WIDTH,
            exp_target.width,
            exp_target.height,
            config.top_pill_layout_mode,
            ActiveTab::Media,
            0,
            0,
            &[],
        )?;
        let alert_layout = compute_alert_layout(
            TOP_PILL_CANVAS_WIDTH,
            382.0,
            92.0,
            config.top_pill_layout_mode,
        );
        let incoming_layout = compute_incoming_notif_layout(
            TOP_PILL_CANVAS_WIDTH,
            384.0,
            78.0,
            config.top_pill_layout_mode,
        );
        let hud_layout = compute_hardware_hud_layout(
            TOP_PILL_CANVAS_WIDTH,
            304.0,
            48.0,
            config.top_pill_layout_mode,
        );
        let drag_over_layout = compute_drag_over_layout(
            TOP_PILL_CANVAS_WIDTH,
            368.0,
            104.0,
            config.top_pill_layout_mode,
        );
        let toast_layout = compute_toast_layout(
            TOP_PILL_CANVAS_WIDTH,
            360.0,
            92.0,
            config.top_pill_layout_mode,
        );

        let graphics = GraphicsEngine::new(Rc::clone(&gpu), hwnd, w, h, scale)?;
        core.borrow().register_top_pill_hwnd(hwnd);
        let drop_target = DropTargetGuard::register(hwnd);
        let anim_style = config.animation_style;

        let mut boxed = Box::new(TopPillState {
            hwnd,
            scale,
            config,
            palette,
            reduced_motion: query_reduced_motion(),
            tracking_mouse: false,
            cursor_inside_pill: false,
            hovered: HitTarget::Outside,
            pressed: HitTarget::Outside,
            seeking: false,
            seek_preview_ratio: 0.0,
            dirty: true,
            gpu_trim: GpuTrimScheduler::default(),
            animation_just_woke: false,
            nominal_frame_dt: query_nominal_frame_dt_secs(),
            last_frame: Instant::now(),
            clock_text: String::new(),
            date_time_text: String::new(),
            media: MediaState::default(),
            batteries: Vec::new(),
            had_initial_battery: false,
            notifications: NotificationsState::default(),
            notif_scroll_target: 0.0,
            stash_items: Vec::new(),
            clipboard_items: Vec::new(),
            stash_scroll_target: 0.0,
            pomodoro: PomodoroEngine::default(),
            machine: TopPillStateMachine::default(),
            idle_width,
            last_idle_layout_key: None,
            last_expanded_layout_key: None,
            idle_layout,
            expanded_layout,
            alert_layout,
            incoming_layout,
            hud_layout,
            drag_over_layout,
            toast_layout,
            animator: PillAnimator::new(initial_target, anim_style),
            graphics,
            gpu,
            core,
            drop_target,
            outside_hook: None,
            last_region_sig: Vec::new(),
            top_split_idle_height: None,
            top_split_anchor_x_dip: None,
            last_window_pos: None,
            fullscreen_hidden: false,
            pending_theme_sync: None,
            pending_pill_layout_sync: None,
            pending_dock_layout_cycle: false,
            pending_toggle_search: false,
            pending_toggle_settings: false,
        });

        boxed.refresh_clock_strings();
        boxed.recompute_layouts_and_targets(true);
        boxed.sync_window_region();

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = RegisterHotKey(hwnd, HOTKEY_QUIT_ID, MOD_CONTROL | MOD_ALT, b'Q' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT, b'P' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_THEME_ID, MOD_CONTROL | MOD_ALT, b'T' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_NOTCH_ID, MOD_CONTROL | MOD_ALT, b'N' as u32);
            let _ = RegisterHotKey(
                hwnd,
                HOTKEY_DOCK_LAYOUT_ID,
                MOD_CONTROL | MOD_ALT,
                b'D' as u32,
            );
            let _ = RegisterHotKey(hwnd, HOTKEY_SEARCH_ID, MOD_CONTROL | MOD_ALT, b'S' as u32);
            let _ = RegisterHotKey(
                hwnd,
                HOTKEY_SETTINGS_ID,
                MOD_CONTROL | MOD_ALT,
                VK_OEM_COMMA_U32,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }

        let host = Self {
            hwnd,
            state: state_ptr,
        };
        let _ = host.render_if_dirty();
        Ok(host)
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

    pub fn schedule_gpu_trim_if_idle(&self) {
        unsafe { (*self.state).schedule_gpu_trim_if_idle() };
    }

    pub fn cancel_gpu_trim(&self) {
        unsafe { (*self.state).note_user_interaction() };
    }

    pub fn take_pending_theme_sync(&self) -> Option<SurfaceThemePreset> {
        unsafe { (*self.state).pending_theme_sync.take() }
    }

    pub fn take_pending_pill_layout_sync(&self) -> Option<TopPillLayoutMode> {
        unsafe { (*self.state).pending_pill_layout_sync.take() }
    }

    pub fn take_pending_dock_layout_cycle(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_dock_layout_cycle;
            st.pending_dock_layout_cycle = false;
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

    pub fn take_pending_toggle_settings(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_toggle_settings;
            st.pending_toggle_settings = false;
            val
        }
    }

    pub fn apply_customization_live(&self, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            let prev_layout = st.config.top_pill_layout_mode;
            st.config = config.clone();
            st.palette = ThemePalette::resolve(
                st.config.surface_theme,
                st.config.accent_color,
                st.config.border_style,
            );
            if prev_layout != st.config.top_pill_layout_mode {
                st.reposition_window();
            }
            st.recompute_layouts_and_targets(false);
            st.dirty = true;
        }
    }

    pub fn set_top_split_mode(&self, idle_height_dip: Option<f32>) {
        unsafe {
            let st = &mut *self.state;
            st.top_split_idle_height = idle_height_dip;
            if idle_height_dip.is_none() {
                st.top_split_anchor_x_dip = None;
                st.reposition_window();
            }
            st.recompute_layouts_and_targets(true);
            st.sync_window_visibility();
        }
    }

    pub fn current_live_width_dip(&self) -> f32 {
        unsafe { (*self.state).animator.width.position }
    }

    pub fn is_expanded_or_banner(&self) -> bool {
        unsafe { (*self.state).machine.mode() != TopPillMode::Idle }
    }

    pub fn collapse_if_expanded(&self) {
        unsafe {
            let st = &mut *self.state;
            if st.machine.close_manual() {
                st.recompute_layouts_and_targets(false);
            }
        }
    }

    pub fn sync_top_split_anchor_x(
        &self,
        center_x_dip: f32,
        dock_top_margin_dip: f32,
        raise_above_dock: bool,
    ) {
        unsafe {
            let st = &mut *self.state;
            st.top_split_anchor_x_dip = Some(center_x_dip);
            let mon_rect = monitor_rect_for_window(st.hwnd);
            let (x, y) = compute_top_split_window_pos(
                mon_rect.left,
                mon_rect.top,
                center_x_dip,
                dock_top_margin_dip,
                st.scale,
            );
            let moved = st.last_window_pos != Some((x, y));
            if moved || raise_above_dock {
                st.last_window_pos = Some((x, y));
                let flags = if raise_above_dock {
                    SWP_NOACTIVATE | SWP_NOSIZE
                } else {
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER
                };
                let _ = SetWindowPos(st.hwnd, HWND_TOPMOST, x, y, 0, 0, flags);
                if st.machine.is_pinned_manual() {
                    st.update_hook_screen_rect();
                }
            }
        }
    }
}

impl Drop for TopPillHost {
    fn drop(&mut self) {
        stop_completion_chime();
        unsafe {
            for timer_id in [
                TIMER_CLOCK_ID,
                TIMER_HOVER_EXPAND_ID,
                TIMER_HOVER_COLLAPSE_ID,
                TIMER_TOAST_EXPIRE_ID,
                TIMER_POMODORO_TICK_ID,
                TIMER_NOTIF_EXPIRE_ID,
                TIMER_HUD_EXPIRE_ID,
                TIMER_GPU_TRIM_ID,
            ] {
                let _ = KillTimer(self.hwnd, timer_id);
            }
            for hotkey_id in [
                HOTKEY_QUIT_ID,
                HOTKEY_TOGGLE_ID,
                HOTKEY_THEME_ID,
                HOTKEY_NOTCH_ID,
                HOTKEY_DOCK_LAYOUT_ID,
                HOTKEY_SEARCH_ID,
                HOTKEY_SETTINGS_ID,
            ] {
                let _ = UnregisterHotKey(self.hwnd, hotkey_id);
            }
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let mut boxed = Box::from_raw(self.state);
                boxed.uninstall_click_outside_hook();
                boxed.drop_target.unregister();
                boxed.core.borrow_mut().shutdown();
                self.state = null_mut();
            }
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TopPillState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_NCHITTEST => {
            let (sx, sy) = decode_lparam_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let lx = pt.x as f32 / state.scale;
            let ly = pt.y as f32 / state.scale;
            if state.hit_test_client_logical(lx, ly) == HitTarget::Outside {
                LRESULT(HTTRANSPARENT as isize)
            } else {
                LRESULT(HTCLIENT as isize)
            }
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let hit_area = (lparam.0 & 0xFFFF) as u16 as u32;
            if hit_area == HTCLIENT {
                let interactive = match state.hovered {
                    HitTarget::Outside | HitTarget::HeaderBar => false,
                    HitTarget::PillBody => state.machine.mode() == TopPillMode::Idle,
                    HitTarget::MediaPrev | HitTarget::MediaPlayPause | HitTarget::MediaNext => {
                        state.media.has_session
                    }
                    HitTarget::MediaSeekTrack => {
                        state.media.has_session
                            && state.media.can_seek
                            && state.core.borrow().live_timeline_secs().1 > 0.0
                    }
                    _ => true,
                };
                let cursor_id = if interactive || state.seeking {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cursor) = LoadCursorW(None, cursor_id) {
                    SetCursor(cursor);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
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

            if state.seeking {
                state.seek_preview_ratio =
                    seek_ratio_from_x(lx, state.expanded_layout.media.seek_track);
                state
                    .animator
                    .set_media_progress(state.seek_preview_ratio, true);
                state.dirty = true;
                return LRESULT(0);
            }

            let target = state.hit_test_client_logical(lx, ly);
            let now_inside = target != HitTarget::Outside;
            if now_inside && !state.cursor_inside_pill {
                state.cursor_inside_pill = true;
                state.note_user_interaction();
                let action = if state.machine.mode() == TopPillMode::Idle {
                    state.machine.on_hover_enter_idle()
                } else {
                    state.machine.on_pointer_reenter()
                };
                state.apply_timer_action(action);
            } else if !now_inside && state.cursor_inside_pill {
                state.cursor_inside_pill = false;
                let action = state.machine.on_pointer_leave();
                state.apply_timer_action(action);
            }

            if target != state.hovered {
                state.hovered = target;
                let hover_highlight = !matches!(
                    target,
                    HitTarget::Outside | HitTarget::PillBody | HitTarget::HeaderBar
                );
                state
                    .animator
                    .trigger_hover_transition(hover_highlight, state.reduced_motion);
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            state.cursor_inside_pill = false;
            let action = state.machine.on_pointer_leave();
            state.apply_timer_action(action);
            if state.hovered != HitTarget::Outside || state.pressed != HitTarget::Outside {
                state.hovered = HitTarget::Outside;
                state.pressed = HitTarget::Outside;
                state
                    .animator
                    .trigger_hover_transition(false, state.reduced_motion);
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;
            let target = state.hit_test_client_logical(lx, ly);

            if target == HitTarget::MediaSeekTrack {
                let (_, dur_secs) = state.core.borrow().live_timeline_secs();
                if state.media.has_session && state.media.can_seek && dur_secs > 0.0 {
                    state.seeking = true;
                    state.seek_preview_ratio =
                        seek_ratio_from_x(lx, state.expanded_layout.media.seek_track);
                    let _ = SetCapture(hwnd);
                    state.dirty = true;
                    return LRESULT(0);
                }
            }

            if target != state.pressed {
                state.pressed = target;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.seeking {
                state.seeking = false;
                let _ = ReleaseCapture();
                let ratio = seek_ratio_from_x(lx, state.expanded_layout.media.seek_track);
                state.animator.set_media_progress(ratio, true);
                let (_, dur_secs) = state.core.borrow().live_timeline_secs();
                if dur_secs > 0.0 {
                    let target_ms = (ratio as f64 * dur_secs * 1000.0).round().max(0.0) as u64;
                    state.core.borrow().send_media_seek(target_ms);
                }
                state.dirty = true;
                return LRESULT(0);
            }

            let target = state.hit_test_client_logical(lx, ly);
            let was_pressed = state.pressed;
            state.pressed = HitTarget::Outside;
            state.dirty = true;

            if target == was_pressed {
                handle_click_target(state, target);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if state.seeking {
                state.seeking = false;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target =
                state.hit_test_client_logical(cx as f32 / state.scale, cy as f32 / state.scale);
            if target != HitTarget::Outside {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if state.machine.is_expanded() {
                let wheel_delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
                let (sx, sy) = decode_lparam_coords(lparam);
                let mut pt = POINT { x: sx, y: sy };
                let _ = ScreenToClient(hwnd, &mut pt);
                let lx = pt.x as f32 / state.scale;
                let ly = pt.y as f32 / state.scale;

                let on_notif_list = state.machine.active_tab == ActiveTab::Notifications
                    && state
                        .expanded_layout
                        .notifications
                        .list_rect
                        .contains(lx, ly);
                let on_stash_list = state.machine.active_tab == ActiveTab::Stash
                    && state.expanded_layout.stash.list_rect.contains(lx, ly);

                if on_notif_list {
                    let n_layout = &state.expanded_layout.notifications;
                    let max_scroll = max_list_scroll_y(
                        state.notifications.items.len(),
                        n_layout.row_height,
                        n_layout.row_gap,
                        n_layout.list_rect.height,
                    );
                    let stride = n_layout.row_height + n_layout.row_gap;
                    let delta_px = -(wheel_delta as f32 / 120.0) * stride * 0.85;
                    let next = (state.notif_scroll_target + delta_px).clamp(0.0, max_scroll);
                    if (next - state.notif_scroll_target).abs() > 0.01 {
                        state.notif_scroll_target = next;
                        state
                            .animator
                            .set_notif_scroll_target(next, state.reduced_motion);
                        state.dirty = true;
                    }
                } else if on_stash_list {
                    let s_layout = &state.expanded_layout.stash;
                    let max_scroll = max_list_scroll_y(
                        state.filtered_stash_entries().len(),
                        s_layout.row_height,
                        s_layout.row_gap,
                        s_layout.list_rect.height,
                    );
                    let stride = s_layout.row_height + s_layout.row_gap;
                    let delta_px = -(wheel_delta as f32 / 120.0) * stride * 0.85;
                    let next = (state.stash_scroll_target + delta_px).clamp(0.0, max_scroll);
                    if (next - state.stash_scroll_target).abs() > 0.01 {
                        state.stash_scroll_target = next;
                        state
                            .animator
                            .set_stash_scroll_target(next, state.reduced_motion);
                        state.dirty = true;
                    }
                } else if state.expanded_layout.header_row.contains(lx, ly)
                    || !matches!(
                        state.machine.active_tab,
                        ActiveTab::Notifications | ActiveTab::Stash
                    )
                {
                    let step = if wheel_delta > 0 { -1 } else { 1 };
                    let next = state.machine.active_tab.step(step);
                    state.switch_active_tab(next);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                if state.machine.close_manual() {
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.resolve_pomodoro_alert() {
                    stop_completion_chime();
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.dismiss_incoming_notification() {
                    state.apply_timer_action(TimerAction::CancelNotificationExpire);
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.expire_hardware_hud() {
                    state.apply_timer_action(TimerAction::CancelHudExpire);
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.expire_system_toast() {
                    state.apply_timer_action(TimerAction::CancelToastExpire);
                    state.recompute_layouts_and_targets(false);
                }
            } else if state.machine.is_expanded() && vk == VK_LEFT.0 {
                let next = state.machine.active_tab.step(-1);
                state.switch_active_tab(next);
            } else if state.machine.is_expanded() && vk == VK_RIGHT.0 {
                let next = state.machine.active_tab.step(1);
                state.switch_active_tab(next);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_QUIT_ID => {
                    state.core.borrow_mut().shutdown();
                    PostQuitMessage(0);
                }
                HOTKEY_TOGGLE_ID => {
                    let action = state.machine.toggle_manual_hotkey(
                        state.media.has_session,
                        state.pomodoro.phase,
                        state.pomodoro.is_running,
                    );
                    state.apply_timer_action(action);
                    state.recompute_layouts_and_targets(false);
                    state.sync_window_visibility();
                }
                HOTKEY_THEME_ID => state.cycle_theme_live(),
                HOTKEY_NOTCH_ID => state.toggle_notch_live(),
                HOTKEY_DOCK_LAYOUT_ID => {
                    state.pending_dock_layout_cycle = true;
                }
                HOTKEY_SEARCH_ID => {
                    state.pending_toggle_search = true;
                }
                HOTKEY_SETTINGS_ID => {
                    state.pending_toggle_settings = true;
                }
                _ => {}
            }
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
        WM_APP_CLICK_OUTSIDE => {
            if state.machine.close_manual() {
                state.recompute_layouts_and_targets(false);
                state.sync_window_visibility();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            state.nominal_frame_dt = query_nominal_frame_dt_secs();
            state.handle_dpi_changed(new_dpi);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            state.nominal_frame_dt = query_nominal_frame_dt_secs();
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let event = wparam.0 as u32;
            state.core.borrow().notify_power_changed();
            if event == PBT_APMRESUMEAUTOMATIC || event == PBT_APMRESUMESUSPEND {
                state.nominal_frame_dt = query_nominal_frame_dt_secs();
                state.refresh_clock_strings();
                state.schedule_clock_timer();
                state.dirty = true;
            }
            LRESULT(1)
        }
        WM_SETTINGCHANGE => {
            state.reduced_motion = query_reduced_motion();
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_CLOCK_ID => {
                    state.refresh_clock_strings();
                    state.schedule_clock_timer();
                    if state.machine.is_expanded()
                        && state.machine.active_tab == ActiveTab::Media
                        && state.media.has_session
                        && !state.seeking
                    {
                        let (pos, dur) = state.core.borrow().live_timeline_secs();
                        state
                            .animator
                            .set_media_progress(progress_ratio(pos, dur), state.reduced_motion);
                    }
                    state.dirty = true;
                }
                TIMER_HOVER_EXPAND_ID => {
                    let _ = KillTimer(hwnd, TIMER_HOVER_EXPAND_ID);
                    if state.machine.on_hover_expand_timer_fired(
                        state.cursor_inside_pill,
                        state.media.has_session,
                        state.pomodoro.phase,
                        state.pomodoro.is_running,
                    ) {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_HOVER_COLLAPSE_ID => {
                    let _ = KillTimer(hwnd, TIMER_HOVER_COLLAPSE_ID);
                    if state
                        .machine
                        .on_auto_collapse_timer_fired(state.cursor_inside_pill)
                    {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_TOAST_EXPIRE_ID => {
                    let _ = KillTimer(hwnd, TIMER_TOAST_EXPIRE_ID);
                    if state.machine.expire_system_toast() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_POMODORO_TICK_ID => {
                    state.handle_pomodoro_tick();
                }
                TIMER_NOTIF_EXPIRE_ID => {
                    let _ = KillTimer(hwnd, TIMER_NOTIF_EXPIRE_ID);
                    if state.machine.dismiss_incoming_notification() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_HUD_EXPIRE_ID => {
                    let _ = KillTimer(hwnd, TIMER_HUD_EXPIRE_ID);
                    if state.machine.expire_hardware_hud() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_GPU_TRIM_ID => {
                    let _ = KillTimer(hwnd, TIMER_GPU_TRIM_ID);
                    let cmd = state.gpu_trim.on_timer_fired(state.animator.is_active());
                    state.apply_gpu_trim_command(cmd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_CORE_EVENT => {
            match wparam.0 {
                CORE_EVENT_MEDIA => state.sync_media_from_bridge(),
                CORE_EVENT_BATTERY => state.sync_batteries_from_bridge(),
                CORE_EVENT_NOTIFICATIONS => state.sync_notifications_from_bridge(),
                CORE_EVENT_INCOMING_NOTIFICATION => {
                    state.handle_incoming_notification_from_bridge()
                }
                CORE_EVENT_STASH => state.sync_stash_from_bridge(),
                CORE_EVENT_CLIPBOARD => state.sync_clipboard_from_bridge(),
                CORE_EVENT_HARDWARE_HUD => state.handle_hardware_hud_from_bridge(),
                CORE_EVENT_DROPZONE_FEEDBACK => state.handle_dropzone_feedback_from_bridge(),
                CORE_EVENT_FULLSCREEN => state.handle_fullscreen_from_bridge(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_DROP_EVENT => {
            match wparam.0 {
                DROP_EVENT_ENTER => {
                    if state.machine.on_drag_enter() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                DROP_EVENT_LEAVE => {
                    if state.machine.on_drag_leave() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                DROP_EVENT_DROPPED => {
                    let paths = state.drop_target.take_dropped_paths();
                    if !paths.is_empty() {
                        state.core.borrow().add_dropped_files_async(paths);
                    }
                    let action = state.machine.on_drag_drop_files();
                    state.apply_timer_action(action);
                    state.recompute_layouts_and_targets(false);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn handle_click_target(state: &mut TopPillState, target: HitTarget) {
    match target {
        HitTarget::Outside | HitTarget::MediaSeekTrack => {}
        HitTarget::PillBody | HitTarget::HeaderBar => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::Close => {
            if state.machine.close_manual() {
                state.recompute_layouts_and_targets(false);
            }
        }
        HitTarget::TabMedia => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Media);
        }
        HitTarget::TabPomodoro => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Pomodoro);
        }
        HitTarget::TabStash => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Stash);
        }
        HitTarget::TabBattery => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Battery);
        }
        HitTarget::TabNotifications => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Notifications);
        }
        HitTarget::MediaPrev => {
            if state.media.has_session {
                state.core.borrow().send_media_action(MediaAction::Previous);
            }
        }
        HitTarget::MediaPlayPause => {
            if state.media.has_session {
                state
                    .core
                    .borrow()
                    .send_media_action(MediaAction::PlayPause);
            }
        }
        HitTarget::MediaNext => {
            if state.media.has_session {
                state.core.borrow().send_media_action(MediaAction::Next);
            }
        }
        HitTarget::PomoPresetFocus => {
            state
                .pomodoro
                .select_preset(PomodoroPhase::Focus, FOCUS_PRESET_MINUTES);
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoPresetShort => {
            state
                .pomodoro
                .select_preset(PomodoroPhase::ShortBreak, SHORT_BREAK_MINUTES);
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoPresetLong => {
            state
                .pomodoro
                .select_preset(PomodoroPhase::LongBreak, LONG_BREAK_MINUTES);
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoToggleRun => {
            state.pomodoro.toggle_run();
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoReset => {
            state.pomodoro.reset();
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoSkip => {
            let _ = state.pomodoro.skip();
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::BatteryScan => {
            state.core.borrow().refresh_batteries_async();
        }
        HitTarget::NotifToggleDnd => {
            state.notifications = state.core.borrow().toggle_dnd();
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::NotifClearAll => {
            state.notifications = state.core.borrow().clear_all_notifications();
            state.notif_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::NotifDismissRow(idx) => {
            if let Some(id) = state.notifications.items.get(idx).map(|n| n.id.clone()) {
                state.notifications = state.core.borrow().dismiss_notification(&id);
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::StashFilterAll => {
            state.machine.stash_filter = StashFilter::All;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashFilterClipboard => {
            state.machine.stash_filter = StashFilter::Clipboard;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashFilterFiles => {
            state.machine.stash_filter = StashFilter::Files;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashClearUnpinned => {
            let (stash_items, clip_items) =
                state.core.borrow().clear_unpinned_stash_and_clipboard();
            state.stash_items = stash_items;
            state.clipboard_items = clip_items;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashRowCopy(idx) => {
            let action = state
                .filtered_stash_entries()
                .get(idx)
                .map(|entry| match *entry {
                    StashListEntry::File(f) => (true, f.path.clone()),
                    StashListEntry::Clipboard(c) => (false, c.id.clone()),
                });
            if let Some((is_file, key)) = action {
                if is_file {
                    state.core.borrow().copy_stash_file_async(key);
                } else {
                    state.core.borrow().copy_clipboard_item_async(key);
                }
            }
        }
        HitTarget::StashRowPin(idx) => {
            let clip_id = state
                .filtered_stash_entries()
                .get(idx)
                .and_then(|entry| match *entry {
                    StashListEntry::Clipboard(c) => Some(c.id.clone()),
                    StashListEntry::File(_) => None,
                });
            if let Some(id) = clip_id {
                state.clipboard_items = state.core.borrow().toggle_pin_clipboard_item(&id);
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::StashRowZip(idx) => {
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.borrow().dropzone_zip_async(path);
            }
        }
        HitTarget::StashRowConvertPng(idx) => {
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.borrow().dropzone_convert_png_async(path);
            }
        }
        HitTarget::StashRowReveal(idx) => {
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.borrow().dropzone_reveal_async(path);
            }
        }
        HitTarget::StashRowDelete(idx) => {
            let target = state
                .filtered_stash_entries()
                .get(idx)
                .map(|entry| match *entry {
                    StashListEntry::File(f) => (true, f.id.clone()),
                    StashListEntry::Clipboard(c) => (false, c.id.clone()),
                });
            if let Some((is_file, id)) = target {
                if is_file {
                    state.stash_items = state.core.borrow().remove_stash_item(&id);
                } else {
                    state.clipboard_items = state.core.borrow().delete_clipboard_item(&id);
                }
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::IncomingNotifOpen => {
            let action = state.machine.open_incoming_notification();
            state.apply_timer_action(action);
            if state.notifications.unread_count > 0 {
                state.notifications = state.core.borrow().mark_notifications_read();
            }
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::IncomingNotifDismiss => {
            state.machine.dismiss_incoming_notification();
            state.apply_timer_action(TimerAction::CancelNotificationExpire);
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::AlertPrimary => {
            stop_completion_chime();
            if let Some(alert) = state.machine.pomodoro_alert {
                state.pomodoro.start_next_from_alert(alert.finished_phase);
                state.sync_pomodoro_timer();
            }
            state.machine.resolve_pomodoro_alert();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::AlertDismiss => {
            stop_completion_chime();
            state.machine.resolve_pomodoro_alert();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::ToastDismiss => {
            state.machine.expire_system_toast();
            state.apply_timer_action(TimerAction::CancelToastExpire);
            state.recompute_layouts_and_targets(false);
        }
    }
}

fn primary_monitor_rect_and_scale() -> (RECT, f32) {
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

    #[test]
    fn decode_lparam_coords_preserves_negative_multi_monitor_coordinates() {
        let x: i16 = -320;
        let y: i16 = -45;
        let packed = ((y as u16 as usize) << 16) | (x as u16 as usize);
        assert_eq!(decode_lparam_coords(LPARAM(packed as isize)), (-320, -45));

        let px: i16 = 960;
        let py: i16 = 18;
        let packed_pos = ((py as u16 as usize) << 16) | (px as u16 as usize);
        assert_eq!(decode_lparam_coords(LPARAM(packed_pos as isize)), (960, 18));
    }

    #[test]
    fn compute_top_center_bounds_handles_floating_notch_and_dpi_scales() {
        assert_eq!(
            compute_top_center_bounds(0, 0, 1920, 1.0, TopPillLayoutMode::Floating),
            (722, 4, 476, 276)
        );
        assert_eq!(
            compute_top_center_bounds(0, 0, 1920, 1.0, TopPillLayoutMode::Notch),
            (722, 0, 476, 276)
        );
        assert_eq!(
            compute_top_center_bounds(0, 0, 1920, 1.25, TopPillLayoutMode::Floating),
            (662, 5, 595, 345)
        );
        assert_eq!(
            compute_top_center_bounds(-2560, 100, 2560, 1.5, TopPillLayoutMode::Notch),
            (-1637, 100, 714, 414)
        );
    }

    #[test]
    fn gpu_trim_scheduler_delays_trim_cancels_on_interaction_and_fires_once() {
        let mut sched = GpuTrimScheduler::default();

        // Idle before any render does not arm a trim timer.
        assert_eq!(sched.on_settled_idle(), GpuTrimCommand::None);

        // Rendering then settling arms the 8000ms cooldown once.
        assert_eq!(sched.on_frame_rendered(), GpuTrimCommand::None);
        assert_eq!(
            sched.on_settled_idle(),
            GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
        );
        assert_eq!(sched.on_settled_idle(), GpuTrimCommand::None);

        // User interaction before cooldown expires cancels the timer to keep VRAM hot.
        assert_eq!(sched.on_interaction(), GpuTrimCommand::CancelTimer);
        assert_eq!(sched.on_interaction(), GpuTrimCommand::None);

        // Re-settling arms cooldown again; timer firing while animating is ignored.
        assert_eq!(
            sched.on_settled_idle(),
            GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
        );
        assert_eq!(sched.on_timer_fired(true), GpuTrimCommand::None);

        // Re-settling and firing while truly idle executes Trim() exactly once.
        assert_eq!(
            sched.on_settled_idle(),
            GpuTrimCommand::ArmTimer(GPU_TRIM_COOLDOWN_MS)
        );
        assert_eq!(sched.on_timer_fired(false), GpuTrimCommand::ExecuteTrim);
        assert_eq!(sched.on_settled_idle(), GpuTrimCommand::None);
        assert_eq!(sched.on_timer_fired(false), GpuTrimCommand::None);
    }

    #[test]
    fn compute_top_pill_region_rects_excludes_outer_canvas_and_includes_notch_wings() {
        let pill = compute_morph_pill_rect(
            TOP_PILL_CANVAS_WIDTH,
            188.0,
            38.0,
            TopPillLayoutMode::Floating,
        );
        let rects = compute_top_pill_region_rects(pill, 19.0, false, 1.25);
        assert_eq!(rects.len(), 1);
        // Transparent left edge (x=4) and bottom canvas (y=300) must be outside HRGN.
        assert!(!rects[0].contains_px(4, 20));
        assert!(!rects[0].contains_px(290, 300));
        // Capsule center must be inside HRGN.
        assert!(rects[0].contains_px(297, 24));

        let notch_pill =
            compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 188.0, 34.0, TopPillLayoutMode::Notch);
        let notch_rects = compute_top_pill_region_rects(notch_pill, 16.0, true, 1.0);
        assert_eq!(notch_rects.len(), 2);
        // Left shoulder wing must be covered while far left canvas edge stays click-through.
        assert!(notch_rects
            .iter()
            .any(|r| r.contains_px((notch_pill.x - 10.0) as i32, 6)));
        assert!(!notch_rects.iter().any(|r| r.contains_px(4, 6)));
    }

    #[test]
    fn compute_top_split_window_pos_aligns_pill_center_without_dpi_drift() {
        for scale in [1.0_f32, 1.25, 1.5] {
            let mon_w = 1920_i32;
            let center_dip = (mon_w as f32 / scale) * 0.5;
            let (wx, wy) = compute_top_split_window_pos(0, 0, center_dip, 8.0, scale);
            let pill_center_px = wx as f32 + TOP_PILL_CANVAS_WIDTH * 0.5 * scale;
            assert!((pill_center_px - mon_w as f32 * 0.5).abs() <= 1.0);
            let pill_top_px = wy as f32 + PILL_TOP_INSET_FLOATING * scale;
            assert!((pill_top_px - 8.0 * scale).abs() <= 1.0);
        }
    }

    #[test]
    fn top_split_notch_floating_toggle_cycle_never_jumps_to_standalone_center() {
        use crate::dock_layout::{compute_dock_layout, IslandMorphState};
        use crate::dock_state::{
            ControlCenterSubView, DockExpandMode, PendingPowerConfirm,
            BOTTOM_DOCK_FLOATING_MARGIN_Y,
        };
        use limzshell_core::models::{BottomDockLayoutMode, ShellShapeProfile, ShellSizePreset};

        let mon_w = 1920_i32;
        let scale = 1.0_f32;
        let pill_w = 188.0_f32;
        let layout = compute_dock_layout(
            mon_w as f32,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BottomDockLayoutMode::TopFloatingSplit,
            8,
            Some(5),
            false,
            pill_w,
            None,
            DockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            IslandMorphState::default(),
            0.0,
            None,
        );
        let slot = layout
            .top_split_pill_slot
            .expect("TopFloatingSplit must reserve pill slot");
        let anchor_x = slot.x + slot.width * 0.5;
        let standalone_center_x = (mon_w as f32) * 0.5;
        assert!(
            (anchor_x - standalone_center_x).abs() > 40.0,
            "Slot center ({anchor_x}) should differ from standalone monitor center ({standalone_center_x})"
        );

        // 1. Initial Floating in TopFloatingSplit
        let (x0, y0, w0, h0) = resolve_top_pill_window_bounds(
            0,
            0,
            mon_w,
            scale,
            TopPillLayoutMode::Floating,
            Some(anchor_x),
            BOTTOM_DOCK_FLOATING_MARGIN_Y,
        );
        assert_eq!((w0, h0), (476, 276));

        // 2. Toggle to Notch while TopFloatingSplit is active: X stays locked to slot, never mon_center_x.
        let (x_notch, y_notch, _, _) = resolve_top_pill_window_bounds(
            0,
            0,
            mon_w,
            scale,
            TopPillLayoutMode::Notch,
            Some(anchor_x),
            BOTTOM_DOCK_FLOATING_MARGIN_Y,
        );
        assert_eq!(
            x_notch, x0,
            "Notch toggle must lock X to top_split_anchor_x"
        );
        assert_eq!(y_notch, 0);

        // 3. Toggle back to Floating: X and Y return 100% to TopFloatingSplit slot with zero overlap.
        let (x1, y1, _, _) = resolve_top_pill_window_bounds(
            0,
            0,
            mon_w,
            scale,
            TopPillLayoutMode::Floating,
            Some(anchor_x),
            BOTTOM_DOCK_FLOATING_MARGIN_Y,
        );
        assert_eq!((x1, y1), (x0, y0));

        let pill_screen_left = x1 as f32 + (TOP_PILL_CANVAS_WIDTH - pill_w) * 0.5;
        let pill_screen_right = pill_screen_left + pill_w;
        assert!(
            pill_screen_left >= layout.left_island.right() - 0.5,
            "TopPill overlaps LeftIsland"
        );
        assert!(
            pill_screen_right <= layout.center_island.x + 0.5,
            "TopPill overlaps CenterAppsDock"
        );
    }
}
