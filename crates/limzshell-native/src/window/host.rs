use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{
    MediaState, NotificationsState, ShellCustomizationConfig, SurfaceThemePreset,
};
use windows::Win32::Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, KillTimer, LoadCursorW, RegisterClassExW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNOACTIVATE, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::CoreBridge;
use crate::dock_state::{dock_resting_height, BarPosition};
use crate::dock_window::{
    query_nominal_frame_dt_secs, query_reduced_motion, resolve_target_monitor_rect_and_scale,
};
use crate::drop_target::DropTargetGuard;
use crate::gpu::SharedGraphicsDevice;
use crate::graphics::GraphicsEngine;
use crate::layout::{
    compute_alert_layout, compute_drag_over_layout, compute_expanded_layout,
    compute_hardware_hud_layout, compute_idle_layout, compute_idle_width,
    compute_incoming_notif_layout, compute_toast_layout, HitTarget,
};
use crate::pomodoro::{stop_completion_chime, PomodoroEngine};
use crate::spring::PillAnimator;
use crate::state_machine::{
    compute_morph_target, resolve_shape_radius, ActiveTab, ExpandedContentContext,
    TabWheelAccumulator, TopPillMode, TopPillStateMachine, TOP_PILL_CANVAS_WIDTH,
};
use crate::theme::ThemePalette;

