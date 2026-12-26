use std::collections::HashSet;

use limzshell_core::events::HardwareHudEvent;
use limzshell_core::models::{
    BatteryDevice, BatterySourceKind, PomodoroPhase, ShellNotification, ShellShapeProfile,
    ShellSizePreset, TopPillLayoutMode,
};

pub const TOP_PILL_CANVAS_WIDTH: f32 = 476.0;
pub const TOP_PILL_CANVAS_HEIGHT: f32 = 276.0;
pub const TOP_PILL_NOTCH_WING_WIDTH: f32 = 20.0;
pub const TOP_PILL_NOTCH_WING_HEIGHT: f32 = 16.0;

pub const HOVER_EXPAND_DELAY_MS: u32 = 200;
pub const HOVER_COLLAPSE_DELAY_MS: u32 = 360;
pub const SYSTEM_TOAST_DURATION_MS: u32 = 3500;
pub const HARDWARE_HUD_DURATION_MS: u32 = 1800;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveTab {
    #[default]
    Media,
    Pomodoro,
    Stash,
    Battery,
    Notifications,
}

impl ActiveTab {
    pub const ALL: [ActiveTab; 5] = [
        ActiveTab::Media,
        ActiveTab::Pomodoro,
        ActiveTab::Stash,
        ActiveTab::Battery,
        ActiveTab::Notifications,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ActiveTab::Media => "Media",
            ActiveTab::Pomodoro => "Timer",
            ActiveTab::Stash => "Stash",
            ActiveTab::Battery => "Power",
            ActiveTab::Notifications => "Alerts",
        }
    }

    pub fn step(self, delta: i32) -> Self {
        let len = Self::ALL.len() as i32;
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0) as i32;
        let next = (idx + delta).rem_euclid(len) as usize;
        Self::ALL[next]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StashFilter {
    #[default]
    All,
    Clipboard,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillToastKind {
    BluetoothConnected,
    LowBattery,
    DropzoneAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PillToastPayload {
    pub kind: PillToastKind,
    pub title: String,
    pub subtitle: String,
    pub percentage: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PomodoroAlertPayload {
    pub finished_phase: PomodoroPhase,
    pub completed_sessions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopPillMode {
    DragOverActive,
    ManualExpanded { pinned_manual: bool },
    PomodoroAlert,
    IncomingNotification,
    HardwareHud,
    SystemToast,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerAction {
    None,
    ArmHoverExpand(u32),
    CancelHoverExpand,
    ArmAutoCollapse(u32),
    CancelAutoCollapse,
    ArmNotificationExpire(u32),
    CancelNotificationExpire,
    ArmHudExpire(u32),
    CancelHudExpire,
    ArmToastExpire(u32),
    CancelToastExpire,
}

#[derive(Debug, Clone, Default)]
pub struct TopPillStateMachine {
    pub active_tab: ActiveTab,
    pub stash_filter: StashFilter,
    drag_over_active: bool,
    manual_expanded: bool,
    pinned_manual: bool,
    pub pomodoro_alert: Option<PomodoroAlertPayload>,
    pub incoming_notification: Option<ShellNotification>,
    pub hardware_hud: Option<HardwareHudEvent>,
    pub system_toast: Option<PillToastPayload>,
}

impl TopPillStateMachine {
    pub fn mode(&self) -> TopPillMode {
        if self.drag_over_active {
            return TopPillMode::DragOverActive;
        }
        if self.manual_expanded {
            return TopPillMode::ManualExpanded {
                pinned_manual: self.pinned_manual,
            };
        }
        if self.pomodoro_alert.is_some() {
            return TopPillMode::PomodoroAlert;
        }
        if self.incoming_notification.is_some() {
            return TopPillMode::IncomingNotification;
        }
        if self.hardware_hud.is_some() {
            return TopPillMode::HardwareHud;
        }
        if self.system_toast.is_some() {
            return TopPillMode::SystemToast;
        }
        TopPillMode::Idle
    }

    pub fn is_expanded(&self) -> bool {
        self.manual_expanded && !self.drag_over_active
    }

    pub fn is_pinned_manual(&self) -> bool {
        self.manual_expanded && self.pinned_manual && !self.drag_over_active
    }

    pub fn on_drag_enter(&mut self) -> bool {
        if self.drag_over_active {
            return false;
        }
        self.drag_over_active = true;
        true
    }

    pub fn on_drag_leave(&mut self) -> bool {
        if !self.drag_over_active {
            return false;
        }
        self.drag_over_active = false;
        true
    }

    pub fn on_drag_drop_files(&mut self) -> TimerAction {
        self.drag_over_active = false;
        self.manual_expanded = true;
        self.pinned_manual = true;
        self.active_tab = ActiveTab::Stash;
        self.stash_filter = StashFilter::All;
        self.incoming_notification = None;
        self.hardware_hud = None;
        self.system_toast = None;
        TimerAction::CancelHoverExpand
    }

    pub fn on_hover_enter_idle(&mut self) -> TimerAction {
        if self.mode() == TopPillMode::Idle {
            TimerAction::ArmHoverExpand(HOVER_EXPAND_DELAY_MS)
        } else {
            TimerAction::None
        }
    }

    pub fn on_hover_expand_timer_fired(
        &mut self,
        cursor_inside: bool,
        media_has_session: bool,
        pomo_phase: PomodoroPhase,
        pomo_running: bool,
    ) -> bool {
        if !cursor_inside || self.mode() != TopPillMode::Idle {
            return false;
        }
        self.manual_expanded = true;
        self.pinned_manual = false;
        self.incoming_notification = None;
        self.hardware_hud = None;
        self.system_toast = None;
        self.active_tab =
            resolve_idle_open_tab(self.active_tab, media_has_session, pomo_phase, pomo_running);
        true
    }

    pub fn on_pill_click(
        &mut self,
        media_has_session: bool,
        pomo_phase: PomodoroPhase,
        pomo_running: bool,
    ) -> TimerAction {
        if !self.manual_expanded {
            self.manual_expanded = true;
            self.pinned_manual = true;
            self.incoming_notification = None;
            self.hardware_hud = None;
            self.system_toast = None;
            self.active_tab =
                resolve_idle_open_tab(self.active_tab, media_has_session, pomo_phase, pomo_running);
            return TimerAction::CancelHoverExpand;
        }
        if !self.pinned_manual {
            self.pinned_manual = true;
            return TimerAction::CancelAutoCollapse;
        }
        TimerAction::None
    }

    pub fn on_pointer_leave(&mut self) -> TimerAction {
        if self.manual_expanded && !self.pinned_manual {
            TimerAction::ArmAutoCollapse(HOVER_COLLAPSE_DELAY_MS)
        } else if !self.manual_expanded {
            TimerAction::CancelHoverExpand
        } else {
            TimerAction::None
        }
    }

    pub fn on_pointer_reenter(&mut self) -> TimerAction {
        if self.manual_expanded && !self.pinned_manual {
            TimerAction::CancelAutoCollapse
        } else {
            TimerAction::None
        }
    }

    pub fn on_auto_collapse_timer_fired(&mut self, cursor_inside: bool) -> bool {
        if cursor_inside || !self.manual_expanded || self.pinned_manual {
            return false;
        }
        self.manual_expanded = false;
        true
    }

    pub fn close_manual(&mut self) -> bool {
        if !self.manual_expanded {
            return false;
        }
        self.manual_expanded = false;
        self.pinned_manual = false;
        true
    }

    pub fn toggle_manual_hotkey(
        &mut self,
        media_has_session: bool,
        pomo_phase: PomodoroPhase,
        pomo_running: bool,
    ) -> TimerAction {
        if self.manual_expanded {
            self.manual_expanded = false;
            self.pinned_manual = false;
            TimerAction::CancelAutoCollapse
        } else {
            self.manual_expanded = true;
            self.pinned_manual = true;
            self.incoming_notification = None;
            self.hardware_hud = None;
            self.system_toast = None;
            self.active_tab =
                resolve_idle_open_tab(self.active_tab, media_has_session, pomo_phase, pomo_running);
            TimerAction::CancelHoverExpand
        }
    }

    pub fn trigger_pomodoro_alert(&mut self, alert: PomodoroAlertPayload) -> TimerAction {
        let had_toast = self.system_toast.take().is_some();
        let had_hud = self.hardware_hud.take().is_some();
        let had_notif = self.incoming_notification.take().is_some();
        self.pomodoro_alert = Some(alert);
        if had_notif {
            TimerAction::CancelNotificationExpire
        } else if had_hud {
            TimerAction::CancelHudExpire
        } else if had_toast {
            TimerAction::CancelToastExpire
        } else {
            TimerAction::None
        }
    }

    pub fn resolve_pomodoro_alert(&mut self) -> bool {
        self.pomodoro_alert.take().is_some()
    }

    pub fn receive_incoming_notification(
        &mut self,
        notif: ShellNotification,
        dnd_enabled: bool,
        duration_ms: u32,
    ) -> TimerAction {
        if dnd_enabled || self.manual_expanded || self.pomodoro_alert.is_some() {
            return TimerAction::None;
        }
        self.hardware_hud = None;
        self.system_toast = None;
        self.incoming_notification = Some(notif);
        let safe_ms = duration_ms.clamp(2500, 8000);
        TimerAction::ArmNotificationExpire(safe_ms)
    }

    pub fn dismiss_incoming_notification(&mut self) -> bool {
        self.incoming_notification.take().is_some()
    }

    pub fn open_incoming_notification(&mut self) -> TimerAction {
        self.incoming_notification = None;
        self.hardware_hud = None;
        self.system_toast = None;
        self.manual_expanded = true;
        self.pinned_manual = true;
        self.active_tab = ActiveTab::Notifications;
        TimerAction::CancelNotificationExpire
    }

    pub fn receive_hardware_hud(&mut self, hud: HardwareHudEvent) -> TimerAction {
        if self.manual_expanded
            || self.pomodoro_alert.is_some()
            || self.incoming_notification.is_some()
        {
            return TimerAction::None;
        }
        self.system_toast = None;
        self.hardware_hud = Some(hud);
        TimerAction::ArmHudExpire(HARDWARE_HUD_DURATION_MS)
    }

    pub fn expire_hardware_hud(&mut self) -> bool {
        self.hardware_hud.take().is_some()
    }

    pub fn receive_system_toast(&mut self, toast: PillToastPayload) -> TimerAction {
        if self.manual_expanded
            || self.pomodoro_alert.is_some()
            || self.incoming_notification.is_some()
            || self.hardware_hud.is_some()
        {
            return TimerAction::None;
        }
        self.system_toast = Some(toast);
        TimerAction::ArmToastExpire(SYSTEM_TOAST_DURATION_MS)
    }

    pub fn expire_system_toast(&mut self) -> bool {
        self.system_toast.take().is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopPillSizeMetrics {
    pub idle_height: f32,
    pub idle_radius: f32,
    pub standard_idle_min_width: f32,
    pub exclusive_pomodoro_min_width: f32,
    pub max_idle_width: f32,
    pub idle_horizontal_chrome: f32,
    pub expanded_width: f32,
    pub expanded_height: f32,
    pub expanded_radius: f32,
    pub pomodoro_alert_width: f32,
    pub pomodoro_alert_height: f32,
    pub pomodoro_alert_radius: f32,
    pub incoming_notif_width: f32,
    pub incoming_notif_height: f32,
    pub incoming_notif_radius: f32,
    pub hardware_hud_width: f32,
    pub hardware_hud_height: f32,
    pub hardware_hud_radius: f32,
    pub drag_over_width: f32,
    pub drag_over_height: f32,
    pub drag_over_radius: f32,
    pub system_toast_width: f32,
    pub system_toast_height: f32,
    pub system_toast_radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopPillMorphTarget {
    pub width: f32,
    pub height: f32,
    pub top_radius: f32,
    pub bottom_radius: f32,
}

pub fn resolve_idle_open_tab(
    current: ActiveTab,
    media_has_session: bool,
    pomodoro_phase: PomodoroPhase,
    pomodoro_running: bool,
) -> ActiveTab {
    if pomodoro_running || (!media_has_session && pomodoro_phase != PomodoroPhase::Idle) {
        return ActiveTab::Pomodoro;
    }
    current
}

pub fn resolve_shape_radius(shape: ShellShapeProfile, default_radius: f32, is_panel: bool) -> f32 {
    match shape {
        ShellShapeProfile::Pill => default_radius,
        ShellShapeProfile::Squircle => {
            if is_panel {
                16.0
            } else {
                14.0
            }
        }
        ShellShapeProfile::Sharp => {
            if is_panel {
                8.0
            } else {
                6.0
            }
        }
    }
}

pub fn get_top_pill_size_metrics(
    preset: ShellSizePreset,
    scale_percent: u16,
) -> TopPillSizeMetrics {
    let base = match preset {
        ShellSizePreset::Compact => TopPillSizeMetrics {
            idle_height: 28.0,
            idle_radius: 14.0,
            standard_idle_min_width: 164.0,
            exclusive_pomodoro_min_width: 118.0,
            max_idle_width: 428.0,
            idle_horizontal_chrome: 20.0,
            expanded_width: 432.0,
            expanded_height: 232.0,
            expanded_radius: 24.0,
            pomodoro_alert_width: 348.0,
            pomodoro_alert_height: 84.0,
            pomodoro_alert_radius: 22.0,
            incoming_notif_width: 356.0,
            incoming_notif_height: 74.0,
            incoming_notif_radius: 20.0,
            hardware_hud_width: 276.0,
            hardware_hud_height: 42.0,
            hardware_hud_radius: 21.0,
            drag_over_width: 344.0,
            drag_over_height: 96.0,
            drag_over_radius: 22.0,
            system_toast_width: 332.0,
            system_toast_height: 84.0,
            system_toast_radius: 20.0,
        },
        ShellSizePreset::Default => TopPillSizeMetrics {
            idle_height: 34.0,
            idle_radius: 17.0,
            standard_idle_min_width: 186.0,
            exclusive_pomodoro_min_width: 132.0,
            max_idle_width: 452.0,
            idle_horizontal_chrome: 24.0,
            expanded_width: 454.0,
            expanded_height: 244.0,
            expanded_radius: 28.0,
            pomodoro_alert_width: 382.0,
            pomodoro_alert_height: 92.0,
            pomodoro_alert_radius: 24.0,
            incoming_notif_width: 384.0,
            incoming_notif_height: 78.0,
            incoming_notif_radius: 22.0,
            hardware_hud_width: 304.0,
            hardware_hud_height: 48.0,
            hardware_hud_radius: 24.0,
            drag_over_width: 368.0,
            drag_over_height: 104.0,
            drag_over_radius: 24.0,
            system_toast_width: 360.0,
            system_toast_height: 92.0,
            system_toast_radius: 22.0,
        },
        ShellSizePreset::Large => TopPillSizeMetrics {
            idle_height: 40.0,
            idle_radius: 20.0,
            standard_idle_min_width: 210.0,
            exclusive_pomodoro_min_width: 148.0,
            max_idle_width: 464.0,
            idle_horizontal_chrome: 28.0,
            expanded_width: 466.0,
            expanded_height: 256.0,
            expanded_radius: 30.0,
            pomodoro_alert_width: 404.0,
            pomodoro_alert_height: 98.0,
            pomodoro_alert_radius: 26.0,
            incoming_notif_width: 404.0,
            incoming_notif_height: 84.0,
            incoming_notif_radius: 24.0,
            hardware_hud_width: 328.0,
            hardware_hud_height: 52.0,
            hardware_hud_radius: 26.0,
            drag_over_width: 392.0,
            drag_over_height: 112.0,
            drag_over_radius: 26.0,
            system_toast_width: 384.0,
            system_toast_height: 96.0,
            system_toast_radius: 24.0,
        },
    };

    let clamped = scale_percent.clamp(75, 115);
    if clamped == 100 {
        return base;
    }
    let factor = clamped as f32 / 100.0;
    let idle_height = (base.idle_height * factor).round().max(24.0);
    TopPillSizeMetrics {
        idle_height,
        idle_radius: (idle_height * 0.5).round(),
        standard_idle_min_width: (base.standard_idle_min_width * factor)
            .round()
            .min(base.max_idle_width),
        exclusive_pomodoro_min_width: (base.exclusive_pomodoro_min_width * factor)
            .round()
            .min(base.max_idle_width),
        idle_horizontal_chrome: (base.idle_horizontal_chrome * factor).round().max(16.0),
        ..base
    }
}

pub fn compute_morph_target(
    mode: TopPillMode,
    idle_width: f32,
    size_preset: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    layout_mode: TopPillLayoutMode,
) -> TopPillMorphTarget {
    let metrics = get_top_pill_size_metrics(size_preset, scale_percent);
    let is_notch = layout_mode == TopPillLayoutMode::Notch;
    let max_width = if is_notch {
        TOP_PILL_CANVAS_WIDTH - TOP_PILL_NOTCH_WING_WIDTH * 2.0
    } else {
        TOP_PILL_CANVAS_WIDTH
    };

    let finish = |raw_w: f32, height: f32, raw_radius: f32| -> TopPillMorphTarget {
        let width = raw_w.min(max_width).max(72.0);
        let bottom_radius = if is_notch {
            raw_radius.min((height - TOP_PILL_NOTCH_WING_HEIGHT).max(0.0))
        } else {
            raw_radius.min(height * 0.5)
        };
        TopPillMorphTarget {
            width,
            height,
            top_radius: if is_notch { 0.0 } else { bottom_radius },
            bottom_radius,
        }
    };

    match mode {
        TopPillMode::DragOverActive => finish(
            metrics.drag_over_width,
            metrics.drag_over_height,
            resolve_shape_radius(shape, metrics.drag_over_radius, true),
        ),
        TopPillMode::ManualExpanded { .. } => finish(
            metrics.expanded_width,
            metrics.expanded_height,
            resolve_shape_radius(shape, metrics.expanded_radius, true),
        ),
        TopPillMode::PomodoroAlert => finish(
            metrics.pomodoro_alert_width,
            metrics.pomodoro_alert_height,
            resolve_shape_radius(shape, metrics.pomodoro_alert_radius, true),
        ),
        TopPillMode::IncomingNotification => finish(
            metrics.incoming_notif_width,
            metrics.incoming_notif_height,
            resolve_shape_radius(shape, metrics.incoming_notif_radius, true),
        ),
        TopPillMode::HardwareHud => finish(
            metrics.hardware_hud_width,
            metrics.hardware_hud_height,
            resolve_shape_radius(shape, metrics.hardware_hud_radius, false),
        ),
        TopPillMode::SystemToast => finish(
            metrics.system_toast_width,
            metrics.system_toast_height,
            resolve_shape_radius(shape, metrics.system_toast_radius, true),
        ),
        TopPillMode::Idle => {
            let safe_idle_w = if idle_width.is_finite() && idle_width > 0.0 {
                idle_width.ceil().min(metrics.max_idle_width)
            } else {
                metrics.standard_idle_min_width + 12.0
            };
            finish(
                safe_idle_w,
                metrics.idle_height,
                resolve_shape_radius(shape, metrics.idle_radius, false),
            )
        }
    }
}

pub fn detect_battery_toast_event(
    prev: &[BatteryDevice],
    next: &[BatteryDevice],
    had_initial_snapshot: bool,
) -> Option<PillToastPayload> {
    if !had_initial_snapshot {
        return None;
    }

    let prev_ids: HashSet<&str> = prev.iter().map(|d| d.id.as_str()).collect();
    if let Some(bt) = next.iter().find(|d| {
        d.source != BatterySourceKind::Laptop && d.connected && !prev_ids.contains(d.id.as_str())
    }) {
        return Some(PillToastPayload {
            kind: PillToastKind::BluetoothConnected,
            title: format!("{} Connected", bt.name),
            subtitle: format!("{}% battery", bt.percentage),
            percentage: Some(bt.percentage),
        });
    }

    let prev_laptop = prev.iter().find(|d| d.source == BatterySourceKind::Laptop);
    let next_laptop = next
        .iter()
        .find(|d| d.source == BatterySourceKind::Laptop)?;
    let crossed_low = !next_laptop.is_charging
        && next_laptop.percentage <= 20
        && prev_laptop.is_none_or(|p| p.percentage > 20 || p.is_charging);

    if crossed_low {
        return Some(PillToastPayload {
            kind: PillToastKind::LowBattery,
            title: String::from("Low Battery"),
            subtitle: format!("{}% remaining", next_laptop.percentage),
            percentage: Some(next_laptop.percentage),
        });
    }

    None
}

pub fn format_eta_minutes(minutes: Option<u32>) -> Option<String> {
    let mins_total = minutes.filter(|&m| m > 0)?;
    let hours = mins_total / 60;
    let mins = mins_total % 60;
    if hours == 0 {
        Some(format!("{mins}m left"))
    } else {
        Some(format!("{hours}h {mins}m left"))
    }
}

pub fn format_relative_time(timestamp_ms: u64, now_ms: u64) -> String {
    if timestamp_ms == 0 || now_ms <= timestamp_ms {
        return String::from("now");
    }
    let diff_secs = (now_ms - timestamp_ms) / 1000;
    if diff_secs < 60 {
        String::from("now")
    } else if diff_secs < 3600 {
        format!("{}m", diff_secs / 60)
    } else if diff_secs < 86_400 {
        format!("{}h", diff_secs / 3600)
    } else {
        format!("{}d", diff_secs / 86_400)
    }
}

pub fn format_byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use limzshell_core::events::HardwareHudKind;
    use limzshell_core::models::NotificationSource;

    fn sample_notif(id: &str) -> ShellNotification {
        ShellNotification {
            id: id.into(),
            app_name: String::from("Discord"),
            title: String::from("New message"),
            body: String::from("Ready for testing"),
            timestamp_ms: 5000,
            source: NotificationSource::Windows,
            is_read: false,
        }
    }

    #[test]
    fn priority_stack_enforces_full_phase2b_preemption_order() {
        let mut sm = TopPillStateMachine::default();
        assert_eq!(sm.mode(), TopPillMode::Idle);

        let toast = PillToastPayload {
            kind: PillToastKind::BluetoothConnected,
            title: String::from("Sony XM5 Connected"),
            subtitle: String::from("85% battery"),
            percentage: Some(85),
        };
        assert_eq!(
            sm.receive_system_toast(toast.clone()),
            TimerAction::ArmToastExpire(SYSTEM_TOAST_DURATION_MS)
        );
        assert_eq!(sm.mode(), TopPillMode::SystemToast);

        let hud = HardwareHudEvent {
            kind: HardwareHudKind::Volume,
            level: 62,
            muted: false,
        };
        assert_eq!(
            sm.receive_hardware_hud(hud),
            TimerAction::ArmHudExpire(HARDWARE_HUD_DURATION_MS)
        );
        assert_eq!(sm.mode(), TopPillMode::HardwareHud);
        assert!(sm.system_toast.is_none());

        // Repeated volume presses reset HUD timer and update payload.
        let hud2 = HardwareHudEvent {
            kind: HardwareHudKind::Volume,
            level: 68,
            muted: false,
        };
        assert_eq!(
            sm.receive_hardware_hud(hud2),
            TimerAction::ArmHudExpire(HARDWARE_HUD_DURATION_MS)
        );
        assert_eq!(sm.hardware_hud, Some(hud2));

        // IncomingNotification preempts HardwareHud unless DND is enabled.
        assert_eq!(
            sm.receive_incoming_notification(sample_notif("n-dnd"), true, 4000),
            TimerAction::None
        );
        assert_eq!(sm.mode(), TopPillMode::HardwareHud);

        assert_eq!(
            sm.receive_incoming_notification(sample_notif("n-1"), false, 4000),
            TimerAction::ArmNotificationExpire(4000)
        );
        assert_eq!(sm.mode(), TopPillMode::IncomingNotification);
        assert!(sm.hardware_hud.is_none());

        // HardwareHud cannot preempt IncomingNotification.
        assert_eq!(sm.receive_hardware_hud(hud), TimerAction::None);
        assert_eq!(sm.mode(), TopPillMode::IncomingNotification);

        // PomodoroAlert preempts IncomingNotification.
        let alert = PomodoroAlertPayload {
            finished_phase: PomodoroPhase::Focus,
            completed_sessions: 1,
        };
        assert_eq!(
            sm.trigger_pomodoro_alert(alert),
            TimerAction::CancelNotificationExpire
        );
        assert_eq!(sm.mode(), TopPillMode::PomodoroAlert);
        assert!(sm.incoming_notification.is_none());

        // Lower-priority events cannot preempt PomodoroAlert.
        assert_eq!(sm.receive_system_toast(toast), TimerAction::None);
        assert_eq!(sm.receive_hardware_hud(hud), TimerAction::None);
        assert_eq!(
            sm.receive_incoming_notification(sample_notif("n-2"), false, 4000),
            TimerAction::None
        );

        // ManualExpanded sits above PomodoroAlert.
        let _ = sm.toggle_manual_hotkey(false, PomodoroPhase::Idle, false);
        assert_eq!(
            sm.mode(),
            TopPillMode::ManualExpanded {
                pinned_manual: true
            }
        );

        assert!(sm.close_manual());
        assert_eq!(sm.mode(), TopPillMode::PomodoroAlert);

        assert!(sm.resolve_pomodoro_alert());
        assert_eq!(sm.mode(), TopPillMode::Idle);
    }

    #[test]
    fn drag_over_active_morphs_and_drop_opens_stash_tab_pinned() {
        let mut sm = TopPillStateMachine::default();
        assert!(sm.on_drag_enter());
        assert_eq!(sm.mode(), TopPillMode::DragOverActive);

        assert!(sm.on_drag_leave());
        assert_eq!(sm.mode(), TopPillMode::Idle);

        assert!(sm.on_drag_enter());
        assert_eq!(sm.on_drag_drop_files(), TimerAction::CancelHoverExpand);
        assert_eq!(
            sm.mode(),
            TopPillMode::ManualExpanded {
                pinned_manual: true
            }
        );
        assert_eq!(sm.active_tab, ActiveTab::Stash);
    }

    #[test]
    fn open_incoming_notification_expands_notifications_tab() {
        let mut sm = TopPillStateMachine::default();
        let _ = sm.receive_incoming_notification(sample_notif("n-click"), false, 4000);
        assert_eq!(sm.mode(), TopPillMode::IncomingNotification);

        assert_eq!(
            sm.open_incoming_notification(),
            TimerAction::CancelNotificationExpire
        );
        assert_eq!(
            sm.mode(),
            TopPillMode::ManualExpanded {
                pinned_manual: true
            }
        );
        assert_eq!(sm.active_tab, ActiveTab::Notifications);
        assert!(sm.incoming_notification.is_none());
    }

    #[test]
    fn hover_to_expand_pins_on_click_and_auto_collapses_only_when_unpinned() {
        let mut sm = TopPillStateMachine::default();

        assert_eq!(
            sm.on_hover_enter_idle(),
            TimerAction::ArmHoverExpand(HOVER_EXPAND_DELAY_MS)
        );
        assert!(sm.on_hover_expand_timer_fired(true, false, PomodoroPhase::Focus, true));
        assert_eq!(
            sm.mode(),
            TopPillMode::ManualExpanded {
                pinned_manual: false
            }
        );
        assert_eq!(sm.active_tab, ActiveTab::Pomodoro);

        assert_eq!(
            sm.on_pointer_leave(),
            TimerAction::ArmAutoCollapse(HOVER_COLLAPSE_DELAY_MS)
        );
        assert_eq!(sm.on_pointer_reenter(), TimerAction::CancelAutoCollapse);

        assert_eq!(
            sm.on_pill_click(false, PomodoroPhase::Focus, true),
            TimerAction::CancelAutoCollapse
        );
        assert!(sm.is_pinned_manual());
        assert_eq!(sm.on_pointer_leave(), TimerAction::None);
        assert!(!sm.on_auto_collapse_timer_fired(false));

        assert!(sm.close_manual());
        assert_eq!(sm.mode(), TopPillMode::Idle);
    }

    #[test]
    fn active_tab_steps_cyclically_over_all_five_tabs() {
        assert_eq!(ActiveTab::ALL.len(), 5);
        assert_eq!(ActiveTab::Media.step(1), ActiveTab::Pomodoro);
        assert_eq!(ActiveTab::Pomodoro.step(1), ActiveTab::Stash);
        assert_eq!(ActiveTab::Stash.step(1), ActiveTab::Battery);
        assert_eq!(ActiveTab::Battery.step(1), ActiveTab::Notifications);
        assert_eq!(ActiveTab::Notifications.step(1), ActiveTab::Media);
        assert_eq!(ActiveTab::Media.step(-1), ActiveTab::Notifications);
    }

    #[test]
    fn battery_toast_detects_new_bt_connection_and_low_battery_transition() {
        let laptop_ok = BatteryDevice {
            id: String::from("laptop-primary"),
            name: String::from("This PC"),
            percentage: 42,
            is_charging: false,
            source: BatterySourceKind::Laptop,
            estimated_minutes_remaining: Some(95),
            connected: true,
        };
        let bt = BatteryDevice {
            id: String::from("ble-xm5"),
            name: String::from("Sony XM5"),
            percentage: 85,
            is_charging: false,
            source: BatterySourceKind::BluetoothLe,
            estimated_minutes_remaining: None,
            connected: true,
        };

        assert!(detect_battery_toast_event(&[], &[laptop_ok.clone(), bt.clone()], false).is_none());

        let bt_toast = detect_battery_toast_event(
            std::slice::from_ref(&laptop_ok),
            &[laptop_ok.clone(), bt],
            true,
        )
        .expect("bt toast");
        assert_eq!(bt_toast.kind, PillToastKind::BluetoothConnected);

        let laptop_low = BatteryDevice {
            percentage: 20,
            ..laptop_ok.clone()
        };
        let low_toast =
            detect_battery_toast_event(&[laptop_ok], std::slice::from_ref(&laptop_low), true)
                .expect("low toast");
        assert_eq!(low_toast.kind, PillToastKind::LowBattery);
    }

    #[test]
    fn size_metrics_and_phase2b_morph_targets_respect_bounds() {
        let hud = compute_morph_target(
            TopPillMode::HardwareHud,
            210.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            TopPillLayoutMode::Floating,
        );
        assert_eq!(hud.width, 304.0);
        assert_eq!(hud.height, 48.0);

        let notif = compute_morph_target(
            TopPillMode::IncomingNotification,
            210.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            TopPillLayoutMode::Notch,
        );
        assert_eq!(notif.top_radius, 0.0);
        assert!(notif.width <= TOP_PILL_CANVAS_WIDTH - TOP_PILL_NOTCH_WING_WIDTH * 2.0);

        assert_eq!(format_relative_time(1000, 1000), "now");
        assert_eq!(format_relative_time(1000, 121_000), "2m");
        assert_eq!(format_byte_size(512), "512 B");
        assert_eq!(format_byte_size(2048), "2.0 KB");
    }
}
