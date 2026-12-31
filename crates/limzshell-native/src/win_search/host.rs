use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::size_of;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{ShellCustomizationConfig, SurfaceThemePreset};
use limzshell_core::services::controls::PowerAction;
use windows::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, KillTimer, LoadCursorW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST,
    IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SW_HIDE, WA_INACTIVE, WM_ACTIVATE,
    WM_CHAR, WM_DESTROY, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_TIMER, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_INSTALLED_APPS, CORE_EVENT_WIN_SEARCH_TOGGLE, WM_APP_CORE_EVENT,
};
use crate::dock_state::PendingPowerConfirm;
use crate::dock_window::{resolve_target_monitor_rect_and_scale, EmbeddedBodySnapshot};
use crate::gpu::{ensure_lazy_window_surface, SharedGraphicsDevice};
use crate::spring::{DockCenterAnchorSnapshot, OverlayMorphState};
use crate::theme::ThemePalette;
use crate::window::decode_lparam_coords;

use super::list::{apply_query_backspace, apply_query_insert_char, FlatAzEntry};
use super::render::SearchFormats;
use super::state::{SearchHit, WinSearchState};
use super::{
    AZ_LETTERS, SEARCH_CANVAS_HEIGHT_DIP, SEARCH_CANVAS_WIDTH_DIP, SEARCH_CLASS_NAME,
    SEARCH_WINDOW_TITLE, TIMER_SEARCH_CARET_ID, WM_DISPLAYCHANGE,
};

pub struct WinSearchHost {
    hwnd: HWND,
    state: *mut WinSearchState,
}

impl WinSearchHost {
    pub fn create(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        core: Rc<RefCell<CoreBridge>>,
        config: &ShellCustomizationConfig,
    ) -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }
            .map_err(|e| format!("LoadCursorW failed: {e}"))?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(search_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: SEARCH_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW(WinSearch) failed"));
        }

        let (_, scale) = resolve_target_monitor_rect_and_scale(&config.target_monitor_id);
        let w_px = (SEARCH_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (SEARCH_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                SEARCH_CLASS_NAME,
                SEARCH_WINDOW_TITLE,
                WS_POPUP,
                0,
                0,
                w_px as i32,
                h_px as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW(WinSearch) failed: {e}"))?;

        let formats = {
            let dev = gpu.borrow();
            SearchFormats {
                input: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    14.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                section: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                item: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    12.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                small: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                center_small: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                trailing_small: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                calc_value: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    16.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                rail: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    9.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                monogram: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    12.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
            }
        };

        core.borrow().register_win_search_hwnd(hwnd);
        core.borrow().refresh_installed_apps_async();

        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );
        let state_ptr = Box::into_raw(Box::new(WinSearchState {
            hwnd,
            scale,
            prev_foreground: None,
            palette,
            gpu,
            surface: None,
            formats,
            core,
            icon_bitmaps: HashMap::new(),
            apps: Vec::new(),
            launch_stats: Vec::new(),
            frequent_indices: Vec::new(),
            flat_az: Vec::new(),
            filtered_indices: Vec::new(),
            calc_result: None,
            query: String::new(),
            cursor_pos: 0,
            caret_visible: true,
            selected_row: 0,
            scroll_offset: 0,
            hovered: SearchHit::None,
            power_confirm: PendingPowerConfirm::None,
            morph: OverlayMorphState::default(),
            anchor_monitor_rect: RECT::default(),
            win_y_px: 0,
            last_win_x_px: None,
            last_win_y_px: None,
            embedded_w: 0.0,
            embedded_h: 0.0,
            embedded_alpha: 0.0,
            capsule_center_x: SEARCH_CANVAS_WIDTH_DIP * 0.5,
            last_frame: Instant::now(),
            last_region_sig: Vec::new(),
            pending_toggle_request: false,
            dirty: false,
        }));
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }

        Ok(Self {
            hwnd,
            state: state_ptr,
        })
    }

    pub fn open_from_dock(&self, anchor: DockCenterAnchorSnapshot) {
        unsafe { (*self.state).open_from_dock(anchor) };
    }

    pub fn close_animated(&self, restore_focus: bool) {
        unsafe { (*self.state).begin_close(restore_focus) };
    }

    pub fn force_hide_immediate(&self) {
        unsafe { (*self.state).force_hide_immediate() };
    }

    pub fn is_open_or_opening(&self) -> bool {
        unsafe { (*self.state).morph.is_open_or_opening() }
    }

    pub fn sync_embedded_body(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe { (*self.state).sync_embedded_body(body) };
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).morph.is_visible() }
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).morph.is_animating() }
    }

    pub fn take_pending_toggle_request(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let req = st.pending_toggle_request;
            st.pending_toggle_request = false;
            req
        }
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

    pub fn apply_theme_live(&self, theme: SurfaceThemePreset, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            st.palette = ThemePalette::resolve(theme, config.accent_color, config.border_style);
            if st.morph.is_visible() {
                st.dirty = true;
            }
        }
    }

    pub fn apply_customization_live(&self, config: &ShellCustomizationConfig) {
        self.apply_theme_live(config.surface_theme, config);
    }

    pub fn sync_target_monitor(&self, mon_rect: RECT, scale: f32) {
        unsafe {
            let st = &mut *self.state;
            let next_scale = if scale.is_finite() && scale > 0.25 {
                scale
            } else {
                1.0
            };
            st.anchor_monitor_rect = mon_rect;
            st.scale = next_scale;
            if st.surface.is_some() {
                let w_px = (SEARCH_CANVAS_WIDTH_DIP * next_scale).round().max(1.0) as u32;
                let h_px = (SEARCH_CANVAS_HEIGHT_DIP * next_scale).round().max(1.0) as u32;
                let _ = SetWindowPos(
                    st.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    w_px as i32,
                    h_px as i32,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                );
                if ensure_lazy_window_surface(
                    &mut st.surface,
                    &st.gpu,
                    st.hwnd,
                    true,
                    w_px,
                    h_px,
                    next_scale,
                ) {
                    st.icon_bitmaps.clear();
                }
                st.last_region_sig.clear();
                if st.morph.is_visible() {
                    st.sync_window_region();
                    st.dirty = true;
                }
            }
        }
    }
}

