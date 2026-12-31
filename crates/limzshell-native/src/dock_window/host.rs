use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{
    MicrophoneStatus, QuickControlsState, ShellCustomizationConfig, SurfaceThemePreset,
};
use windows::Win32::Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, KillTimer, LoadCursorW, RegisterClassExW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE,
    SW_SHOWNOACTIVATE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::CoreBridge;
use crate::dock_graphics::DockGraphicsEngine;
use crate::dock_layout::{DockHitTarget, DockLayout, DockTooltipState};
use crate::dock_state::{
    dock_island_radius, local_today, BarPosition, CenterDockExpandMode, ControlCenterSubView,
    DockAnimator, DockExpandMode, DockHoverPreviewState, IdleAutoHideState, PendingPowerConfirm,
};
use crate::gpu::SharedGraphicsDevice;
use crate::spring::DockCenterAnchorSnapshot;
use crate::theme::ThemePalette;

use super::monitor::{
    compute_dock_window_bounds, monitor_rect_for_window, query_nominal_frame_dt_secs,
    query_reduced_motion, resolve_target_monitor_rect_and_scale,
};
use super::state::{ActiveSliderDrag, BottomDockState};
use super::wnd_proc::dock_wnd_proc;
use super::{
    CenterOverlaySyncResult, EmbeddedBodySnapshot, DOCK_CLASS_NAME, DOCK_WINDOW_TITLE,
    TIMER_IDLE_HIDE_ID, TIMER_IDLE_POLL_ID, TIMER_MIXER_POLL_ID, TIMER_PREVIEW_CLOSE_ID,
    TIMER_PREVIEW_OPEN_ID, TIMER_TOOLTIP_DWELL_ID,
};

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
        let (mon_rect, scale) = resolve_target_monitor_rect_and_scale(&config.target_monitor_id);
        let (x, y, w_px, h_px, logical_w) = compute_dock_window_bounds(mon_rect, scale, bar_pos);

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
            pending_display_change: false,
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
                    let (mon_rect, scale) =
                        resolve_target_monitor_rect_and_scale(&st.config.target_monitor_id);
                    st.core
                        .borrow()
                        .sync_work_area_for_layout(&st.config, mon_rect.into(), scale);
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
