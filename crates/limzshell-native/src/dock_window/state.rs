use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use limzshell_core::events::WeatherSnapshot;
use limzshell_core::models::{
    AudioOutputDevice, AudioSessionVolume, BluetoothDeviceInfo, CaffeineStatus, MicrophoneStatus,
    PrivacyIndicatorState, QuickControlsState, RunningApp, ShellCustomizationConfig, SystemStats,
    WifiNetwork, WindowsPinnedApp,
};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, KillTimer, SetTimer, SetWindowPos, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WH_MOUSE_LL,
};

use crate::bridge::CoreBridge;
use crate::dock_graphics::DockGraphicsEngine;
use crate::dock_layout::{
    center_dock_target_metrics, compute_dock_region_rects, compute_dock_tooltip_rect,
    dock_target_island_metrics, dock_tooltip_target_rect, hit_test_dock_point,
    resting_bar_tooltip_label, right_settings_target_metrics, DockHitTarget, DockLayout,
    DockTooltipSpec, DockTooltipState, DockTooltipTimerAction,
};
use crate::dock_state::{
    build_dock_slots, dock_resting_height, local_today, CenterDockExpandMode, ControlCenterSubView,
    DockAnimator, DockAppSlot, DockExpandMode, DockHoverPreviewState, IdleAutoHideState,
    IdleHideTimerAction, LocalDate, PendingPowerConfirm, BOTTOM_DOCK_FLOATING_MARGIN_Y,
};
use crate::layout::RectF;
use crate::theme::ThemePalette;
use crate::window::{apply_window_region, RegionRect};