use super::region::{compute_pill_window_bounds, GpuTrimScheduler};
use super::state::TopPillState;
use super::wnd_proc::wnd_proc;
use super::{
    CLASS_NAME, HOTKEY_DOCK_LAYOUT_ID, HOTKEY_QUIT_ID, HOTKEY_SEARCH_ID, HOTKEY_SETTINGS_ID,
    HOTKEY_THEME_ID, HOTKEY_TOGGLE_ID, TIMER_CLOCK_ID, TIMER_GPU_TRIM_ID, TIMER_HOVER_COLLAPSE_ID,
    TIMER_HOVER_EXPAND_ID, TIMER_HUD_EXPIRE_ID, TIMER_NOTIF_EXPIRE_ID, TIMER_POMODORO_TICK_ID,
    TIMER_TOAST_EXPIRE_ID, VK_OEM_COMMA_U32, WINDOW_TITLE,
};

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
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW failed"));
        }

        let bar_position = BarPosition::from_config(&config);
        let (mon_rect, scale) = resolve_target_monitor_rect_and_scale(&config.target_monitor_id);
        let (x, y, w, h) = compute_pill_window_bounds(mon_rect, None, scale, bar_position);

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

        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w as i32, h as i32, SWP_NOACTIVATE);
        }

        let idle_width = compute_idle_width(
            false,
            false,
            false,
            false,
            config.bottom_dock_size,
            config.bottom_dock_scale_percent,
        );
        let row_h = dock_resting_height(config.bottom_dock_size, config.bottom_dock_scale_percent);
        let row_r = resolve_shape_radius(config.shape_profile, row_h * 0.5, false).min(row_h * 0.5);
        let mut initial_target = compute_morph_target(
            TopPillMode::Idle,
            idle_width,
            config.bottom_dock_size,
            config.bottom_dock_scale_percent,
            config.shape_profile,
            ExpandedContentContext::default(),
        );
        initial_target.height = row_h;
        initial_target.top_radius = row_r;
        initial_target.bottom_radius = row_r;

        let idle_layout = compute_idle_layout(
            TOP_PILL_CANVAS_WIDTH,
            initial_target.width,
            initial_target.height,
            false,
            false,
            false,
            false,
            bar_position,
        )?;
        let exp_target = compute_morph_target(
            TopPillMode::ManualExpanded {
                pinned_manual: true,
            },
            idle_width,
            config.bottom_dock_size,
            config.bottom_dock_scale_percent,
            config.shape_profile,
            ExpandedContentContext::default(),
        );
        let expanded_layout = compute_expanded_layout(
            TOP_PILL_CANVAS_WIDTH,
            exp_target.width,
            exp_target.height,
            bar_position,
            ActiveTab::Media,
            0,
            0,
            &[],
        )?;
        let alert_layout = compute_alert_layout(TOP_PILL_CANVAS_WIDTH, 382.0, 92.0, bar_position);
        let incoming_layout =
            compute_incoming_notif_layout(TOP_PILL_CANVAS_WIDTH, 384.0, 78.0, bar_position);
        let hud_layout =
            compute_hardware_hud_layout(TOP_PILL_CANVAS_WIDTH, 304.0, 48.0, bar_position);
        let drag_over_layout =
            compute_drag_over_layout(TOP_PILL_CANVAS_WIDTH, 368.0, 104.0, bar_position);
        let toast_layout = compute_toast_layout(TOP_PILL_CANVAS_WIDTH, 360.0, 92.0, bar_position);

        let graphics = GraphicsEngine::new(Rc::clone(&gpu), hwnd, w, h, scale)?;
        let drop_target = DropTargetGuard::register(hwnd);
        let anim_style = config.animation_style;

        let mut boxed = Box::new(TopPillState {
            hwnd,
            scale,
            target_monitor_rect: mon_rect,
            config,
            palette,
            reduced_motion: query_reduced_motion(),
            tracking_mouse: false,
            cursor_inside_pill: false,
            hovered: HitTarget::Outside,
            hovered_tab_edge: None,
            tab_wheel: TabWheelAccumulator::default(),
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
            bar_position,
            pill_anchor_x_dip: None,
            last_window_pos: None,
            fullscreen_hidden: false,
            idle_hidden: false,
            suppress_hardware_hud: false,
            pending_theme_sync: None,
            pending_dock_layout_cycle: false,
            pending_toggle_search: false,
            pending_toggle_settings: false,
            pending_display_change: false,
        });

        boxed.refresh_clock_strings();
        boxed.recompute_layouts_and_targets(true);
        boxed.sync_window_region();

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            // Register HWND after GWLP_USERDATA is live and pull current media immediately to close startup race.
            (*state_ptr).core.borrow().register_top_pill_hwnd(hwnd);
            (*state_ptr).sync_media_from_bridge();
            let _ = RegisterHotKey(hwnd, HOTKEY_QUIT_ID, MOD_CONTROL | MOD_ALT, b'Q' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_CONTROL | MOD_ALT, b'P' as u32);
            let _ = RegisterHotKey(hwnd, HOTKEY_THEME_ID, MOD_CONTROL | MOD_ALT, b'T' as u32);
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

    pub fn take_pending_display_change(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_display_change;
            st.pending_display_change = false;
            val
        }
    }

    pub fn reposition_to_monitor(&self, mon_rect: RECT, scale: f32) {
        unsafe {
            (*self.state).reposition_to_monitor(mon_rect, scale);
        }
    }

    pub fn apply_customization_live(&self, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            let next_pos = BarPosition::from_config(config);
            let pos_changed = st.bar_position != next_pos;
            st.bar_position = next_pos;
            st.config = config.clone();
            st.handle_fullscreen_from_bridge();
            st.palette = ThemePalette::resolve(
                st.config.surface_theme,
                st.config.accent_color,
                st.config.border_style,
            );
            if pos_changed {
                let _ = st.machine.close_manual();
                st.reposition_window();
                st.recompute_layouts_and_targets(true);
            } else {
                st.recompute_layouts_and_targets(false);
            }
            st.sync_window_region();
            st.dirty = true;
        }
    }

    pub fn set_bar_position(&self, bar_position: BarPosition) {
        unsafe {
            let st = &mut *self.state;
            if st.bar_position != bar_position {
                st.bar_position = bar_position;
                bar_position.apply_to_config(&mut st.config);
                let _ = st.machine.close_manual();
                st.reposition_window();
                st.recompute_layouts_and_targets(true);
                st.sync_window_visibility();
            }
        }
    }

    pub fn current_live_width_dip(&self) -> f32 {
        unsafe { (*self.state).animator.width.position }
    }

    pub fn is_expanded_or_banner(&self) -> bool {
        unsafe { (*self.state).machine.mode() != TopPillMode::Idle }
    }

    pub fn is_interactive_expanded(&self) -> bool {
        unsafe { (*self.state).machine.is_interactive_expanded() }
    }

    pub fn set_hardware_hud_suppressed(&self, suppressed: bool) {
        unsafe {
            (*self.state).suppress_hardware_hud = suppressed;
        }
    }

    pub fn is_cursor_inside(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            if st.fullscreen_hidden || st.idle_hidden {
                st.cursor_inside_pill = false;
                return false;
            }
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_err() || !ScreenToClient(st.hwnd, &mut pt).as_bool() {
                return false;
            }
            let lx = pt.x as f32 / st.scale;
            let ly = pt.y as f32 / st.scale;
            let inside = st.current_pill_rect().inflated(2.0, 2.0).contains(lx, ly);
            st.cursor_inside_pill = inside;
            if !inside {
                st.tracking_mouse = false;
            }
            inside
        }
    }

    pub fn collapse_if_expanded(&self) {
        unsafe {
            let st = &mut *self.state;
            if st.machine.close_manual() {
                st.recompute_layouts_and_targets(false);
            }
        }
    }

    pub fn sync_pill_anchor_x(
        &self,
        center_x_dip: f32,
        hide_offset_y_dip: f32,
        idle_hidden: bool,
        raise_above_dock: bool,
    ) {
        unsafe {
            let st = &mut *self.state;
            st.pill_anchor_x_dip = Some(center_x_dip);
            if st.idle_hidden != idle_hidden {
                st.idle_hidden = idle_hidden;
                st.sync_window_region();
            }
            let mon_rect = st.target_monitor_rect;
            let (x, base_y, _, _) =
                compute_pill_window_bounds(mon_rect, Some(center_x_dip), st.scale, st.bar_position);
            let offset_px = (hide_offset_y_dip * st.scale).round() as i32;
            let y = match st.bar_position {
                BarPosition::Top => base_y - offset_px,
                BarPosition::Bottom => base_y + offset_px,
            };
            let moved = st.last_window_pos != Some((x, y));
            if moved || raise_above_dock {
                st.last_window_pos = Some((x, y));
                let flags = if raise_above_dock {
                    SWP_NOACTIVATE | SWP_NOSIZE
                } else {
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER
                };
                let _ = SetWindowPos(st.hwnd, HWND_TOPMOST, x, y, 0, 0, flags);
                if st.machine.is_expanded() {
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
