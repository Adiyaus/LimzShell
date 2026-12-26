use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use limzshell_core::models::{
    BatteryDevice, BatterySourceKind, ClipboardItem, MediaState, NotificationsState, PomodoroPhase,
    ShellCustomizationConfig, StashItem, TopPillLayoutMode,
};
use limzshell_core::services::dropzone::is_supported_dropzone_image_ext;
use limzshell_core::services::media::{format_mm_ss, progress_ratio, MediaAction};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ScreenToClient,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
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
    SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WH_MOUSE_LL, WM_APP, WM_CAPTURECHANGED, WM_DESTROY,
    WM_DPICHANGED, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_POWERBROADCAST, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_BATTERY, CORE_EVENT_CLIPBOARD, CORE_EVENT_DROPZONE_FEEDBACK,
    CORE_EVENT_HARDWARE_HUD, CORE_EVENT_INCOMING_NOTIFICATION, CORE_EVENT_MEDIA,
    CORE_EVENT_NOTIFICATIONS, CORE_EVENT_STASH, WM_APP_CORE_EVENT,
};
use crate::drop_target::{
    DropTargetGuard, DROP_EVENT_DROPPED, DROP_EVENT_ENTER, DROP_EVENT_LEAVE, WM_APP_DROP_EVENT,
};
use crate::graphics::{GraphicsEngine, RenderState, StashListEntry};
use crate::layout::{
    compute_alert_layout, compute_drag_over_layout, compute_expanded_layout,
    compute_hardware_hud_layout, compute_idle_layout, compute_idle_width,
    compute_incoming_notif_layout, compute_morph_pill_rect, compute_toast_layout, hit_test_point,
    seek_ratio_from_x, AlertLayout, DragOverLayout, ExpandedLayout, HardwareHudLayout, HitTarget,
    IdleLayout, IncomingNotifLayout, RectF, ToastLayout, VISIBLE_LIST_ROWS,
};
use crate::pomodoro::{
    play_completion_chime, stop_completion_chime, PomodoroEngine, FOCUS_PRESET_MINUTES,
    LONG_BREAK_MINUTES, SHORT_BREAK_MINUTES,
};
use crate::spring::PillAnimator;
use crate::state_machine::{
    compute_morph_target, detect_battery_toast_event, ActiveTab, PillToastKind, PillToastPayload,
    PomodoroAlertPayload, StashFilter, TimerAction, TopPillMode, TopPillStateMachine,
    TOP_PILL_CANVAS_HEIGHT, TOP_PILL_CANVAS_WIDTH,
};
use crate::theme::{cycle_surface_theme, toggle_layout_mode, ThemePalette, TOP_MARGIN_FLOATING};

const CLASS_NAME: PCWSTR = w!("LimzShellNativeTopPill");
const WINDOW_TITLE: PCWSTR = w!("LimzShell Native Top Pill");

const TIMER_CLOCK_ID: usize = 1;
const TIMER_HOVER_EXPAND_ID: usize = 2;
const TIMER_HOVER_COLLAPSE_ID: usize = 3;
const TIMER_TOAST_EXPIRE_ID: usize = 4;
const TIMER_POMODORO_TICK_ID: usize = 5;
const TIMER_NOTIF_EXPIRE_ID: usize = 6;
const TIMER_HUD_EXPIRE_ID: usize = 7;

