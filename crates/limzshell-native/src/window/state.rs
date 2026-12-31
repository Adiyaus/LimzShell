use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use limzshell_core::models::{
    BatteryDevice, BatterySourceKind, ClipboardItem, MediaState, NotificationsState,
    ShellCustomizationConfig, StashItem, SurfaceThemePreset,
};
use limzshell_core::services::dropzone::is_supported_dropzone_image_ext;
use limzshell_core::services::media::progress_ratio;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, WH_MOUSE_LL,
};

use crate::bridge::CoreBridge;
use crate::dock_state::{dock_resting_height, BarPosition};
use crate::drop_target::DropTargetGuard;
use crate::gpu::SharedGraphicsDevice;
use crate::graphics::{GraphicsEngine, StashListEntry};
use crate::layout::{
    compute_alert_layout, compute_drag_over_layout, compute_expanded_layout,
    compute_hardware_hud_layout, compute_idle_layout, compute_idle_width,
    compute_incoming_notif_layout, compute_morph_pill_rect, compute_toast_layout,
    max_list_scroll_y, AlertLayout, DragOverLayout, ExpandedLayout, HardwareHudLayout, HitTarget,
    IdleLayout, IncomingNotifLayout, RectF, TabScrollEdgeZone, ToastLayout,
};
use crate::pomodoro::PomodoroEngine;
use crate::spring::PillAnimator;
use crate::state_machine::{
    compute_morph_target, resolve_shape_radius, ActiveTab, ExpandedContentContext, StashFilter,
    TabWheelAccumulator, TimerAction, TopPillMode, TopPillStateMachine, TOP_PILL_CANVAS_WIDTH,
};
use crate::theme::ThemePalette;