use super::wnd_proc::{
    dock_click_outside_proc, DOCK_FLY_B, DOCK_FLY_L, DOCK_FLY_R, DOCK_FLY_T, DOCK_HOOK_HWND,
    DOCK_TRIG_B, DOCK_TRIG_L, DOCK_TRIG_R, DOCK_TRIG_T,
};
use super::{
    IDLE_POLL_INTERVAL_MS, MIXER_POLL_INTERVAL_MS, TIMER_IDLE_HIDE_ID, TIMER_IDLE_POLL_ID,
    TIMER_MIXER_POLL_ID, TIMER_TOOLTIP_DWELL_ID,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ActivePinDrag {
    pub(super) from_idx: usize,
    pub(super) target_idx: usize,
    pub(super) start_x: f32,
    pub(super) current_x: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActiveSliderDrag {
    None,
    Volume,
    Brightness,
    AppMixer(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DockHoverAction {
    InspectAppSlot(usize),
    KeepPreviewOpen,
    ClosePreview,
}

pub(super) fn has_fullscreen_override_for(
    center_expand_mode: CenterDockExpandMode,
    search_open: bool,
    expand_mode: DockExpandMode,
) -> bool {
    center_expand_mode.is_open() || search_open || expand_mode == DockExpandMode::RightSettings
}

pub(super) fn effective_fullscreen_hidden_for(
    fullscreen_hidden: bool,
    center_expand_mode: CenterDockExpandMode,
    search_open: bool,
    expand_mode: DockExpandMode,
) -> bool {
    fullscreen_hidden && !has_fullscreen_override_for(center_expand_mode, search_open, expand_mode)
}

pub(super) fn effective_hidden_for(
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

pub(super) fn apply_idle_hide_timer_tick(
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

pub(super) fn resolve_dock_hover_action(target: DockHitTarget) -> DockHoverAction {
    match target {
        DockHitTarget::AppSlot(idx) => DockHoverAction::InspectAppSlot(idx),
        DockHitTarget::PreviewCardBody | DockHitTarget::PreviewCloseButton => {
            DockHoverAction::KeepPreviewOpen
        }
        _ => DockHoverAction::ClosePreview,
    }
}

pub(super) struct BottomDockState {
    pub(super) hwnd: HWND,
    pub(super) scale: f32,
    pub(super) logical_width: f32,
    pub(super) logical_height: f32,
    pub(super) config: ShellCustomizationConfig,
    pub(super) palette: ThemePalette,
    pub(super) reduced_motion: bool,
    pub(super) tracking_mouse: bool,
    pub(super) hovered: DockHitTarget,
    pub(super) pressed: DockHitTarget,
    pub(super) slider_drag: ActiveSliderDrag,
    pub(super) last_slider_dispatch: Instant,
    pub(super) last_cc_hud_dispatch: Option<Instant>,
    pub(super) dirty: bool,
    pub(super) animation_just_woke: bool,
    pub(super) nominal_frame_dt: f32,
    pub(super) last_frame: Instant,
    pub(super) pinned_apps: Vec<WindowsPinnedApp>,
    pub(super) running_apps: Vec<RunningApp>,
    pub(super) slots: Vec<DockAppSlot>,
    pub(super) separator_idx: Option<usize>,
    pub(super) stats: SystemStats,
    pub(super) weather: WeatherSnapshot,
    pub(super) today: LocalDate,
    pub(super) calendar_view_year: i32,
    pub(super) calendar_view_month: u32,
    pub(super) privacy: PrivacyIndicatorState,
    pub(super) caffeine: CaffeineStatus,
    pub(super) volume_percent: u8,
    pub(super) volume_muted: bool,
    pub(super) brightness_supported: bool,
    pub(super) brightness_percent: u8,
    pub(super) network: QuickControlsState,
    pub(super) mic: MicrophoneStatus,
    pub(super) audio_sessions: Vec<AudioSessionVolume>,
    pub(super) audio_outputs: Vec<AudioOutputDevice>,
    pub(super) mixer_scroll: usize,
    pub(super) wifi_networks: Vec<WifiNetwork>,
    pub(super) bt_devices: Vec<BluetoothDeviceInfo>,
    pub(super) subview_scroll: usize,
    pub(super) cc_subview: ControlCenterSubView,
    pub(super) power_confirm: PendingPowerConfirm,
    pub(super) fullscreen_hidden: bool,
    pub(super) idle_hide: IdleAutoHideState,
    pub(super) idle_poll_active: bool,
    pub(super) external_keep_visible: bool,
    pub(super) context_menu_open: bool,
    pub(super) live_pill_width_dip: f32,
    pub(super) expand_mode: DockExpandMode,
    pub(super) center_expand_mode: CenterDockExpandMode,
    pub(super) alttab_body_width_dip: f32,
    pub(super) preview: DockHoverPreviewState,
    pub(super) layout: DockLayout,
    pub(super) animator: DockAnimator,
    pub(super) graphics: DockGraphicsEngine,
    pub(super) core: Rc<RefCell<CoreBridge>>,
    pub(super) last_region_sig: Vec<RegionRect>,
    pub(super) outside_hook: Option<HHOOK>,
    pub(super) pending_collapse_top_pill: bool,
    pub(super) pending_open_settings: bool,
    pub(super) pending_toggle_search: bool,
    pub(super) pending_display_change: bool,
    pub(super) search_open: bool,
    pub(super) pin_drag_candidate: Option<(usize, f32)>,
    pub(super) active_pin_drag: Option<ActivePinDrag>,
    pub(super) tooltip: DockTooltipState,
}

impl BottomDockState {
    pub(super) fn rebuild_slots_and_icons(&mut self) {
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

    pub(super) fn sync_morph_targets(&mut self, snap: bool) {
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

    pub(super) fn reassert_topmost_and_region(&mut self) {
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

    pub(super) fn set_center_expand_mode(
        &mut self,
        mode: CenterDockExpandMode,
        alttab_body_w: f32,
    ) {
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

    pub(super) fn set_expand_mode(&mut self, next: DockExpandMode) {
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

    pub(super) fn has_active_fullscreen_override(&self) -> bool {
        has_fullscreen_override_for(self.center_expand_mode, self.search_open, self.expand_mode)
    }

    pub(super) fn effective_fullscreen_hidden(&self) -> bool {
        effective_fullscreen_hidden_for(
            self.fullscreen_hidden,
            self.center_expand_mode,
            self.search_open,
            self.expand_mode,
        )
    }

    pub(super) fn effective_hidden(&self) -> bool {
        effective_hidden_for(
            self.fullscreen_hidden,
            self.idle_hide.hidden,
            self.center_expand_mode,
            self.search_open,
            self.expand_mode,
        )
    }

    pub(super) fn current_hide_offset_y_dip(&self) -> f32 {
        let hide_travel = dock_resting_height(
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
        ) + BOTTOM_DOCK_FLOATING_MARGIN_Y
            + 20.0;
        self.animator.hide_progress.position * hide_travel
    }

    pub(super) fn is_cursor_in_idle_reveal_strip(&self) -> bool {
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

    pub(super) fn is_cursor_over_bar_or_reveal_zone(&self) -> bool {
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

    pub(super) fn should_keep_visible_for_idle_hide(&self) -> bool {
        self.external_keep_visible
            || self.expand_mode.is_open()
            || self.center_expand_mode.is_open()
            || self.slider_drag != ActiveSliderDrag::None
            || self.active_pin_drag.is_some()
            || self.context_menu_open
            || self.is_cursor_over_bar_or_reveal_zone()
    }

    pub(super) fn sync_idle_poll_timer(&mut self) {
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

    pub(super) fn apply_idle_timer_action(&self, action: IdleHideTimerAction) {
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

    pub(super) fn sync_idle_auto_hide(&mut self) {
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

    pub(super) fn reveal_from_idle(&mut self) {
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

    pub(super) fn sync_window_region(&mut self) {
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

    pub(super) fn is_tooltip_blocked(&self) -> bool {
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

    pub(super) fn apply_tooltip_timer_action(&self, action: DockTooltipTimerAction) {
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

    pub(super) fn dismiss_tooltip(&mut self) {
        if self.tooltip.dismiss() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_TOOLTIP_DWELL_ID);
            }
            self.dirty = true;
            self.sync_window_region();
        }
    }

    pub(super) fn active_tooltip_spec(&self) -> Option<DockTooltipSpec> {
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

    pub(super) fn sync_click_outside_hook(&mut self) {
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

    pub(super) fn update_click_outside_rects(&self) {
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

    pub(super) fn uninstall_click_outside_hook(&mut self) {
        DOCK_HOOK_HWND.store(0, Ordering::Release);
        if let Some(hook) = self.outside_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
    }
}
