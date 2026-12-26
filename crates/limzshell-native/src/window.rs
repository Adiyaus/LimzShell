use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::time::Instant;

use limzshell_core::models::MediaState;
use limzshell_core::services::media::{format_mm_ss, progress_ratio, MediaAction};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ScreenToClient, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, TrackMouseEvent, UnregisterHotKey, MOD_ALT, MOD_CONTROL, TME_LEAVE,
    TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, KillTimer, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, SystemParametersInfoW, GWLP_USERDATA, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST,
    IDC_ARROW, IDC_HAND, MA_NOACTIVATE, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
    SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_DESTROY, WM_DPICHANGED, WM_HOTKEY, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_POWERBROADCAST,
    WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{CoreBridge, CORE_EVENT_MEDIA, WM_APP_CORE_EVENT};
use crate::graphics::{GraphicsEngine, RenderState};
use crate::layout::{
    compute_expanded_layout, compute_idle_layout, compute_idle_width, compute_morph_pill_rect,
    hit_test_point, ExpandedLayout, HitTarget, IdleLayout, RectF,
};
use crate::spring::PillAnimator;
use crate::theme::{CANVAS_HEIGHT, CANVAS_WIDTH, TOP_MARGIN};

const CLASS_NAME: PCWSTR = w!("LimzShellNativeTopPill");
const WINDOW_TITLE: PCWSTR = w!("LimzShell Native Top Pill");
const TIMER_CLOCK_ID: usize = 1;
const HOTKEY_QUIT_ID: i32 = 1;
const HOTKEY_TOGGLE_ID: i32 = 2;
const WM_MOUSELEAVE: u32 = 0x02A3;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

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
) -> (i32, i32, u32, u32) {
    let safe_scale = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    let width = (CANVAS_WIDTH * safe_scale).round().max(1.0) as u32;
    let height = (CANVAS_HEIGHT * safe_scale).round().max(1.0) as u32;
    let margin = (TOP_MARGIN * safe_scale).round() as i32;
    let x = mon_left + (mon_width - width as i32) / 2;
    let y = mon_top + margin;
    (x, y, width, height)
}

struct TopPillState {
    hwnd: HWND,
    scale: f32,
    expanded: bool,
    reduced_motion: bool,
    tracking_mouse: bool,
    hovered: HitTarget,
    pressed: HitTarget,
    dirty: bool,
    needs_gpu_trim: bool,
    last_frame: Instant,
    clock_text: String,
    date_time_text: String,
    media: MediaState,
    idle_width: f32,
    idle_layout: IdleLayout,
    expanded_layout: ExpandedLayout,
    animator: PillAnimator,
    graphics: GraphicsEngine,
    core: CoreBridge,
}

impl TopPillState {
    fn current_pill_rect(&self) -> RectF {
        compute_morph_pill_rect(
            CANVAS_WIDTH,
            self.animator.width.position,
            self.animator.height.position,
        )
    }

    fn set_expanded(&mut self, expanded: bool) {
        if self.expanded == expanded {
            return;
        }
        self.expanded = expanded;
        self.hovered = HitTarget::Outside;
        self.pressed = HitTarget::Outside;
        self.animator.set_state(expanded, self.idle_width);
        self.last_frame = Instant::now();
        self.dirty = true;
        self.schedule_clock_timer();
    }

