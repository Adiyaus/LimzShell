use std::time::{Instant, SystemTime, UNIX_EPOCH};

use limzshell_core::events::HardwareHudKind;
use limzshell_core::services::media::format_mm_ss;
use limzshell_core::services::updater::UpdaterPhase;
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE,
};

use crate::graphics::RenderState;
use crate::layout::{hit_test_point, hit_test_tab_scroll_edge_zone, max_list_scroll_y, HitTarget};
use crate::pomodoro::play_completion_chime;
use crate::state_machine::{
    detect_battery_toast_event, ActiveTab, PillToastKind, PillToastPayload, PomodoroAlertPayload,
    TimerAction, TopPillMode,
};
use crate::theme::{cycle_surface_theme, ThemePalette};

use super::region::compute_pill_window_bounds;
use super::state::{collect_filtered_stash_entries, TopPillState};

impl TopPillState {
    pub(super) fn sync_media_from_bridge(&mut self) {
        self.media = self.core.borrow().media_snapshot();
        let thumb = if self.media.has_session {
            self.core.borrow().media_thumbnail_rgba()
        } else {
            None
        };
        self.graphics.sync_album_art(thumb.as_deref());
        self.recompute_layouts_and_targets(false);
    }

    pub(super) fn sync_batteries_from_bridge(&mut self) {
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

    pub(super) fn sync_notifications_from_bridge(&mut self) {
        self.notifications = self.core.borrow().notifications_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    pub(super) fn handle_incoming_notification_from_bridge(&mut self) {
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

    pub(super) fn sync_stash_from_bridge(&mut self) {
        self.stash_items = self.core.borrow().stash_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    pub(super) fn sync_clipboard_from_bridge(&mut self) {
        self.clipboard_items = self.core.borrow().clipboard_snapshot();
        self.recompute_layouts_and_targets(false);
    }

    pub(super) fn handle_hardware_hud_from_bridge(&mut self) {
        let Some(hud) = self.core.borrow().take_hardware_hud() else {
            return;
        };
        if !self.config.hardware_hud_enabled || self.suppress_hardware_hud {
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

    pub(super) fn handle_dropzone_feedback_from_bridge(&mut self) {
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

    pub(super) fn handle_updater_from_bridge(&mut self) {
        let status = self.core.borrow().updater_status_snapshot();
        if let UpdaterPhase::UpdateAvailable { latest_version, .. } = status.phase {
            let action = self.machine.receive_system_toast(PillToastPayload {
                kind: PillToastKind::DropzoneAction,
                title: format!("Update v{latest_version} Available"),
                subtitle: String::from("Open Settings -> Behavior to install"),
                percentage: None,
            });
            if action != TimerAction::None {
                self.apply_timer_action(action);
                self.recompute_layouts_and_targets(false);
            }
        }
    }

    pub(super) fn handle_pomodoro_tick(&mut self) {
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

    pub(super) fn cycle_theme_live(&mut self) {
        self.config.surface_theme = cycle_surface_theme(self.config.surface_theme);
        self.palette = ThemePalette::resolve(
            self.config.surface_theme,
            self.config.accent_color,
            self.config.border_style,
        );
        self.pending_theme_sync = Some(self.config.surface_theme);
        self.dirty = true;
    }

    pub(super) fn sync_window_visibility(&mut self) {
        let hide = self.fullscreen_hidden;
        unsafe {
            let _ = ShowWindow(self.hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
        }
        self.sync_window_region();
    }

    pub(super) fn handle_fullscreen_from_bridge(&mut self) {
        let fs = self.core.borrow().fullscreen_snapshot();
        let next_hidden = self.config.auto_hide_pill_in_fullscreen && fs.is_fullscreen;
        if self.fullscreen_hidden != next_hidden {
            self.fullscreen_hidden = next_hidden;
            if next_hidden {
                let _ = self.machine.close_manual();
                self.hovered_tab_edge = None;
                self.tab_wheel.reset();
                self.sync_click_outside_hook();
            }
            self.sync_window_visibility();
        }
    }

    pub(super) fn reposition_to_monitor(&mut self, mon_rect: RECT, scale: f32) {
        let next_scale = if scale.is_finite() && scale > 0.25 {
            scale
        } else {
            1.0
        };
        let scale_changed = (self.scale - next_scale).abs() > 0.001;
        self.target_monitor_rect = mon_rect;
        self.scale = next_scale;
        let (x, y, w, h) = compute_pill_window_bounds(
            mon_rect,
            self.pill_anchor_x_dip,
            next_scale,
            self.bar_position,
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
        if scale_changed {
            let _ = self.graphics.resize(w, h, next_scale);
        }
        self.last_region_sig.clear();
        self.sync_window_region();
        self.sync_click_outside_hook();
        self.dirty = true;
    }

    pub(super) fn reposition_window(&mut self) {
        let mon_rect = self.target_monitor_rect;
        let (x, y, w, h) = compute_pill_window_bounds(
            mon_rect,
            self.pill_anchor_x_dip,
            self.scale,
            self.bar_position,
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

    pub(super) fn on_animation_wakeup(&mut self) {
        self.animation_just_woke = true;
        self.last_frame = Instant::now();
        self.note_user_interaction();
    }

    pub(super) fn step_and_render(&mut self) -> bool {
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

    pub(super) fn render_if_dirty(&mut self) -> bool {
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
            bar_position: self.bar_position,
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
            hovered_tab_edge: self.hovered_tab_edge,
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

    pub(super) fn schedule_gpu_trim_if_idle(&mut self) {
        if !self.dirty && !self.animator.is_active() {
            let cmd = self.gpu_trim.on_settled_idle();
            self.apply_gpu_trim_command(cmd);
        }
    }

    pub(super) fn hit_test_client_logical(&self, lx: f32, ly: f32) -> HitTarget {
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

    pub(super) fn handle_expanded_wheel(
        &mut self,
        lx: f32,
        ly: f32,
        wheel_delta: i16,
        is_horizontal: bool,
    ) {
        if !self.machine.is_expanded() || wheel_delta == 0 {
            return;
        }
        let edge = hit_test_tab_scroll_edge_zone(self.expanded_layout.pill, lx, ly);
        if edge != self.hovered_tab_edge {
            self.hovered_tab_edge = edge;
            self.dirty = true;
        }
        if edge.is_some() {
            let step = self
                .tab_wheel
                .feed(wheel_delta, is_horizontal, Instant::now());
            if step != 0 {
                let next = self.machine.active_tab.step(step);
                self.switch_active_tab(next);
            }
            return;
        }
        self.tab_wheel.reset();
        if is_horizontal {
            return;
        }

        let on_notif_list = self.machine.active_tab == ActiveTab::Notifications
            && self
                .expanded_layout
                .notifications
                .list_rect
                .contains(lx, ly);
        let on_stash_list = self.machine.active_tab == ActiveTab::Stash
            && self.expanded_layout.stash.list_rect.contains(lx, ly);

        if on_notif_list {
            let n_layout = &self.expanded_layout.notifications;
            let max_scroll = max_list_scroll_y(
                self.notifications.items.len(),
                n_layout.row_height,
                n_layout.row_gap,
                n_layout.list_rect.height,
            );
            let stride = n_layout.row_height + n_layout.row_gap;
            let delta_px = -(wheel_delta as f32 / 120.0) * stride * 0.85;
            let next = (self.notif_scroll_target + delta_px).clamp(0.0, max_scroll);
            if (next - self.notif_scroll_target).abs() > 0.01 {
                self.notif_scroll_target = next;
                self.animator
                    .set_notif_scroll_target(next, self.reduced_motion);
                self.dirty = true;
            }
        } else if on_stash_list {
            let s_layout = &self.expanded_layout.stash;
            let max_scroll = max_list_scroll_y(
                self.filtered_stash_entries().len(),
                s_layout.row_height,
                s_layout.row_gap,
                s_layout.list_rect.height,
            );
            let stride = s_layout.row_height + s_layout.row_gap;
            let delta_px = -(wheel_delta as f32 / 120.0) * stride * 0.85;
            let next = (self.stash_scroll_target + delta_px).clamp(0.0, max_scroll);
            if (next - self.stash_scroll_target).abs() > 0.01 {
                self.stash_scroll_target = next;
                self.animator
                    .set_stash_scroll_target(next, self.reduced_motion);
                self.dirty = true;
            }
        }
    }

    pub(super) fn handle_dpi_changed(&mut self, new_dpi: u32) {
        if new_dpi == 0 {
            return;
        }
        let next_scale = (new_dpi as f32 / 96.0).clamp(0.5, 4.0);
        let mon_rect = self.target_monitor_rect;
        self.reposition_to_monitor(mon_rect, next_scale);
        self.render_if_dirty();
    }
}