use super::region::{
    apply_window_region, compute_top_pill_region_rects, GpuTrimCommand, GpuTrimScheduler,
    RegionRect,
};
use super::wnd_proc::{
    click_outside_mouse_proc, HOOK_CLOSE_ON_OUTSIDE_CLICK, HOOK_RECT_BOTTOM, HOOK_RECT_LEFT,
    HOOK_RECT_RIGHT, HOOK_RECT_TOP, HOOK_TARGET_HWND,
};
use super::{
    MONTHS, TIMER_CLOCK_ID, TIMER_GPU_TRIM_ID, TIMER_HOVER_COLLAPSE_ID, TIMER_HOVER_EXPAND_ID,
    TIMER_HUD_EXPIRE_ID, TIMER_NOTIF_EXPIRE_ID, TIMER_POMODORO_TICK_ID, TIMER_TOAST_EXPIRE_ID,
    WEEKDAYS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct IdleLayoutKey {
    pub(super) width_bits: u32,
    pub(super) height_bits: u32,
    pub(super) has_media: bool,
    pub(super) show_pomo: bool,
    pub(super) show_bat: bool,
    pub(super) show_notif: bool,
    pub(super) bar_position: BarPosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ExpandedLayoutKey {
    pub(super) width_bits: u32,
    pub(super) height_bits: u32,
    pub(super) bar_position: BarPosition,
    pub(super) active_tab: ActiveTab,
    pub(super) battery_count: usize,
    pub(super) notif_count: usize,
    pub(super) stash_flags: Vec<(bool, bool)>,
}

pub(super) struct TopPillState {
    pub(super) hwnd: HWND,
    pub(super) scale: f32,
    pub(super) target_monitor_rect: RECT,
    pub(super) config: ShellCustomizationConfig,
    pub(super) palette: ThemePalette,
    pub(super) reduced_motion: bool,
    pub(super) tracking_mouse: bool,
    pub(super) cursor_inside_pill: bool,
    pub(super) hovered: HitTarget,
    pub(super) hovered_tab_edge: Option<TabScrollEdgeZone>,
    pub(super) tab_wheel: TabWheelAccumulator,
    pub(super) pressed: HitTarget,
    pub(super) seeking: bool,
    pub(super) seek_preview_ratio: f32,
    pub(super) dirty: bool,
    pub(super) gpu_trim: GpuTrimScheduler,
    pub(super) animation_just_woke: bool,
    pub(super) nominal_frame_dt: f32,
    pub(super) last_frame: Instant,
    pub(super) clock_text: String,
    pub(super) date_time_text: String,
    pub(super) media: MediaState,
    pub(super) batteries: Vec<BatteryDevice>,
    pub(super) had_initial_battery: bool,
    pub(super) notifications: NotificationsState,
    pub(super) notif_scroll_target: f32,
    pub(super) stash_items: Vec<StashItem>,
    pub(super) clipboard_items: Vec<ClipboardItem>,
    pub(super) stash_scroll_target: f32,
    pub(super) pomodoro: PomodoroEngine,
    pub(super) machine: TopPillStateMachine,
    pub(super) idle_width: f32,
    pub(super) last_idle_layout_key: Option<IdleLayoutKey>,
    pub(super) last_expanded_layout_key: Option<ExpandedLayoutKey>,
    pub(super) idle_layout: IdleLayout,
    pub(super) expanded_layout: ExpandedLayout,
    pub(super) alert_layout: AlertLayout,
    pub(super) incoming_layout: IncomingNotifLayout,
    pub(super) hud_layout: HardwareHudLayout,
    pub(super) drag_over_layout: DragOverLayout,
    pub(super) toast_layout: ToastLayout,
    pub(super) animator: PillAnimator,
    pub(super) graphics: GraphicsEngine,
    pub(super) gpu: Rc<RefCell<SharedGraphicsDevice>>,
    pub(super) core: Rc<RefCell<CoreBridge>>,
    pub(super) drop_target: DropTargetGuard,
    pub(super) outside_hook: Option<HHOOK>,
    pub(super) last_region_sig: Vec<RegionRect>,
    pub(super) bar_position: BarPosition,
    pub(super) pill_anchor_x_dip: Option<f32>,
    pub(super) last_window_pos: Option<(i32, i32)>,
    pub(super) fullscreen_hidden: bool,
    pub(super) idle_hidden: bool,
    pub(super) suppress_hardware_hud: bool,
    pub(super) pending_theme_sync: Option<SurfaceThemePreset>,
    pub(super) pending_dock_layout_cycle: bool,
    pub(super) pending_toggle_search: bool,
    pub(super) pending_toggle_settings: bool,
    pub(super) pending_display_change: bool,
}

pub(super) fn collect_filtered_stash_entries<'a>(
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
    pub(super) fn expanded_content_context(&self) -> ExpandedContentContext {
        let stash_count = match self.machine.stash_filter {
            StashFilter::All => self.stash_items.len() + self.clipboard_items.len(),
            StashFilter::Files => self.stash_items.len(),
            StashFilter::Clipboard => self.clipboard_items.len(),
        };
        ExpandedContentContext {
            active_tab: self.machine.active_tab,
            has_media: self.media.has_session,
            stash_count,
            battery_count: self.batteries.len(),
            notif_count: self.notifications.items.len(),
        }
    }

    pub(super) fn compute_effective_morph_target(
        &self,
        mode: TopPillMode,
    ) -> crate::state_machine::TopPillMorphTarget {
        let mut target = compute_morph_target(
            mode,
            self.idle_width,
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
            self.config.shape_profile,
            self.expanded_content_context(),
        );
        if mode == TopPillMode::Idle {
            let row_h = dock_resting_height(
                self.config.bottom_dock_size,
                self.config.bottom_dock_scale_percent,
            );
            target.height = row_h;
            let r = resolve_shape_radius(self.config.shape_profile, row_h * 0.5, false)
                .min(row_h * 0.5);
            target.top_radius = r;
            target.bottom_radius = r;
        }
        target
    }

    pub(super) fn current_pill_rect(&self) -> RectF {
        compute_morph_pill_rect(
            TOP_PILL_CANVAS_WIDTH,
            self.animator.width.position,
            self.animator.height.position,
            self.bar_position,
        )
    }

    pub(super) fn sync_window_region(&mut self) {
        if self.fullscreen_hidden || self.idle_hidden {
            apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
            return;
        }
        let rects = compute_top_pill_region_rects(
            self.current_pill_rect(),
            self.animator.bottom_radius.position,
            self.scale,
        );
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    pub(super) fn laptop_battery(&self) -> Option<&BatteryDevice> {
        self.batteries
            .iter()
            .find(|d| d.source == BatterySourceKind::Laptop)
    }

    pub(super) fn idle_battery_info(&self) -> Option<(u8, bool)> {
        if !self.config.show_idle_battery {
            return None;
        }
        self.laptop_battery().map(|b| (b.percentage, b.is_charging))
    }

    pub(super) fn filtered_stash_entries(&self) -> Vec<StashListEntry<'_>> {
        collect_filtered_stash_entries(
            self.machine.stash_filter,
            &self.stash_items,
            &self.clipboard_items,
        )
    }

    pub(super) fn apply_gpu_trim_command(&self, cmd: GpuTrimCommand) {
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

    pub(super) fn note_user_interaction(&mut self) {
        let cmd = self.gpu_trim.on_interaction();
        self.apply_gpu_trim_command(cmd);
    }

    pub(super) fn switch_active_tab(&mut self, next: ActiveTab) {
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

    pub(super) fn recompute_layouts_and_targets(&mut self, snap: bool) {
        let mode = self.machine.mode();
        let bar_pos = self.bar_position;
        let has_media = self.media.has_session;
        let show_pomo = self.pomodoro.is_active_in_idle();
        let show_bat = self.idle_battery_info().is_some();
        let show_notif = self.notifications.dnd_enabled || self.notifications.unread_count > 0;

        self.idle_width = compute_idle_width(
            has_media,
            show_pomo,
            show_bat,
            show_notif,
            self.config.bottom_dock_size,
            self.config.bottom_dock_scale_percent,
        );

        let idle_target = self.compute_effective_morph_target(TopPillMode::Idle);
        let idle_key = IdleLayoutKey {
            width_bits: idle_target.width.to_bits(),
            height_bits: idle_target.height.to_bits(),
            has_media,
            show_pomo,
            show_bat,
            show_notif,
            bar_position: bar_pos,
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
                bar_pos,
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
            bar_position: bar_pos,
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
                bar_pos,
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
            bar_pos,
        );

        let inc_target = self.compute_effective_morph_target(TopPillMode::IncomingNotification);
        self.incoming_layout = compute_incoming_notif_layout(
            TOP_PILL_CANVAS_WIDTH,
            inc_target.width,
            inc_target.height,
            bar_pos,
        );

        let hud_target = self.compute_effective_morph_target(TopPillMode::HardwareHud);
        self.hud_layout = compute_hardware_hud_layout(
            TOP_PILL_CANVAS_WIDTH,
            hud_target.width,
            hud_target.height,
            bar_pos,
        );

        let drag_target = self.compute_effective_morph_target(TopPillMode::DragOverActive);
        self.drag_over_layout = compute_drag_over_layout(
            TOP_PILL_CANVAS_WIDTH,
            drag_target.width,
            drag_target.height,
            bar_pos,
        );

        let toast_target = self.compute_effective_morph_target(TopPillMode::SystemToast);
        self.toast_layout = compute_toast_layout(
            TOP_PILL_CANVAS_WIDTH,
            toast_target.width,
            toast_target.height,
            bar_pos,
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
        if !self.machine.is_expanded() {
            self.hovered_tab_edge = None;
            self.tab_wheel.reset();
        }
        self.sync_window_region();
        self.sync_click_outside_hook();
        self.schedule_clock_timer();
    }

    pub(super) fn apply_timer_action(&self, action: TimerAction) {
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

    pub(super) fn sync_click_outside_hook(&mut self) {
        let need_hook = self.machine.is_expanded();
        HOOK_CLOSE_ON_OUTSIDE_CLICK.store(self.machine.is_pinned_manual(), Ordering::Relaxed);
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

    pub(super) fn update_hook_screen_rect(&self) {
        let target = self.compute_effective_morph_target(self.machine.mode());
        let pill = compute_morph_pill_rect(
            TOP_PILL_CANVAS_WIDTH,
            target.width,
            target.height,
            self.bar_position,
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

    pub(super) fn uninstall_click_outside_hook(&mut self) {
        HOOK_TARGET_HWND.store(0, Ordering::Release);
        HOOK_CLOSE_ON_OUTSIDE_CLICK.store(false, Ordering::Relaxed);
        if let Some(hook) = self.outside_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
    }

    pub(super) fn sync_pomodoro_timer(&self) {
        unsafe {
            if self.pomodoro.is_running {
                let _ = SetTimer(self.hwnd, TIMER_POMODORO_TICK_ID, 1000, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_POMODORO_TICK_ID);
            }
        }
    }

    pub(super) fn refresh_clock_strings(&mut self) {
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

    pub(super) fn schedule_clock_timer(&self) {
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
}