impl Drop for WinSearchHost {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SEARCH_CARET_ID);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let _ = Box::from_raw(self.state);
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn search_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WinSearchState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_APP_CORE_EVENT => {
            match wparam.0 {
                CORE_EVENT_WIN_SEARCH_TOGGLE => {
                    // Defer to main.rs so Center Apps Dock anchor & same-VBlank swap stay coordinated.
                    st.pending_toggle_request = true;
                }
                CORE_EVENT_INSTALLED_APPS => {
                    st.apps = st.core.borrow().installed_apps_snapshot();
                    st.launch_stats = st.core.borrow().launch_stats_snapshot();
                    st.rebuild_views();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && st.morph.is_open_or_opening() {
                st.begin_close(false);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SEARCH_CARET_ID && st.morph.is_open_or_opening() {
                st.caret_visible = !st.caret_visible;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if !st.morph.is_open_or_opening() {
                return LRESULT(0);
            }
            let code = wparam.0 as u32;
            if let Some(ch) = char::from_u32(code) {
                if !ch.is_control() {
                    apply_query_insert_char(&mut st.query, &mut st.cursor_pos, ch);
                    st.caret_visible = true;
                    st.rebuild_views();
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if !st.morph.is_open_or_opening() {
                return LRESULT(0);
            }
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if vk == VK_ESCAPE.0 {
                st.begin_close(true);
            } else if vk == VK_RETURN.0 {
                st.launch_selected_row();
            } else if vk == VK_BACK.0 {
                apply_query_backspace(&mut st.query, &mut st.cursor_pos, ctrl);
                st.caret_visible = true;
                st.rebuild_views();
            } else if vk == VK_DELETE.0 {
                let len = st.query.chars().count();
                if st.cursor_pos < len {
                    let mut chars: Vec<char> = st.query.chars().collect();
                    chars.remove(st.cursor_pos);
                    st.query = chars.into_iter().collect();
                    st.rebuild_views();
                }
            } else if vk == VK_LEFT.0 {
                st.cursor_pos = st.cursor_pos.saturating_sub(1);
                st.caret_visible = true;
                st.dirty = true;
            } else if vk == VK_RIGHT.0 {
                st.cursor_pos = (st.cursor_pos + 1).min(st.query.chars().count());
                st.caret_visible = true;
                st.dirty = true;
            } else if vk == VK_HOME.0 {
                st.cursor_pos = 0;
                st.dirty = true;
            } else if vk == VK_END.0 || (ctrl && vk == 0x41) {
                st.cursor_pos = st.query.chars().count();
                st.dirty = true;
            } else if vk == VK_DOWN.0 {
                let total = st.total_list_rows();
                if total > 0 {
                    st.selected_row = (st.selected_row + 1).min(total - 1);
                    let cap = st.visible_list_capacity();
                    if st.selected_row >= st.scroll_offset + cap {
                        st.scroll_offset = st.selected_row + 1 - cap;
                    }
                    st.dirty = true;
                }
            } else if vk == VK_UP.0 {
                st.selected_row = st.selected_row.saturating_sub(1);
                if st.selected_row < st.scroll_offset {
                    st.scroll_offset = st.selected_row;
                }
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let hit = st.hit_test(cx as f32 / st.scale, cy as f32 / st.scale);
            if hit != st.hovered {
                st.hovered = hit;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP => {
            if msg == WM_LBUTTONUP {
                let (cx, cy) = decode_lparam_coords(lparam);
                let hit = st.hit_test(cx as f32 / st.scale, cy as f32 / st.scale);
                match hit {
                    SearchHit::ClearBtn => {
                        st.query.clear();
                        st.cursor_pos = 0;
                        st.rebuild_views();
                    }
                    SearchHit::CalcResult => {
                        st.copy_calc_result_and_close();
                    }
                    SearchHit::FreqApp(i) => {
                        if let Some(&idx) = st.frequent_indices.get(i) {
                            st.launch_app_by_index(idx);
                        }
                    }
                    SearchHit::ListRow(vis_i) => {
                        if st.query.trim().is_empty() {
                            let abs_i = st.scroll_offset + vis_i;
                            if let Some(FlatAzEntry::App(idx)) = st.flat_az.get(abs_i) {
                                st.launch_app_by_index(*idx);
                            }
                        } else {
                            let app_scroll = if st.calc_result.is_some() {
                                st.scroll_offset.saturating_sub(1)
                            } else {
                                st.scroll_offset
                            };
                            if let Some(&idx) = st.filtered_indices.get(app_scroll + vis_i) {
                                st.launch_app_by_index(idx);
                            }
                        }
                    }
                    SearchHit::AzLetter(i) => {
                        if let Some(&ch) = AZ_LETTERS.get(i) {
                            st.jump_to_az_letter(ch);
                        }
                    }
                    SearchHit::PowerLock => {
                        st.core
                            .borrow()
                            .execute_power_action_async(PowerAction::Lock);
                        st.begin_close(false);
                    }
                    SearchHit::PowerSleep => {
                        st.core
                            .borrow()
                            .execute_power_action_async(PowerAction::Sleep);
                        st.begin_close(false);
                    }
                    SearchHit::PowerRestart => {
                        st.power_confirm = PendingPowerConfirm::Restart;
                        st.dirty = true;
                    }
                    SearchHit::PowerShutdown => {
                        st.power_confirm = PendingPowerConfirm::Shutdown;
                        st.dirty = true;
                    }
                    SearchHit::PowerConfirmYes => {
                        let act = match st.power_confirm {
                            PendingPowerConfirm::Restart => Some(PowerAction::Restart),
                            PendingPowerConfirm::Shutdown => Some(PowerAction::Shutdown),
                            PendingPowerConfirm::None => None,
                        };
                        if let Some(a) = act {
                            st.core.borrow().execute_power_action_async(a);
                        }
                        st.begin_close(false);
                    }
                    SearchHit::PowerConfirmCancel => {
                        st.power_confirm = PendingPowerConfirm::None;
                        st.dirty = true;
                    }
                    SearchHit::None => {}
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            let max_s = st
                .total_list_rows()
                .saturating_sub(st.visible_list_capacity());
            if delta < 0 {
                st.scroll_offset = (st.scroll_offset + 2).min(max_s);
            } else {
                st.scroll_offset = st.scroll_offset.saturating_sub(2);
            }
            st.dirty = true;
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if new_dpi > 0 {
                st.scale = (new_dpi as f32 / 96.0).clamp(0.5, 4.0);
                if st.morph.is_visible() {
                    st.dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if st.morph.is_visible() {
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
