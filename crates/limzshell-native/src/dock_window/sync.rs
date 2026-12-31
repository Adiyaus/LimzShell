use std::time::Instant;

use limzshell_core::models::SurfaceThemePreset;
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE,
};

use crate::bridge::{
    CORE_EVENT_AUDIO_OUTPUTS, CORE_EVENT_AUDIO_SESSIONS, CORE_EVENT_BT_LIST, CORE_EVENT_CAFFEINE,
    CORE_EVENT_DOCK_APPS, CORE_EVENT_FULLSCREEN, CORE_EVENT_HARDWARE_HUD, CORE_EVENT_MIC_STATUS,
    CORE_EVENT_NETWORK_RADIO, CORE_EVENT_PREVIEW_READY, CORE_EVENT_PRIVACY, CORE_EVENT_STATS,
    CORE_EVENT_WEATHER, CORE_EVENT_WIFI_LIST,
};
use crate::dock_graphics::DockRenderState;
use crate::dock_layout::{
    compute_dock_layout, slider_ratio_from_x, DockHitTarget, IslandMorphState,
};
use crate::dock_state::{
    local_today, BarPosition, ControlCenterSubView, DockExpandMode, PreviewTimerAction,
};
use crate::theme::ThemePalette;

use super::monitor::{compute_dock_window_bounds, resolve_target_monitor_rect_and_scale};
use super::state::{ActiveSliderDrag, BottomDockState};
use super::{
    SLIDER_DISPATCH_MIN_INTERVAL, TIMER_IDLE_HIDE_ID, TIMER_PREVIEW_CLOSE_ID, TIMER_PREVIEW_OPEN_ID,
};

impl BottomDockState {
    pub(super) fn recompute_layout(&mut self) {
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

    pub(super) fn apply_preview_action(&mut self, action: PreviewTimerAction) {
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

    pub(super) fn handle_slider_value_at_x(&mut self, lx: f32, force_dispatch: bool) {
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

    pub(super) fn sync_from_core_event(&mut self, kind: usize) {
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

    pub(super) fn apply_theme_live(&mut self, theme: SurfaceThemePreset) {
        self.config.surface_theme = theme;
        self.palette = ThemePalette::resolve(
            self.config.surface_theme,
            self.config.accent_color,
            self.config.border_style,
        );
        self.dirty = true;
    }

    pub(super) fn reposition_to_monitor(
        &mut self,
        mon_rect: windows::Win32::Foundation::RECT,
        scale: f32,
    ) {
        self.scale = if scale.is_finite() && scale > 0.25 {
            scale
        } else {
            1.0
        };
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
            .update_target_monitor(&self.config, mon_rect.into(), self.scale);
        self.last_region_sig.clear();
        self.sync_morph_targets(true);
        self.recompute_layout();
    }

    pub(super) fn reposition_and_resize(&mut self) {
        let (mon_rect, scale) =
            resolve_target_monitor_rect_and_scale(&self.config.target_monitor_id);
        self.reposition_to_monitor(mon_rect, scale);
    }

    pub(super) fn toggle_bar_position_live(&mut self) -> BarPosition {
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
        let (mon_rect, scale) =
            resolve_target_monitor_rect_and_scale(&self.config.target_monitor_id);
        let hide_tb = self.core.borrow().taskbar_settings().hide_taskbar;
        self.core.borrow_mut().save_and_apply_customization(
            &self.config,
            hide_tb,
            mon_rect.into(),
            scale,
        );
        next
    }

    pub(super) fn on_animation_wakeup(&mut self) {
        self.animation_just_woke = true;
        self.last_frame = Instant::now();
    }

    pub(super) fn step_animation(&mut self) {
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

    pub(super) fn render_if_dirty(&mut self) -> bool {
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