    fn toggle_expanded(&mut self) {
        self.set_expanded(!self.expanded);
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
            "{weekday}, {month} {}  {:02}:{:02}",
            st.wDay, st.wHour, st.wMinute
        );
    }

    fn schedule_clock_timer(&self) {
        let interval_ms = if self.expanded && self.media.has_session && self.media.is_playing {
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
        let next_label = if self.media.has_session && !self.media.title.is_empty() {
            Some(self.media.title.as_str())
        } else {
            None
        };
        let next_idle_w = compute_idle_width(next_label);
        if (next_idle_w - self.idle_width).abs() > 0.5 {
            self.idle_width = next_idle_w;
            if let Ok(layout) = compute_idle_layout(CANVAS_WIDTH, self.idle_width) {
                self.idle_layout = layout;
            }
            if !self.expanded {
                self.animator.set_state(false, self.idle_width);
                self.last_frame = Instant::now();
            }
        }
        self.dirty = true;
        self.schedule_clock_timer();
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
        let ratio = progress_ratio(pos_secs, dur_secs);
        let time_text = if self.media.has_session && dur_secs > 0.0 {
            format!("{} / {}", format_mm_ss(pos_secs), format_mm_ss(dur_secs))
        } else {
            String::from("--:-- / --:--")
        };
        let source_app = self.media.source_app.as_deref().unwrap_or("");
        let state = RenderState {
            pill_rect: self.current_pill_rect(),
            pill_radius: self.animator.radius.position,
            expand_progress: self.animator.expand_progress.position,
            clock_text: &self.clock_text,
            date_time_text: &self.date_time_text,
            media_title: &self.media.title,
            media_artist: &self.media.artist,
            source_app,
            has_session: self.media.has_session,
            is_playing: self.media.is_playing,
            progress_ratio: ratio,
            time_text: &time_text,
            hovered: self.hovered,
            pressed: self.pressed,
            idle_layout: &self.idle_layout,
            expanded_layout: &self.expanded_layout,
        };
        if self.graphics.render(&state).is_ok() {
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
            self.expanded,
            Some(&self.expanded_layout),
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
        );
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w as i32, h as i32, SWP_NOACTIVATE);
        }

        let idle_width = compute_idle_width(None);
        let idle_layout = compute_idle_layout(CANVAS_WIDTH, idle_width)?;
        let expanded_layout = compute_expanded_layout(CANVAS_WIDTH)?;
        let graphics = GraphicsEngine::new(hwnd, w, h, scale)?;
        let core = CoreBridge::start(hwnd);

        let mut boxed = Box::new(TopPillState {
            hwnd,
            scale,
            expanded: false,
            reduced_motion: query_reduced_motion(),
            tracking_mouse: false,
            hovered: HitTarget::Outside,
            pressed: HitTarget::Outside,
            dirty: true,
            needs_gpu_trim: false,
            last_frame: Instant::now(),
            clock_text: String::new(),
            date_time_text: String::new(),
            media: MediaState::default(),
            idle_width,
            idle_layout,
            expanded_layout,
            animator: PillAnimator::new(idle_width),
            graphics,
            core,
        });

        boxed.refresh_clock_strings();
        boxed.schedule_clock_timer();

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = RegisterHotKey(hwnd, HOTKEY_QUIT_ID, MOD_CONTROL | MOD_ALT, b'Q' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT, b'P' as u32);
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
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_CLOCK_ID);
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_QUIT_ID);
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_TOGGLE_ID);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
            if !self.state.is_null() {
                let mut boxed = Box::from_raw(self.state);
                boxed.core.shutdown();
                self.state = null_mut();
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
                let disabled_media_btn = !state.media.has_session
                    && matches!(
                        state.hovered,
                        HitTarget::Prev | HitTarget::PlayPause | HitTarget::Next
                    );
                let cursor_id = if state.hovered == HitTarget::Outside || disabled_media_btn {
                    IDC_ARROW
                } else {
                    IDC_HAND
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
            let target =
                state.hit_test_client_logical(cx as f32 / state.scale, cy as f32 / state.scale);
            if target != state.hovered {
                state.hovered = target;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            if state.hovered != HitTarget::Outside || state.pressed != HitTarget::Outside {
                state.hovered = HitTarget::Outside;
                state.pressed = HitTarget::Outside;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target =
                state.hit_test_client_logical(cx as f32 / state.scale, cy as f32 / state.scale);
            if target != state.pressed {
                state.pressed = target;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target =
                state.hit_test_client_logical(cx as f32 / state.scale, cy as f32 / state.scale);
            let was_pressed = state.pressed;
            state.pressed = HitTarget::Outside;
            state.dirty = true;

            if target == was_pressed {
                match target {
                    HitTarget::Prev => state.core.send_media_action(MediaAction::Previous),
                    HitTarget::PlayPause => state.core.send_media_action(MediaAction::PlayPause),
                    HitTarget::Next => state.core.send_media_action(MediaAction::Next),
                    HitTarget::Close => state.set_expanded(false),
                    HitTarget::PillBody => state.toggle_expanded(),
                    HitTarget::Outside => {}
                }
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
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && state.expanded {
                state.set_expanded(false);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_QUIT_ID => PostQuitMessage(0),
                HOTKEY_TOGGLE_ID => state.toggle_expanded(),
                _ => {}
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
            if wparam.0 == TIMER_CLOCK_ID {
                state.refresh_clock_strings();
                state.schedule_clock_timer();
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_APP_CORE_EVENT => {
            if wparam.0 == CORE_EVENT_MEDIA {
                state.sync_media_from_bridge();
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
    fn compute_top_center_bounds_handles_100_125_150_dpi_and_negative_origin() {
        assert_eq!(
            compute_top_center_bounds(0, 0, 1920, 1.0),
            (730, 4, 460, 190)
        );
        assert_eq!(
            compute_top_center_bounds(0, 0, 1920, 1.25),
            (672, 5, 575, 238)
        );
        assert_eq!(
            compute_top_center_bounds(-2560, 100, 2560, 1.5),
            (-1625, 106, 690, 285)
        );
    }
}