const HOTKEY_QUIT_ID: i32 = 1;
const HOTKEY_TOGGLE_ID: i32 = 2;
const HOTKEY_THEME_ID: i32 = 3;
const HOTKEY_NOTCH_ID: i32 = 4;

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
    needs_gpu_trim: bool,
    last_frame: Instant,
    clock_text: String,
    date_time_text: String,
    media: MediaState,
    batteries: Vec<BatteryDevice>,
    had_initial_battery: bool,
    notifications: NotificationsState,
    notif_scroll_offset: usize,
    stash_items: Vec<StashItem>,
    clipboard_items: Vec<ClipboardItem>,
    stash_scroll_offset: usize,
    pomodoro: PomodoroEngine,
    machine: TopPillStateMachine,
    idle_width: f32,
    idle_layout: IdleLayout,
    expanded_layout: ExpandedLayout,
    alert_layout: AlertLayout,
    incoming_layout: IncomingNotifLayout,
    hud_layout: HardwareHudLayout,
    drag_over_layout: DragOverLayout,
    toast_layout: ToastLayout,
    animator: PillAnimator,
    graphics: GraphicsEngine,
    core: CoreBridge,
    drop_target: DropTargetGuard,
    outside_hook: Option<HHOOK>,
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
    fn current_pill_rect(&self) -> RectF {
        compute_morph_pill_rect(
            TOP_PILL_CANVAS_WIDTH,
            self.animator.width.position,
            self.animator.height.position,
            self.config.top_pill_layout_mode,
        )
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

    fn recompute_layouts_and_targets(&mut self, snap: bool) {
        let mode = self.machine.mode();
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
            self.config.top_pill_layout_mode,
        );

        let idle_target = compute_morph_target(
            TopPillMode::Idle,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        if let Ok(layout) = compute_idle_layout(
            TOP_PILL_CANVAS_WIDTH,
            idle_target.width,
            idle_target.height,
            has_media,
            show_pomo,
            show_bat,
            show_notif,
            self.config.top_pill_layout_mode,
        ) {
            self.idle_layout = layout;
        }

        let notif_total = self.notifications.items.len();
        self.notif_scroll_offset = self
            .notif_scroll_offset
            .min(notif_total.saturating_sub(VISIBLE_LIST_ROWS));
        let notif_visible = notif_total
            .saturating_sub(self.notif_scroll_offset)
            .min(VISIBLE_LIST_ROWS);

        let stash_flags: Vec<(bool, bool)> = {
            let entries = self.filtered_stash_entries();
            let total = entries.len();
            let clamped = self
                .stash_scroll_offset
                .min(total.saturating_sub(VISIBLE_LIST_ROWS));
            entries
                .into_iter()
                .skip(clamped)
                .take(VISIBLE_LIST_ROWS)
                .map(|entry| match entry {
                    StashListEntry::File(f) => (
                        true,
                        !f.is_dir && is_supported_dropzone_image_ext(Path::new(&f.path)),
                    ),
                    StashListEntry::Clipboard(_) => (false, false),
                })
                .collect()
        };
        let stash_total = self.filtered_stash_entries().len();
        self.stash_scroll_offset = self
            .stash_scroll_offset
            .min(stash_total.saturating_sub(VISIBLE_LIST_ROWS));

        let exp_target = compute_morph_target(
            TopPillMode::ManualExpanded {
                pinned_manual: true,
            },
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        if let Ok(layout) = compute_expanded_layout(
            TOP_PILL_CANVAS_WIDTH,
            exp_target.width,
            exp_target.height,
            self.config.top_pill_layout_mode,
            self.machine.active_tab,
            self.batteries.len(),
            notif_visible,
            &stash_flags,
        ) {
            self.expanded_layout = layout;
        }

        let alert_target = compute_morph_target(
            TopPillMode::PomodoroAlert,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        self.alert_layout = compute_alert_layout(
            TOP_PILL_CANVAS_WIDTH,
            alert_target.width,
            alert_target.height,
            self.config.top_pill_layout_mode,
        );

        let inc_target = compute_morph_target(
            TopPillMode::IncomingNotification,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        self.incoming_layout = compute_incoming_notif_layout(
            TOP_PILL_CANVAS_WIDTH,
            inc_target.width,
            inc_target.height,
            self.config.top_pill_layout_mode,
        );

        let hud_target = compute_morph_target(
            TopPillMode::HardwareHud,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        self.hud_layout = compute_hardware_hud_layout(
            TOP_PILL_CANVAS_WIDTH,
            hud_target.width,
            hud_target.height,
            self.config.top_pill_layout_mode,
        );

        let drag_target = compute_morph_target(
            TopPillMode::DragOverActive,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        self.drag_over_layout = compute_drag_over_layout(
            TOP_PILL_CANVAS_WIDTH,
            drag_target.width,
            drag_target.height,
            self.config.top_pill_layout_mode,
        );

        let toast_target = compute_morph_target(
            TopPillMode::SystemToast,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        self.toast_layout = compute_toast_layout(
            TOP_PILL_CANVAS_WIDTH,
            toast_target.width,
            toast_target.height,
            self.config.top_pill_layout_mode,
        );

        let active_target = compute_morph_target(
            mode,
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        let content_progress = if mode == TopPillMode::Idle { 0.0 } else { 1.0 };
        if snap {
            self.animator.snap_target(active_target, content_progress);
        } else {
            self.animator.set_target(active_target, content_progress);
        }
        self.last_frame = Instant::now();
        self.dirty = true;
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
        let target = compute_morph_target(
            self.machine.mode(),
            self.idle_width,
            self.config.top_pill_size,
            self.config.top_pill_scale_percent,
            self.config.shape_profile,
            self.config.top_pill_layout_mode,
        );
        let pill = compute_morph_pill_rect(
            TOP_PILL_CANVAS_WIDTH,
            target.width,
            target.height,
            self.config.top_pill_layout_mode,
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
        self.media = self.core.media_snapshot();
        let thumb = if self.media.has_session {
            self.core.media_thumbnail_rgba()
        } else {
            None
        };
        self.graphics.sync_album_art(thumb.as_deref());
        self.recompute_layouts_and_targets(false);
    }

    fn sync_batteries_from_bridge(&mut self) {
        let next = self.core.battery_snapshot();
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
        self.notifications = self.core.notifications_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    fn handle_incoming_notification_from_bridge(&mut self) {
        let Some(notif) = self.core.take_incoming_notification() else {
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
        self.stash_items = self.core.stash_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    fn sync_clipboard_from_bridge(&mut self) {
        self.clipboard_items = self.core.clipboard_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    fn handle_hardware_hud_from_bridge(&mut self) {
        let Some(hud) = self.core.take_hardware_hud() else {
            return;
        };
        if !self.config.hardware_hud_enabled {
            return;
        }
        let action = self.machine.receive_hardware_hud(hud);
        if action != TimerAction::None {
            self.apply_timer_action(action);
            self.recompute_layouts_and_targets(false);
        }
    }

    fn handle_dropzone_feedback_from_bridge(&mut self) {
        let Some((title, subtitle)) = self.core.take_dropzone_feedback() else {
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
        self.dirty = true;
    }

    fn toggle_notch_live(&mut self) {
        self.config.top_pill_layout_mode = toggle_layout_mode(self.config.top_pill_layout_mode);
        let mon_rect = monitor_rect_for_window(self.hwnd);
        let (x, y, w, h) = compute_top_center_bounds(
            mon_rect.left,
            mon_rect.top,
            mon_rect.right - mon_rect.left,
            self.scale,
            self.config.top_pill_layout_mode,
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
        self.recompute_layouts_and_targets(false);
    }

    fn step_and_render(&mut self) {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        if self.animator.is_active() {
            self.animator.step(dt, self.reduced_motion);
            self.dirty = true;
        }
        self.render_if_dirty();
    }

    fn render_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let (pos_secs, dur_secs) = self.core.live_timeline_secs();
        let ratio = if self.seeking {
            self.seek_preview_ratio
        } else {
            progress_ratio(pos_secs, dur_secs)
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
            self.core.media_thumbnail_rgba()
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
            is_notch: self.config.top_pill_layout_mode == TopPillLayoutMode::Notch,
            mode: self.machine.mode(),
            active_tab: self.machine.active_tab,
            stash_filter: self.machine.stash_filter,
            pill_rect: self.current_pill_rect(),
            bottom_radius: self.animator.bottom_radius.position,
            expand_progress: self.animator.expand_progress.position,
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
            notification_access: self.core.notification_access_status(),
            notif_scroll_offset: self.notif_scroll_offset,
            stash_entries: &stash_entries,
            stash_scroll_offset: self.stash_scroll_offset,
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
            self.needs_gpu_trim = true;
        }
    }

    fn trim_gpu_if_idle(&mut self) {
        if self.needs_gpu_trim && !self.dirty && !self.animator.is_active() {
            self.graphics.trim_gpu_memory();
            self.needs_gpu_trim = false;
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
        )
    }

    fn handle_dpi_changed(&mut self, new_dpi: u32) {
        if new_dpi == 0 {
            return;
        }
        let next_scale = new_dpi as f32 / 96.0;
        self.scale = next_scale;
        let mon_rect = monitor_rect_for_window(self.hwnd);
        let (x, y, w, h) = compute_top_center_bounds(
            mon_rect.left,
            mon_rect.top,
            mon_rect.right - mon_rect.left,
            next_scale,
            self.config.top_pill_layout_mode,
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
    pub fn create() -> Result<Self, String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }

        let config = CoreBridge::load_startup_customization();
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

        let graphics = GraphicsEngine::new(hwnd, w, h, scale)?;
        let core = CoreBridge::start(hwnd, &config);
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
            needs_gpu_trim: false,
            last_frame: Instant::now(),
            clock_text: String::new(),
            date_time_text: String::new(),
            media: MediaState::default(),
            batteries: Vec::new(),
            had_initial_battery: false,
            notifications: NotificationsState::default(),
            notif_scroll_offset: 0,
            stash_items: Vec::new(),
            clipboard_items: Vec::new(),
            stash_scroll_offset: 0,
            pomodoro: PomodoroEngine::default(),
            machine: TopPillStateMachine::default(),
            idle_width,
            idle_layout,
            expanded_layout,
            alert_layout,
            incoming_layout,
            hud_layout,
            drag_over_layout,
            toast_layout,
            animator: PillAnimator::new(initial_target, anim_style),
            graphics,
            core,
            drop_target,
            outside_hook: None,
        });

        boxed.refresh_clock_strings();
        boxed.recompute_layouts_and_targets(true);

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = RegisterHotKey(hwnd, HOTKEY_QUIT_ID, MOD_CONTROL | MOD_ALT, b'Q' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT, b'P' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_THEME_ID, MOD_CONTROL | MOD_ALT, b'T' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_NOTCH_ID, MOD_CONTROL | MOD_ALT, b'N' as u32);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }

        let host = Self {
            hwnd,
            state: state_ptr,
        };
        host.render_if_dirty();
        host.trim_gpu_if_idle();
        Ok(host)
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).animator.is_active() }
    }

    pub fn step_and_render(&self) {
        unsafe { (*self.state).step_and_render() };
    }

    pub fn render_if_dirty(&self) {
        unsafe { (*self.state).render_if_dirty() };
    }

    pub fn trim_gpu_if_idle(&self) {
        unsafe { (*self.state).trim_gpu_if_idle() };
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
            ] {
                let _ = KillTimer(self.hwnd, timer_id);
            }
            for hotkey_id in [
                HOTKEY_QUIT_ID,
                HOTKEY_TOGGLE_ID,
                HOTKEY_THEME_ID,
                HOTKEY_NOTCH_ID,
            ] {
                let _ = UnregisterHotKey(self.hwnd, hotkey_id);
            }
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let mut boxed = Box::from_raw(self.state);
                boxed.uninstall_click_outside_hook();
                boxed.drop_target.unregister();
                boxed.core.shutdown();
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
                            && state.core.live_timeline_secs().1 > 0.0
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
                state.dirty = true;
                return LRESULT(0);
            }

            let target = state.hit_test_client_logical(lx, ly);
            let now_inside = target != HitTarget::Outside;
            if now_inside && !state.cursor_inside_pill {
                state.cursor_inside_pill = true;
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
                let (_, dur_secs) = state.core.live_timeline_secs();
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
                let (_, dur_secs) = state.core.live_timeline_secs();
                if dur_secs > 0.0 {
                    let target_ms = (ratio as f64 * dur_secs * 1000.0).round().max(0.0) as u64;
                    state.core.send_media_seek(target_ms);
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
                    let max_off = state
                        .notifications
                        .items
                        .len()
                        .saturating_sub(VISIBLE_LIST_ROWS);
                    let next = if wheel_delta > 0 {
                        state.notif_scroll_offset.saturating_sub(1)
                    } else {
                        (state.notif_scroll_offset + 1).min(max_off)
                    };
                    if next != state.notif_scroll_offset {
                        state.notif_scroll_offset = next;
                        state.recompute_layouts_and_targets(true);
                    }
                } else if on_stash_list {
                    let max_off = state
                        .filtered_stash_entries()
                        .len()
                        .saturating_sub(VISIBLE_LIST_ROWS);
                    let next = if wheel_delta > 0 {
                        state.stash_scroll_offset.saturating_sub(1)
                    } else {
                        (state.stash_scroll_offset + 1).min(max_off)
                    };
                    if next != state.stash_scroll_offset {
                        state.stash_scroll_offset = next;
                        state.recompute_layouts_and_targets(true);
                    }
                } else if state.expanded_layout.header_row.contains(lx, ly)
                    || !matches!(
                        state.machine.active_tab,
                        ActiveTab::Notifications | ActiveTab::Stash
                    )
                {
                    let step = if wheel_delta > 0 { -1 } else { 1 };
                    state.machine.active_tab = state.machine.active_tab.step(step);
                    if state.machine.active_tab == ActiveTab::Notifications
                        && state.notifications.unread_count > 0
                    {
                        state.notifications = state.core.mark_notifications_read();
                    }
                    state.recompute_layouts_and_targets(true);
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
                state.machine.active_tab = state.machine.active_tab.step(-1);
                if state.machine.active_tab == ActiveTab::Notifications
                    && state.notifications.unread_count > 0
                {
                    state.notifications = state.core.mark_notifications_read();
                }
                state.recompute_layouts_and_targets(true);
            } else if state.machine.is_expanded() && vk == VK_RIGHT.0 {
                state.machine.active_tab = state.machine.active_tab.step(1);
                if state.machine.active_tab == ActiveTab::Notifications
                    && state.notifications.unread_count > 0
                {
                    state.notifications = state.core.mark_notifications_read();
                }
                state.recompute_layouts_and_targets(true);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_QUIT_ID => PostQuitMessage(0),
                HOTKEY_TOGGLE_ID => {
                    let action = state.machine.toggle_manual_hotkey(
                        state.media.has_session,
                        state.pomodoro.phase,
                        state.pomodoro.is_running,
                    );
                    state.apply_timer_action(action);
                    state.recompute_layouts_and_targets(false);
                }
                HOTKEY_THEME_ID => state.cycle_theme_live(),
                HOTKEY_NOTCH_ID => state.toggle_notch_live(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_CLICK_OUTSIDE => {
            if state.machine.close_manual() {
                state.recompute_layouts_and_targets(false);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            state.handle_dpi_changed(new_dpi);
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let event = wparam.0 as u32;
            state.core.notify_power_changed();
            if event == PBT_APMRESUMEAUTOMATIC || event == PBT_APMRESUMESUSPEND {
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
                        state.core.add_dropped_files_async(paths);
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
            state.machine.active_tab = ActiveTab::Media;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::TabPomodoro => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.machine.active_tab = ActiveTab::Pomodoro;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::TabStash => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.machine.active_tab = ActiveTab::Stash;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::TabBattery => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.machine.active_tab = ActiveTab::Battery;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::TabNotifications => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.machine.active_tab = ActiveTab::Notifications;
            if state.notifications.unread_count > 0 {
                state.notifications = state.core.mark_notifications_read();
            }
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::MediaPrev => {
            if state.media.has_session {
                state.core.send_media_action(MediaAction::Previous);
            }
        }
        HitTarget::MediaPlayPause => {
            if state.media.has_session {
                state.core.send_media_action(MediaAction::PlayPause);
            }
        }
        HitTarget::MediaNext => {
            if state.media.has_session {
                state.core.send_media_action(MediaAction::Next);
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
            state.core.refresh_batteries_async();
        }
        HitTarget::NotifToggleDnd => {
            state.notifications = state.core.toggle_dnd();
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::NotifClearAll => {
            state.notifications = state.core.clear_all_notifications();
            state.notif_scroll_offset = 0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::NotifDismissRow(row_idx) => {
            let idx = state.notif_scroll_offset + row_idx;
            if let Some(id) = state.notifications.items.get(idx).map(|n| n.id.clone()) {
                state.notifications = state.core.dismiss_notification(&id);
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::StashFilterAll => {
            state.machine.stash_filter = StashFilter::All;
            state.stash_scroll_offset = 0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashFilterClipboard => {
            state.machine.stash_filter = StashFilter::Clipboard;
            state.stash_scroll_offset = 0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashFilterFiles => {
            state.machine.stash_filter = StashFilter::Files;
            state.stash_scroll_offset = 0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashClearUnpinned => {
            let (stash_items, clip_items) = state.core.clear_unpinned_stash_and_clipboard();
            state.stash_items = stash_items;
            state.clipboard_items = clip_items;
            state.stash_scroll_offset = 0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashRowCopy(row_idx) => {
            let idx = state.stash_scroll_offset + row_idx;
            let action = state
                .filtered_stash_entries()
                .get(idx)
                .map(|entry| match *entry {
                    StashListEntry::File(f) => (true, f.path.clone()),
                    StashListEntry::Clipboard(c) => (false, c.id.clone()),
                });
            if let Some((is_file, key)) = action {
                if is_file {
                    state.core.copy_stash_file_async(key);
                } else {
                    state.core.copy_clipboard_item_async(key);
                }
            }
        }
        HitTarget::StashRowPin(row_idx) => {
            let idx = state.stash_scroll_offset + row_idx;
            let clip_id = state
                .filtered_stash_entries()
                .get(idx)
                .and_then(|entry| match *entry {
                    StashListEntry::Clipboard(c) => Some(c.id.clone()),
                    StashListEntry::File(_) => None,
                });
            if let Some(id) = clip_id {
                state.clipboard_items = state.core.toggle_pin_clipboard_item(&id);
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::StashRowZip(row_idx) => {
            let idx = state.stash_scroll_offset + row_idx;
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.dropzone_zip_async(path);
            }
        }
        HitTarget::StashRowConvertPng(row_idx) => {
            let idx = state.stash_scroll_offset + row_idx;
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.dropzone_convert_png_async(path);
            }
        }
        HitTarget::StashRowReveal(row_idx) => {
            let idx = state.stash_scroll_offset + row_idx;
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.dropzone_reveal_async(path);
            }
        }
        HitTarget::StashRowDelete(row_idx) => {
            let idx = state.stash_scroll_offset + row_idx;
            let target = state
                .filtered_stash_entries()
                .get(idx)
                .map(|entry| match *entry {
                    StashListEntry::File(f) => (true, f.id.clone()),
                    StashListEntry::Clipboard(c) => (false, c.id.clone()),
                });
            if let Some((is_file, id)) = target {
                if is_file {
                    state.stash_items = state.core.remove_stash_item(&id);
                } else {
                    state.clipboard_items = state.core.delete_clipboard_item(&id);
                }
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::IncomingNotifOpen => {
            let action = state.machine.open_incoming_notification();
            state.apply_timer_action(action);
            if state.notifications.unread_count > 0 {
                state.notifications = state.core.mark_notifications_read();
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
}
