use std::collections::HashMap;

use limzshell_core::models::{
    BottomDockLayoutMode, RunningApp, ShellAnimationStyle, ShellShapeProfile, ShellSizePreset,
    WindowsPinnedApp,
};
use limzshell_core::services::stats::format_clean_app_name;

use crate::spring::SpringValue;

pub const BOTTOM_DOCK_FLOATING_CANVAS_WIDTH: f32 = 1380.0;
pub const BOTTOM_DOCK_CANVAS_HEIGHT: f32 = 440.0;
pub const BOTTOM_DOCK_FLOATING_MARGIN_Y: f32 = 8.0;
pub const ATTACHED_WING_WIDTH: f32 = 14.0;
pub const ATTACHED_WING_HEIGHT: f32 = 14.0;

pub const HOVER_PREVIEW_OPEN_MS: u32 = 180;
pub const HOVER_PREVIEW_CLOSE_MS: u32 = 240;
pub const HOVER_PREVIEW_CARD_WIDTH: f32 = 224.0;
pub const HOVER_PREVIEW_CARD_HEIGHT: f32 = 152.0;

pub const LEFT_SYSTEM_EXPAND_WIDTH: f32 = 340.0;
pub const LEFT_SYSTEM_EXPAND_HEIGHT: f32 = 290.0;
pub const LEFT_WEATHER_EXPAND_WIDTH: f32 = 312.0;
pub const LEFT_WEATHER_EXPAND_HEIGHT: f32 = 166.0;
pub const RIGHT_CONTROLS_EXPAND_WIDTH: f32 = 372.0;
pub const RIGHT_CONTROLS_MAIN_BASE_HEIGHT: f32 = 264.0;
pub const RIGHT_CONTROLS_MIXER_ROW_HEIGHT: f32 = 30.0;
pub const RIGHT_CONTROLS_SUBVIEW_HEIGHT: f32 = 300.0;
pub const FLYOUT_GAP_Y: f32 = 10.0;
pub const MORPH_CONTENT_SETTLE_DIP: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlCenterSubView {
    #[default]
    Main,
    WifiList,
    BluetoothList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PendingPowerConfirm {
    #[default]
    None,
    Restart,
    Shutdown,
}

pub fn right_controls_target_height(subview: ControlCenterSubView, mixer_count: usize) -> f32 {
    match subview {
        ControlCenterSubView::Main => {
            let visible_rows = mixer_count.clamp(1, 3) as f32;
            RIGHT_CONTROLS_MAIN_BASE_HEIGHT + visible_rows * RIGHT_CONTROLS_MIXER_ROW_HEIGHT
        }
        ControlCenterSubView::WifiList | ControlCenterSubView::BluetoothList => {
            RIGHT_CONTROLS_SUBVIEW_HEIGHT
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockExpandMode {
    #[default]
    None,
    LeftSystem,
    LeftWeather,
    RightControls,
}

impl DockExpandMode {
    pub fn toggle(self, target: Self) -> Self {
        if self == target {
            Self::None
        } else {
            target
        }
    }

    pub fn is_open(self) -> bool {
        self != Self::None
    }

    pub fn is_left(self) -> bool {
        matches!(self, Self::LeftSystem | Self::LeftWeather)
    }

    pub fn is_right(self) -> bool {
        matches!(self, Self::RightControls)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockAppSlot {
    pub app_key: String,
    pub name: String,
    pub launch_path: Option<String>,
    pub args: Option<String>,
    pub icon_cache_key: Option<String>,
    pub is_pinned: bool,
    pub running_hwnds: Vec<isize>,
    pub primary_hwnd: Option<isize>,
    pub active_title: String,
    pub is_focused: bool,
    pub is_minimized: bool,
}

impl DockAppSlot {
    pub fn is_running(&self) -> bool {
        !self.running_hwnds.is_empty()
    }
}

pub fn cycle_dock_layout_mode(current: BottomDockLayoutMode) -> BottomDockLayoutMode {
    match current {
        BottomDockLayoutMode::Floating => BottomDockLayoutMode::AttachedIsland,
        BottomDockLayoutMode::AttachedIsland => BottomDockLayoutMode::FullWidthBar,
        BottomDockLayoutMode::FullWidthBar => BottomDockLayoutMode::TopFloatingSplit,
        BottomDockLayoutMode::TopFloatingSplit => BottomDockLayoutMode::Floating,
    }
}

pub fn dock_resting_height(
    size: ShellSizePreset,
    scale_percent: u16,
    layout_mode: BottomDockLayoutMode,
) -> f32 {
    let scale = (scale_percent.clamp(75, 115) as f32) / 100.0;
    if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        let base = match size {
            ShellSizePreset::Compact => 34.0,
            ShellSizePreset::Default => 38.0,
            ShellSizePreset::Large => 42.0,
        };
        (base * scale).round().max(28.0)
    } else {
        let base = match size {
            ShellSizePreset::Compact => 44.0,
            ShellSizePreset::Default => 50.0,
            ShellSizePreset::Large => 56.0,
        };
        (base * scale).round().max(36.0)
    }
}

pub fn dock_island_gap(size: ShellSizePreset, layout_mode: BottomDockLayoutMode) -> f32 {
    if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        match size {
            ShellSizePreset::Compact => 6.0,
            ShellSizePreset::Default => 8.0,
            ShellSizePreset::Large => 10.0,
        }
    } else {
        match size {
            ShellSizePreset::Compact => 8.0,
            ShellSizePreset::Default => 10.0,
            ShellSizePreset::Large => 12.0,
        }
    }
}

pub fn dock_app_slot_and_icon_size(
    size: ShellSizePreset,
    scale_percent: u16,
    layout_mode: BottomDockLayoutMode,
) -> (f32, f32) {
    let scale = (scale_percent.clamp(75, 115) as f32) / 100.0;
    let (base_slot, base_icon) = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        match size {
            ShellSizePreset::Compact => (28.0, 20.0),
            ShellSizePreset::Default => (32.0, 22.0),
            ShellSizePreset::Large => (36.0, 25.0),
        }
    } else {
        match size {
            ShellSizePreset::Compact => (32.0, 22.0),
            ShellSizePreset::Default => (36.0, 25.0),
            ShellSizePreset::Large => (42.0, 29.0),
        }
    };
    let slot = (base_slot * scale).round().max(24.0);
    let icon = (base_icon * scale).round().max(16.0).min(slot - 4.0);
    (slot, icon)
}

pub fn dock_island_radius(
    height: f32,
    shape: ShellShapeProfile,
    layout_mode: BottomDockLayoutMode,
) -> (f32, f32) {
    if layout_mode == BottomDockLayoutMode::FullWidthBar {
        return (0.0, 0.0);
    }
    let full = match shape {
        ShellShapeProfile::Pill => height * 0.5,
        ShellShapeProfile::Squircle => (height * 0.34).min(16.0),
        ShellShapeProfile::Sharp => 8.0,
    };
    if layout_mode == BottomDockLayoutMode::AttachedIsland {
        (full, 0.0)
    } else {
        (full, full)
    }
}

/// Groups running windows onto pinned slots first, then appends running-only apps with a separator index.
pub fn build_dock_slots(
    pinned: &[WindowsPinnedApp],
    running: &[RunningApp],
) -> (Vec<DockAppSlot>, Option<usize>) {
    let mut running_by_key: HashMap<String, Vec<&RunningApp>> = HashMap::new();
    let mut running_order: Vec<String> = Vec::new();

    for win in running {
        let key = win.app_key.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        if !running_by_key.contains_key(&key) {
            running_order.push(key.clone());
        }
        running_by_key.entry(key).or_default().push(win);
    }

    let mut slots = Vec::with_capacity(pinned.len() + running_order.len());
    let mut seen_pinned = HashMap::new();

    for pin in pinned {
        let key = pin.app_key.trim().to_ascii_lowercase();
        if key.is_empty() || seen_pinned.contains_key(&key) {
            continue;
        }
        seen_pinned.insert(key.clone(), true);

        let wins = running_by_key.remove(&key).unwrap_or_default();
        let primary = select_primary_window(&wins);
        let icon_cache_key = primary
            .and_then(|w| w.executable_path.as_deref())
            .filter(|p| !p.trim().is_empty())
            .map(|p| p.to_ascii_lowercase())
            .or_else(|| Some(pin.launch_path.trim().to_ascii_lowercase()));

        slots.push(DockAppSlot {
            app_key: key,
            name: pin.name.clone(),
            launch_path: Some(pin.launch_path.clone()),
            args: pin.args.clone(),
            icon_cache_key,
            is_pinned: true,
            running_hwnds: wins.iter().map(|w| w.hwnd).collect(),
            primary_hwnd: primary.map(|w| w.hwnd),
            active_title: primary
                .map(|w| w.title.clone())
                .unwrap_or_else(|| pin.name.clone()),
            is_focused: wins.iter().any(|w| w.is_focused),
            is_minimized: !wins.is_empty() && wins.iter().all(|w| w.is_minimized),
        });
    }

    let pinned_count = slots.len();
    let mut running_only_count = 0usize;

    for key in running_order {
        let Some(wins) = running_by_key.remove(&key) else {
            continue;
        };
        let Some(primary) = select_primary_window(&wins) else {
            continue;
        };
        running_only_count += 1;
        let display_name = format_clean_app_name(
            &key,
            primary.executable_path.as_deref(),
            Some(primary.title.as_str()),
        );
        let icon_cache_key = primary
            .executable_path
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .map(|p| p.to_ascii_lowercase());

        slots.push(DockAppSlot {
            app_key: key,
            name: display_name,
            launch_path: primary.executable_path.clone(),
            args: None,
            icon_cache_key,
            is_pinned: false,
            running_hwnds: wins.iter().map(|w| w.hwnd).collect(),
            primary_hwnd: Some(primary.hwnd),
            active_title: primary.title.clone(),
            is_focused: wins.iter().any(|w| w.is_focused),
            is_minimized: wins.iter().all(|w| w.is_minimized),
        });
    }

    let separator_idx = if pinned_count > 0 && running_only_count > 0 {
        Some(pinned_count)
    } else {
        None
    };

    (slots, separator_idx)
}

fn select_primary_window<'a>(wins: &[&'a RunningApp]) -> Option<&'a RunningApp> {
    wins.iter()
        .copied()
        .find(|w| w.is_focused)
        .or_else(|| wins.iter().copied().find(|w| !w.is_minimized))
        .or_else(|| wins.first().copied())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewTimerAction {
    None,
    ArmOpen(u32),
    ArmClose(u32),
    CancelAll,
    SwitchImmediate(isize),
}

#[derive(Debug, Clone, Default)]
pub struct DockHoverPreviewState {
    pub visible: bool,
    pub pending_open: bool,
    pub target_app_key: Option<String>,
    pub target_hwnd: Option<isize>,
    pub target_title: String,
    pub is_minimized: bool,
    pub anchor_center_x: f32,
}

impl DockHoverPreviewState {
    pub fn on_hover_running_slot(
        &mut self,
        app_key: &str,
        hwnd: isize,
        title: &str,
        is_minimized: bool,
        anchor_center_x: f32,
    ) -> PreviewTimerAction {
        let same_target =
            self.target_hwnd == Some(hwnd) && self.target_app_key.as_deref() == Some(app_key);

        self.target_app_key = Some(app_key.to_string());
        self.target_hwnd = Some(hwnd);
        self.target_title = title.to_string();
        self.is_minimized = is_minimized;
        self.anchor_center_x = anchor_center_x;

        if self.visible {
            if same_target {
                PreviewTimerAction::CancelAll
            } else {
                PreviewTimerAction::SwitchImmediate(hwnd)
            }
        } else if same_target && self.pending_open {
            PreviewTimerAction::None
        } else {
            self.pending_open = true;
            PreviewTimerAction::ArmOpen(HOVER_PREVIEW_OPEN_MS)
        }
    }

    pub fn on_hover_non_running_or_outside(&mut self) -> PreviewTimerAction {
        if self.visible || self.pending_open {
            self.pending_open = false;
            PreviewTimerAction::ArmClose(HOVER_PREVIEW_CLOSE_MS)
        } else {
            PreviewTimerAction::None
        }
    }

    pub fn on_open_timer_fired(&mut self) -> Option<isize> {
        if !self.pending_open {
            return None;
        }
        self.pending_open = false;
        self.visible = true;
        self.target_hwnd
    }

    pub fn on_close_timer_fired(&mut self) -> bool {
        let was_visible = self.visible || self.pending_open;
        self.visible = false;
        self.pending_open = false;
        self.target_app_key = None;
        self.target_hwnd = None;
        self.target_title.clear();
        was_visible
    }

    pub fn force_close(&mut self) -> bool {
        self.on_close_timer_fired()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DockAnimator {
    pub hide_progress: SpringValue,
    pub preview_opacity: SpringValue,
    pub preview_x: SpringValue,
    pub hover_lift: SpringValue,
    pub left_expand: SpringValue,
    pub left_width: SpringValue,
    pub left_height: SpringValue,
    pub left_radius: SpringValue,
    pub right_expand: SpringValue,
    pub right_width: SpringValue,
    pub right_height: SpringValue,
    pub right_radius: SpringValue,
    pub style: ShellAnimationStyle,
}

impl DockAnimator {
    pub fn new(style: ShellAnimationStyle) -> Self {
        let (k, d, m) = match style {
            ShellAnimationStyle::Smooth => (380.0, 34.0, 0.85),
            ShellAnimationStyle::Snappy => (520.0, 39.0, 0.75),
            ShellAnimationStyle::Reduced => (900.0, 65.0, 0.40),
        };
        Self {
            hide_progress: SpringValue::new(0.0, k, d, m),
            preview_opacity: SpringValue::new(0.0, 480.0, 40.0, 0.75),
            preview_x: SpringValue::new(0.0, 460.0, 38.0, 0.80),
            hover_lift: SpringValue::new(0.0, 560.0, 42.0, 0.75),
            left_expand: SpringValue::new(0.0, k, d, m),
            left_width: SpringValue::new(0.0, k, d, m),
            left_height: SpringValue::new(0.0, k, d, m),
            left_radius: SpringValue::new(0.0, k, d, m),
            right_expand: SpringValue::new(0.0, k, d, m),
            right_width: SpringValue::new(0.0, k, d, m),
            right_height: SpringValue::new(0.0, k, d, m),
            right_radius: SpringValue::new(0.0, k, d, m),
            style,
        }
    }

    pub fn set_animation_style(&mut self, style: ShellAnimationStyle) {
        self.style = style;
        let (k, d, m) = match style {
            ShellAnimationStyle::Smooth => (380.0, 34.0, 0.85),
            ShellAnimationStyle::Snappy => (520.0, 39.0, 0.75),
            ShellAnimationStyle::Reduced => (900.0, 65.0, 0.40),
        };
        for s in [
            &mut self.hide_progress,
            &mut self.left_expand,
            &mut self.left_width,
            &mut self.left_height,
            &mut self.left_radius,
            &mut self.right_expand,
            &mut self.right_width,
            &mut self.right_height,
            &mut self.right_radius,
        ] {
            s.stiffness = k;
            s.damping = d;
            s.mass = m;
        }
    }

    pub fn set_fullscreen_hidden(&mut self, hidden: bool) {
        self.hide_progress
            .set_target(if hidden { 1.0 } else { 0.0 });
    }

    pub fn set_preview_visible(&mut self, visible: bool, anchor_x: f32, snap_x: bool) {
        self.preview_opacity
            .set_target(if visible { 1.0 } else { 0.0 });
        if snap_x || self.preview_opacity.position <= 0.05 {
            self.preview_x.snap_to(anchor_x);
        } else {
            self.preview_x.set_target(anchor_x);
        }
    }

    pub fn set_hover_slot_active(&mut self, active: bool) {
        self.hover_lift.set_target(if active { 1.0 } else { 0.0 });
    }

    pub fn sync_left_morph(&mut self, expanded: bool, w: f32, h: f32, r: f32, snap: bool) {
        let exp = if expanded { 1.0 } else { 0.0 };
        if snap || self.left_width.position <= 1.0 {
            self.left_expand.snap_to(exp);
            self.left_width.snap_to(w);
            self.left_height.snap_to(h);
            self.left_radius.snap_to(r);
        } else {
            self.left_expand.set_target(exp);
            self.left_width.set_target(w);
            self.left_height.set_target(h);
            self.left_radius.set_target(r);
        }
    }

    pub fn sync_right_morph(&mut self, expanded: bool, w: f32, h: f32, r: f32, snap: bool) {
        let exp = if expanded { 1.0 } else { 0.0 };
        if snap || self.right_width.position <= 1.0 {
            self.right_expand.snap_to(exp);
            self.right_width.snap_to(w);
            self.right_height.snap_to(h);
            self.right_radius.snap_to(r);
        } else {
            self.right_expand.set_target(exp);
            self.right_width.set_target(w);
            self.right_height.set_target(h);
            self.right_radius.set_target(r);
        }
    }

    pub fn step(&mut self, dt_secs: f32, os_reduced_motion: bool) {
        let instant = os_reduced_motion || self.style == ShellAnimationStyle::Reduced;
        self.hide_progress.step(dt_secs, instant);
        self.preview_opacity.step(dt_secs, instant);
        self.preview_x.step(dt_secs, instant);
        self.hover_lift.step(dt_secs, instant);
        self.left_expand.step(dt_secs, instant);
        self.left_width.step(dt_secs, instant);
        self.left_height.step(dt_secs, instant);
        self.left_radius.step(dt_secs, instant);
        self.right_expand.step(dt_secs, instant);
        self.right_width.step(dt_secs, instant);
        self.right_height.step(dt_secs, instant);
        self.right_radius.step(dt_secs, instant);

        if self.hide_progress.is_settled(0.004, 0.02) {
            self.hide_progress.snap_to(self.hide_progress.target);
        }
        if self.preview_opacity.is_settled(0.005, 0.02) {
            self.preview_opacity.snap_to(self.preview_opacity.target);
        }
        if self.preview_x.is_settled(0.25, 0.8) {
            self.preview_x.snap_to(self.preview_x.target);
        }
        if self.hover_lift.is_settled(0.005, 0.02) {
            self.hover_lift.snap_to(self.hover_lift.target);
        }
        for s in [&mut self.left_expand, &mut self.right_expand] {
            if s.is_settled(0.005, 0.02) {
                s.snap_to(s.target);
            }
        }
        for s in [
            &mut self.left_width,
            &mut self.left_height,
            &mut self.left_radius,
            &mut self.right_width,
            &mut self.right_height,
            &mut self.right_radius,
        ] {
            if s.is_settled(0.25, 0.8) {
                s.snap_to(s.target);
            }
        }
    }

    pub fn is_active(&self) -> bool {
        !(self.hide_progress.is_settled(0.004, 0.02)
            && self.preview_opacity.is_settled(0.005, 0.02)
            && self.preview_x.is_settled(0.25, 0.8)
            && self.hover_lift.is_settled(0.005, 0.02)
            && self.left_expand.is_settled(0.005, 0.02)
            && self.left_width.is_settled(0.25, 0.8)
            && self.left_height.is_settled(0.25, 0.8)
            && self.left_radius.is_settled(0.25, 0.8)
            && self.right_expand.is_settled(0.005, 0.02)
            && self.right_width.is_settled(0.25, 0.8)
            && self.right_height.is_settled(0.25, 0.8)
            && self.right_radius.is_settled(0.25, 0.8))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_resting_heights_and_gaps_match_design_spec() {
        assert_eq!(
            dock_resting_height(
                ShellSizePreset::Compact,
                100,
                BottomDockLayoutMode::Floating
            ),
            44.0
        );
        assert_eq!(
            dock_resting_height(
                ShellSizePreset::Default,
                100,
                BottomDockLayoutMode::Floating
            ),
            50.0
        );
        assert_eq!(
            dock_resting_height(ShellSizePreset::Large, 100, BottomDockLayoutMode::Floating),
            56.0
        );
        assert_eq!(
            dock_resting_height(
                ShellSizePreset::Compact,
                100,
                BottomDockLayoutMode::TopFloatingSplit
            ),
            34.0
        );
        assert_eq!(
            dock_resting_height(
                ShellSizePreset::Default,
                100,
                BottomDockLayoutMode::TopFloatingSplit
            ),
            38.0
        );
        assert_eq!(
            dock_resting_height(
                ShellSizePreset::Large,
                100,
                BottomDockLayoutMode::TopFloatingSplit
            ),
            42.0
        );
        // Floor guard at 75% scale in TopFloatingSplit.
        assert_eq!(
            dock_resting_height(
                ShellSizePreset::Compact,
                75,
                BottomDockLayoutMode::TopFloatingSplit
            ),
            28.0
        );
        assert_eq!(
            dock_island_gap(
                ShellSizePreset::Compact,
                BottomDockLayoutMode::TopFloatingSplit
            ),
            6.0
        );
        assert_eq!(
            dock_island_gap(
                ShellSizePreset::Default,
                BottomDockLayoutMode::TopFloatingSplit
            ),
            8.0
        );
        assert_eq!(
            dock_island_gap(
                ShellSizePreset::Large,
                BottomDockLayoutMode::TopFloatingSplit
            ),
            10.0
        );
    }

    #[test]
    fn build_dock_slots_merges_pinned_and_running_with_separator() {
        let pinned = vec![
            WindowsPinnedApp {
                id: "p1".into(),
                app_key: "explorer".into(),
                name: "File Explorer".into(),
                launch_path: "explorer.exe".into(),
                args: None,
                icon_base64: None,
            },
            WindowsPinnedApp {
                id: "p2".into(),
                app_key: "code".into(),
                name: "VS Code".into(),
                launch_path: r"C:\Code.exe".into(),
                args: None,
                icon_base64: None,
            },
        ];
        let running = vec![
            RunningApp {
                hwnd: 101,
                title: "LimzShell - VS Code".into(),
                process_name: "Code.exe".into(),
                executable_path: Some(r"C:\Code.exe".into()),
                icon_base64: None,
                is_minimized: false,
                is_focused: true,
                app_key: "code".into(),
            },
            RunningApp {
                hwnd: 202,
                title: "Docs - Google Chrome".into(),
                process_name: "chrome.exe".into(),
                executable_path: Some(r"C:\chrome.exe".into()),
                icon_base64: None,
                is_minimized: false,
                is_focused: false,
                app_key: "chrome".into(),
            },
        ];

        let (slots, sep) = build_dock_slots(&pinned, &running);
        assert_eq!(slots.len(), 3);
        assert_eq!(sep, Some(2));
        assert!(!slots[0].is_running());
        assert!(slots[1].is_running());
        assert!(slots[1].is_focused);
        assert_eq!(slots[1].primary_hwnd, Some(101));
        assert!(!slots[2].is_pinned);
        assert_eq!(slots[2].name, "Google Chrome");
    }

    #[test]
    fn hover_preview_state_handles_open_grace_instant_switch_and_close_grace() {
        let mut preview = DockHoverPreviewState::default();
        assert_eq!(
            preview.on_hover_running_slot("code", 101, "VS Code", false, 640.0),
            PreviewTimerAction::ArmOpen(HOVER_PREVIEW_OPEN_MS)
        );
        assert_eq!(preview.on_open_timer_fired(), Some(101));
        assert!(preview.visible);

        // Moving to another running icon switches immediately without re-waiting 180ms.
        assert_eq!(
            preview.on_hover_running_slot("chrome", 202, "Chrome", false, 690.0),
            PreviewTimerAction::SwitchImmediate(202)
        );
        assert_eq!(preview.target_hwnd, Some(202));

        assert_eq!(
            preview.on_hover_non_running_or_outside(),
            PreviewTimerAction::ArmClose(HOVER_PREVIEW_CLOSE_MS)
        );
        assert!(preview.on_close_timer_fired());
        assert!(!preview.visible);
    }

    #[test]
    fn cycle_dock_layout_mode_cycles_all_four_modes() {
        let mut mode = BottomDockLayoutMode::Floating;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(mode);
            mode = cycle_dock_layout_mode(mode);
        }
        assert_eq!(mode, BottomDockLayoutMode::Floating);
        assert_eq!(seen.len(), 4);
    }

    #[test]
    fn expand_mode_toggles_mutually_exclusively_between_system_weather_and_controls() {
        let mode = DockExpandMode::None;
        let sys = mode.toggle(DockExpandMode::LeftSystem);
        assert_eq!(sys, DockExpandMode::LeftSystem);
        assert!(sys.is_left());
        let wx = sys.toggle(DockExpandMode::LeftWeather);
        assert_eq!(wx, DockExpandMode::LeftWeather);
        assert!(wx.is_left());
        let ctrl = wx.toggle(DockExpandMode::RightControls);
        assert_eq!(ctrl, DockExpandMode::RightControls);
        assert!(ctrl.is_right());
        assert_eq!(
            ctrl.toggle(DockExpandMode::RightControls),
            DockExpandMode::None
        );
    }
}
