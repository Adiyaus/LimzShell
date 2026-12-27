use std::collections::HashMap;
use std::time::{Duration, Instant};

use limzshell_core::models::{
    BottomDockLayoutMode, RunningApp, ShellAnimationStyle, ShellCustomizationConfig,
    ShellShapeProfile, ShellSizePreset, TopPillLayoutMode, WindowsPinnedApp,
};
use limzshell_core::services::stats::format_clean_app_name;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::spring::SpringValue;

pub const BOTTOM_DOCK_CANVAS_HEIGHT: f32 = 624.0;
pub const BOTTOM_DOCK_FLOATING_MARGIN_Y: f32 = 8.0;

pub const CENTER_WINSEARCH_BODY_WIDTH: f32 = 604.0;
pub const CENTER_WINSEARCH_BODY_HEIGHT: f32 = 556.0;
pub const CENTER_ALTTAB_BODY_HEIGHT: f32 = 204.0;
pub const CENTER_ALTTAB_MAX_BODY_WIDTH: f32 = 888.0;

/// Single source of truth for the unified Floating Split Bar position in `limzshell-native`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BarPosition {
    Top,
    #[default]
    Bottom,
}

impl BarPosition {
    pub fn from_dock_layout_mode(mode: BottomDockLayoutMode) -> Self {
        match mode {
            BottomDockLayoutMode::TopFloatingSplit => Self::Top,
            BottomDockLayoutMode::Floating
            | BottomDockLayoutMode::AttachedIsland
            | BottomDockLayoutMode::FullWidthBar => Self::Bottom,
        }
    }

    pub fn from_config(config: &ShellCustomizationConfig) -> Self {
        Self::from_dock_layout_mode(config.bottom_dock_layout_mode)
    }

    pub fn to_dock_layout_mode(self) -> BottomDockLayoutMode {
        match self {
            Self::Top => BottomDockLayoutMode::TopFloatingSplit,
            Self::Bottom => BottomDockLayoutMode::Floating,
        }
    }

    pub fn apply_to_config(self, config: &mut ShellCustomizationConfig) {
        config.bottom_dock_layout_mode = self.to_dock_layout_mode();
        config.top_pill_layout_mode = TopPillLayoutMode::Floating;
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }

    pub fn unfolds_downward(self) -> bool {
        self == Self::Top
    }
}

pub const HOVER_PREVIEW_OPEN_MS: u32 = 180;
pub const HOVER_PREVIEW_CLOSE_MS: u32 = 240;
pub const HOVER_PREVIEW_CARD_WIDTH: f32 = 224.0;
pub const HOVER_PREVIEW_CARD_HEIGHT: f32 = 152.0;

pub const IDLE_AUTO_HIDE_DELAY_MS: u32 = 1200;
pub const IDLE_REVEAL_DWELL_MS: u64 = 75;
pub const IDLE_INDICATOR_WIDTH_DIP: f32 = 68.0;
pub const IDLE_INDICATOR_HEIGHT_DIP: f32 = 4.5;
pub const IDLE_REVEAL_STRIP_WIDTH_DIP: f32 = 220.0;
pub const IDLE_REVEAL_STRIP_HEIGHT_DIP: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleHideTimerAction {
    None,
    ArmHide(u32),
    CancelHide,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IdleAutoHideState {
    pub enabled: bool,
    pub hidden: bool,
    pub timer_armed: bool,
    reveal_dwell_since: Option<Instant>,
}

impl IdleAutoHideState {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            hidden: false,
            timer_armed: false,
            reveal_dwell_since: None,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) -> IdleHideTimerAction {
        self.enabled = enabled;
        self.reveal_dwell_since = None;
        if !enabled {
            self.hidden = false;
            if self.timer_armed {
                self.timer_armed = false;
                return IdleHideTimerAction::CancelHide;
            }
        }
        IdleHideTimerAction::None
    }

    pub fn sync_activity(&mut self, keep_visible: bool) -> IdleHideTimerAction {
        if !self.enabled {
            self.hidden = false;
            self.reveal_dwell_since = None;
            if self.timer_armed {
                self.timer_armed = false;
                return IdleHideTimerAction::CancelHide;
            }
            return IdleHideTimerAction::None;
        }
        if keep_visible {
            self.hidden = false;
            self.reveal_dwell_since = None;
            if self.timer_armed {
                self.timer_armed = false;
                IdleHideTimerAction::CancelHide
            } else {
                IdleHideTimerAction::None
            }
        } else if self.hidden || self.timer_armed {
            IdleHideTimerAction::None
        } else {
            self.timer_armed = true;
            IdleHideTimerAction::ArmHide(IDLE_AUTO_HIDE_DELAY_MS)
        }
    }

    pub fn on_hide_timer_fired(&mut self, keep_visible: bool) -> bool {
        self.timer_armed = false;
        self.reveal_dwell_since = None;
        if !self.enabled || keep_visible {
            let changed = self.hidden;
            self.hidden = false;
            return changed;
        }
        let changed = !self.hidden;
        self.hidden = true;
        changed
    }

    pub fn force_reveal(&mut self) -> IdleHideTimerAction {
        self.hidden = false;
        self.reveal_dwell_since = None;
        if self.timer_armed {
            self.timer_armed = false;
            IdleHideTimerAction::CancelHide
        } else {
            IdleHideTimerAction::None
        }
    }

    /// Requires continuous hover inside the edge reveal strip for `IDLE_REVEAL_DWELL_MS` before revealing.
    pub fn poll_reveal_dwell(&mut self, in_reveal_strip: bool, now: Instant) -> bool {
        if !self.enabled || !self.hidden {
            self.reveal_dwell_since = None;
            return false;
        }
        if !in_reveal_strip {
            self.reveal_dwell_since = None;
            return false;
        }
        match self.reveal_dwell_since {
            Some(since)
                if now.saturating_duration_since(since)
                    >= Duration::from_millis(IDLE_REVEAL_DWELL_MS) =>
            {
                self.hidden = false;
                self.reveal_dwell_since = None;
                true
            }
            Some(_) => false,
            None => {
                self.reveal_dwell_since = Some(now);
                false
            }
        }
    }
}

pub const LEFT_SYSTEM_EXPAND_WIDTH: f32 = 340.0;
pub const LEFT_SYSTEM_EXPAND_HEIGHT: f32 = 290.0;
pub const LEFT_WEATHER_EXPAND_WIDTH: f32 = 320.0;
pub const LEFT_WEATHER_EXPAND_HEIGHT: f32 = 376.0;
pub const RIGHT_CONTROLS_EXPAND_WIDTH: f32 = 372.0;
pub const RIGHT_CONTROLS_MAIN_BASE_HEIGHT: f32 = 264.0;
pub const RIGHT_CONTROLS_MIXER_ROW_HEIGHT: f32 = 30.0;
pub const RIGHT_CONTROLS_SUBVIEW_HEIGHT: f32 = 300.0;
pub const RIGHT_SETTINGS_EXPAND_WIDTH: f32 = 700.0;
pub const RIGHT_SETTINGS_EXPAND_HEIGHT: f32 = 540.0;
pub const FLYOUT_GAP_Y: f32 = 10.0;
pub const MORPH_CONTENT_SETTLE_DIP: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlCenterSubView {
    #[default]
    Main,
    WifiList,
    BluetoothList,
    AudioOutputs,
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
        ControlCenterSubView::WifiList
        | ControlCenterSubView::BluetoothList
        | ControlCenterSubView::AudioOutputs => RIGHT_CONTROLS_SUBVIEW_HEIGHT,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CenterDockExpandMode {
    #[default]
    None,
    WinSearch,
    AltTab,
}

impl CenterDockExpandMode {
    pub fn is_open(self) -> bool {
        self != Self::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockExpandMode {
    #[default]
    None,
    LeftSystem,
    LeftWeather,
    RightControls,
    RightSettings,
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

pub fn dock_resting_height(size: ShellSizePreset, scale_percent: u16) -> f32 {
    let scale = (scale_percent.clamp(75, 115) as f32) / 100.0;
    let base = match size {
        ShellSizePreset::Compact => 34.0,
        ShellSizePreset::Default => 38.0,
        ShellSizePreset::Large => 42.0,
    };
    (base * scale).round().max(28.0)
}

pub fn dock_island_gap(size: ShellSizePreset) -> f32 {
    match size {
        ShellSizePreset::Compact => 6.0,
        ShellSizePreset::Default => 8.0,
        ShellSizePreset::Large => 10.0,
    }
}

pub fn dock_app_slot_and_icon_size(size: ShellSizePreset, scale_percent: u16) -> (f32, f32) {
    let scale = (scale_percent.clamp(75, 115) as f32) / 100.0;
    let (base_slot, base_icon) = match size {
        ShellSizePreset::Compact => (28.0, 20.0),
        ShellSizePreset::Default => (32.0, 22.0),
        ShellSizePreset::Large => (36.0, 25.0),
    };
    let slot = (base_slot * scale).round().max(24.0);
    let icon = (base_icon * scale).round().max(16.0).min(slot - 4.0);
    (slot, icon)
}

pub fn dock_island_radius(height: f32, shape: ShellShapeProfile) -> f32 {
    match shape {
        ShellShapeProfile::Pill => height * 0.5,
        ShellShapeProfile::Squircle => (height * 0.34).min(16.0),
        ShellShapeProfile::Sharp => 8.0,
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
    pub left_stats_expand: SpringValue,
    pub left_stats_width: SpringValue,
    pub left_stats_height: SpringValue,
    pub left_stats_radius: SpringValue,
    pub left_weather_expand: SpringValue,
    pub left_weather_width: SpringValue,
    pub left_weather_height: SpringValue,
    pub left_weather_radius: SpringValue,
    pub right_controls_expand: SpringValue,
    pub right_controls_width: SpringValue,
    pub right_controls_height: SpringValue,
    pub right_controls_radius: SpringValue,
    pub right_settings_expand: SpringValue,
    pub right_settings_width: SpringValue,
    pub right_settings_height: SpringValue,
    pub right_settings_radius: SpringValue,
    pub center_expand: SpringValue,
    pub center_width: SpringValue,
    pub center_height: SpringValue,
    pub center_radius: SpringValue,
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
            left_stats_expand: SpringValue::new(0.0, k, d, m),
            left_stats_width: SpringValue::new(0.0, k, d, m),
            left_stats_height: SpringValue::new(0.0, k, d, m),
            left_stats_radius: SpringValue::new(0.0, k, d, m),
            left_weather_expand: SpringValue::new(0.0, k, d, m),
            left_weather_width: SpringValue::new(0.0, k, d, m),
            left_weather_height: SpringValue::new(0.0, k, d, m),
            left_weather_radius: SpringValue::new(0.0, k, d, m),
            right_controls_expand: SpringValue::new(0.0, k, d, m),
            right_controls_width: SpringValue::new(0.0, k, d, m),
            right_controls_height: SpringValue::new(0.0, k, d, m),
            right_controls_radius: SpringValue::new(0.0, k, d, m),
            right_settings_expand: SpringValue::new(0.0, k, d, m),
            right_settings_width: SpringValue::new(0.0, k, d, m),
            right_settings_height: SpringValue::new(0.0, k, d, m),
            right_settings_radius: SpringValue::new(0.0, k, d, m),
            center_expand: SpringValue::new(0.0, k, d, m),
            center_width: SpringValue::new(0.0, k, d, m),
            center_height: SpringValue::new(0.0, k, d, m),
            center_radius: SpringValue::new(0.0, k, d, m),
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
            &mut self.left_stats_expand,
            &mut self.left_stats_width,
            &mut self.left_stats_height,
            &mut self.left_stats_radius,
            &mut self.left_weather_expand,
            &mut self.left_weather_width,
            &mut self.left_weather_height,
            &mut self.left_weather_radius,
            &mut self.right_controls_expand,
            &mut self.right_controls_width,
            &mut self.right_controls_height,
            &mut self.right_controls_radius,
            &mut self.right_settings_expand,
            &mut self.right_settings_width,
            &mut self.right_settings_height,
            &mut self.right_settings_radius,
            &mut self.center_expand,
            &mut self.center_width,
            &mut self.center_height,
            &mut self.center_radius,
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

    pub fn sync_left_stats_morph(&mut self, expanded: bool, w: f32, h: f32, r: f32, snap: bool) {
        let exp = if expanded { 1.0 } else { 0.0 };
        if snap || self.left_stats_width.position <= 1.0 {
            self.left_stats_expand.snap_to(exp);
            self.left_stats_width.snap_to(w);
            self.left_stats_height.snap_to(h);
            self.left_stats_radius.snap_to(r);
        } else {
            self.left_stats_expand.set_target(exp);
            self.left_stats_width.set_target(w);
            self.left_stats_height.set_target(h);
            self.left_stats_radius.set_target(r);
        }
    }

    pub fn sync_left_weather_morph(&mut self, expanded: bool, w: f32, h: f32, r: f32, snap: bool) {
        let exp = if expanded { 1.0 } else { 0.0 };
        if snap || self.left_weather_width.position <= 1.0 {
            self.left_weather_expand.snap_to(exp);
            self.left_weather_width.snap_to(w);
            self.left_weather_height.snap_to(h);
            self.left_weather_radius.snap_to(r);
        } else {
            self.left_weather_expand.set_target(exp);
            self.left_weather_width.set_target(w);
            self.left_weather_height.set_target(h);
            self.left_weather_radius.set_target(r);
        }
    }

    pub fn sync_right_controls_morph(
        &mut self,
        expanded: bool,
        w: f32,
        h: f32,
        r: f32,
        snap: bool,
    ) {
        let exp = if expanded { 1.0 } else { 0.0 };
        if snap || self.right_controls_width.position <= 1.0 {
            self.right_controls_expand.snap_to(exp);
            self.right_controls_width.snap_to(w);
            self.right_controls_height.snap_to(h);
            self.right_controls_radius.snap_to(r);
        } else {
            self.right_controls_expand.set_target(exp);
            self.right_controls_width.set_target(w);
            self.right_controls_height.set_target(h);
            self.right_controls_radius.set_target(r);
        }
    }

    pub fn sync_right_settings_morph(
        &mut self,
        expanded: bool,
        w: f32,
        h: f32,
        r: f32,
        snap: bool,
    ) {
        let exp = if expanded { 1.0 } else { 0.0 };
        if snap || self.right_settings_width.position <= 1.0 {
            self.right_settings_expand.snap_to(exp);
            self.right_settings_width.snap_to(w);
            self.right_settings_height.snap_to(h);
            self.right_settings_radius.snap_to(r);
        } else {
            self.right_settings_expand.set_target(exp);
            self.right_settings_width.set_target(w);
            self.right_settings_height.set_target(h);
            self.right_settings_radius.set_target(r);
        }
    }

    pub fn sync_center_morph(&mut self, expanded: bool, w: f32, h: f32, r: f32, snap: bool) {
        let exp = if expanded { 1.0 } else { 0.0 };
        if snap || self.center_width.position <= 1.0 {
            self.center_expand.snap_to(exp);
            self.center_width.snap_to(w);
            self.center_height.snap_to(h);
            self.center_radius.snap_to(r);
        } else {
            self.center_expand.set_target(exp);
            self.center_width.set_target(w);
            self.center_height.set_target(h);
            self.center_radius.set_target(r);
        }
    }

    pub fn step(&mut self, dt_secs: f32, os_reduced_motion: bool) {
        let instant = os_reduced_motion || self.style == ShellAnimationStyle::Reduced;
        self.hide_progress.step(dt_secs, instant);
        self.preview_opacity.step(dt_secs, instant);
        self.preview_x.step(dt_secs, instant);
        self.hover_lift.step(dt_secs, instant);
        self.left_stats_expand.step(dt_secs, instant);
        self.left_stats_width.step(dt_secs, instant);
        self.left_stats_height.step(dt_secs, instant);
        self.left_stats_radius.step(dt_secs, instant);
        self.left_weather_expand.step(dt_secs, instant);
        self.left_weather_width.step(dt_secs, instant);
        self.left_weather_height.step(dt_secs, instant);
        self.left_weather_radius.step(dt_secs, instant);
        self.right_controls_expand.step(dt_secs, instant);
        self.right_controls_width.step(dt_secs, instant);
        self.right_controls_height.step(dt_secs, instant);
        self.right_controls_radius.step(dt_secs, instant);
        self.right_settings_expand.step(dt_secs, instant);
        self.right_settings_width.step(dt_secs, instant);
        self.right_settings_height.step(dt_secs, instant);
        self.right_settings_radius.step(dt_secs, instant);
        self.center_expand.step(dt_secs, instant);
        self.center_width.step(dt_secs, instant);
        self.center_height.step(dt_secs, instant);
        self.center_radius.step(dt_secs, instant);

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
        for s in [
            &mut self.left_stats_expand,
            &mut self.left_weather_expand,
            &mut self.right_controls_expand,
            &mut self.right_settings_expand,
            &mut self.center_expand,
        ] {
            if s.is_settled(0.005, 0.02) {
                s.snap_to(s.target);
            }
        }
        for s in [
            &mut self.left_stats_width,
            &mut self.left_stats_height,
            &mut self.left_stats_radius,
            &mut self.left_weather_width,
            &mut self.left_weather_height,
            &mut self.left_weather_radius,
            &mut self.right_controls_width,
            &mut self.right_controls_height,
            &mut self.right_controls_radius,
            &mut self.right_settings_width,
            &mut self.right_settings_height,
            &mut self.right_settings_radius,
            &mut self.center_width,
            &mut self.center_height,
            &mut self.center_radius,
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
            && self.left_stats_expand.is_settled(0.005, 0.02)
            && self.left_stats_width.is_settled(0.25, 0.8)
            && self.left_stats_height.is_settled(0.25, 0.8)
            && self.left_stats_radius.is_settled(0.25, 0.8)
            && self.left_weather_expand.is_settled(0.005, 0.02)
            && self.left_weather_width.is_settled(0.25, 0.8)
            && self.left_weather_height.is_settled(0.25, 0.8)
            && self.left_weather_radius.is_settled(0.25, 0.8)
            && self.right_controls_expand.is_settled(0.005, 0.02)
            && self.right_controls_width.is_settled(0.25, 0.8)
            && self.right_controls_height.is_settled(0.25, 0.8)
            && self.right_controls_radius.is_settled(0.25, 0.8)
            && self.right_settings_expand.is_settled(0.005, 0.02)
            && self.right_settings_width.is_settled(0.25, 0.8)
            && self.right_settings_height.is_settled(0.25, 0.8)
            && self.right_settings_radius.is_settled(0.25, 0.8)
            && self.center_expand.is_settled(0.005, 0.02)
            && self.center_width.is_settled(0.25, 0.8)
            && self.center_height.is_settled(0.25, 0.8)
            && self.center_radius.is_settled(0.25, 0.8))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarCell {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub in_current_month: bool,
}

const SHORT_MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const FULL_MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const FULL_WEEKDAY_NAMES_MON0: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

pub const CALENDAR_WEEKDAY_SHORT: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

pub fn local_today() -> LocalDate {
    let st = unsafe { GetLocalTime() };
    LocalDate {
        year: i32::from(st.wYear),
        month: u32::from(st.wMonth).clamp(1, 12),
        day: u32::from(st.wDay).clamp(1, 31),
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Returns Monday-first weekday index (`0 = Monday .. 6 = Sunday`) via Sakamoto's algorithm.
pub fn weekday_of_date(year: i32, month: u32, day: u32) -> u32 {
    const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let m = month.clamp(1, 12) as usize;
    let y = if m < 3 { year - 1 } else { year };
    let sun0 =
        (y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + OFFSETS[m - 1] + day as i32)
            .rem_euclid(7) as u32;
    (sun0 + 6) % 7
}

pub fn step_calendar_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month.clamp(1, 12) as i32 - 1) + delta;
    let next_year = total.div_euclid(12);
    let next_month = (total.rem_euclid(12) + 1) as u32;
    (next_year, next_month)
}

/// Builds a fixed 42-cell (6x7, Monday-first) Gregorian month grid with muted leading/trailing days.
pub fn build_month_grid(year: i32, month: u32) -> Vec<CalendarCell> {
    let m = month.clamp(1, 12);
    let first_wd = weekday_of_date(year, m, 1);
    let cur_days = days_in_month(year, m);
    let (prev_y, prev_m) = step_calendar_month(year, m, -1);
    let prev_days = days_in_month(prev_y, prev_m);
    let (next_y, next_m) = step_calendar_month(year, m, 1);

    let mut cells = Vec::with_capacity(42);
    for i in 0..first_wd {
        let day = prev_days - (first_wd - 1 - i);
        cells.push(CalendarCell {
            year: prev_y,
            month: prev_m,
            day,
            in_current_month: false,
        });
    }
    for day in 1..=cur_days {
        cells.push(CalendarCell {
            year,
            month: m,
            day,
            in_current_month: true,
        });
    }
    let mut next_day = 1u32;
    while cells.len() < 42 {
        cells.push(CalendarCell {
            year: next_y,
            month: next_m,
            day: next_day,
            in_current_month: false,
        });
        next_day += 1;
    }
    cells
}

pub fn format_short_date(date: LocalDate) -> String {
    let month_name = SHORT_MONTH_NAMES[(date.month.clamp(1, 12) - 1) as usize];
    format!("{} {}", date.day, month_name)
}

pub fn format_full_date(date: LocalDate) -> String {
    let wd = weekday_of_date(date.year, date.month, date.day) as usize;
    let month_name = FULL_MONTH_NAMES[(date.month.clamp(1, 12) - 1) as usize];
    format!(
        "{}, {} {} {}",
        FULL_WEEKDAY_NAMES_MON0[wd], date.day, month_name, date.year
    )
}

pub fn format_month_year(year: i32, month: u32) -> String {
    let month_name = FULL_MONTH_NAMES[(month.clamp(1, 12) - 1) as usize];
    format!("{month_name} {year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gregorian_calendar_helpers_handle_leap_years_month_grids_and_formatting() {
        assert!(is_leap_year(2024));
        assert!(is_leap_year(2000));
        assert!(!is_leap_year(1900));
        assert!(!is_leap_year(2026));

        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2027, 1), 31);

        // 2024-02-29 is Thursday (3), 2026-12-27 is Sunday (6), 2027-01-01 is Friday (4).
        assert_eq!(weekday_of_date(2024, 2, 29), 3);
        assert_eq!(weekday_of_date(2026, 12, 27), 6);
        assert_eq!(weekday_of_date(2027, 1, 1), 4);

        assert_eq!(step_calendar_month(2026, 12, 1), (2027, 1));
        assert_eq!(step_calendar_month(2027, 1, -1), (2026, 12));

        let feb24 = build_month_grid(2024, 2);
        assert_eq!(feb24.len(), 42);
        assert!(feb24
            .iter()
            .any(|c| c.in_current_month && c.year == 2024 && c.month == 2 && c.day == 29));

        let dec26 = build_month_grid(2026, 12);
        assert_eq!(dec26.len(), 42);
        // Dec 1, 2026 is Tuesday -> index 1 (leading Nov 30 at index 0).
        assert!(!dec26[0].in_current_month);
        assert_eq!(
            (dec26[0].year, dec26[0].month, dec26[0].day),
            (2026, 11, 30)
        );
        assert!(dec26[1].in_current_month);
        assert_eq!((dec26[1].year, dec26[1].month, dec26[1].day), (2026, 12, 1));

        let jan27 = build_month_grid(2027, 1);
        assert_eq!(jan27.len(), 42);
        // Jan 1, 2027 is Friday -> index 4.
        assert!(jan27[4].in_current_month);
        assert_eq!((jan27[4].year, jan27[4].month, jan27[4].day), (2027, 1, 1));

        let d = LocalDate {
            year: 2026,
            month: 12,
            day: 27,
        };
        assert_eq!(format_short_date(d), "27 Dec");
        assert_eq!(format_full_date(d), "Sunday, 27 December 2026");
        assert_eq!(format_month_year(2026, 12), "December 2026");
    }

    #[test]
    fn idle_auto_hide_state_machine_arms_hides_reveals_and_respects_disable() {
        assert_eq!(IDLE_AUTO_HIDE_DELAY_MS, 1200);
        let mut st = IdleAutoHideState::new(true);
        assert_eq!(
            st.sync_activity(false),
            IdleHideTimerAction::ArmHide(IDLE_AUTO_HIDE_DELAY_MS)
        );
        assert!(st.timer_armed && !st.hidden);

        // Activity while timer is armed cancels hide and keeps bar visible.
        assert_eq!(st.sync_activity(true), IdleHideTimerAction::CancelHide);
        assert!(!st.timer_armed && !st.hidden);

        // Re-arm and let timer expire while idle.
        assert_eq!(
            st.sync_activity(false),
            IdleHideTimerAction::ArmHide(IDLE_AUTO_HIDE_DELAY_MS)
        );
        assert!(st.on_hide_timer_fired(false));
        assert!(st.hidden && !st.timer_armed);

        // Edge touch or overlay open reveals immediately.
        assert_eq!(st.force_reveal(), IdleHideTimerAction::None);
        assert!(!st.hidden);

        // Disabling clears hidden & cancels any pending timer.
        assert_eq!(
            st.sync_activity(false),
            IdleHideTimerAction::ArmHide(IDLE_AUTO_HIDE_DELAY_MS)
        );
        assert_eq!(st.set_enabled(false), IdleHideTimerAction::CancelHide);
        assert!(!st.enabled && !st.hidden && !st.timer_armed);
    }

    #[test]
    fn idle_reveal_dwell_requires_continuous_edge_hover_and_resets_on_leave() {
        let mut st = IdleAutoHideState::new(true);
        st.sync_activity(false);
        assert!(st.on_hide_timer_fired(false));
        assert!(st.hidden);

        let t0 = std::time::Instant::now();
        assert!(!st.poll_reveal_dwell(true, t0));
        assert!(st.hidden);

        // Not enough dwell yet.
        assert!(!st.poll_reveal_dwell(true, t0 + std::time::Duration::from_millis(40)));
        assert!(st.hidden);

        // Leaving strip resets dwell.
        assert!(!st.poll_reveal_dwell(false, t0 + std::time::Duration::from_millis(50)));
        assert!(!st.poll_reveal_dwell(true, t0 + std::time::Duration::from_millis(90)));
        assert!(st.hidden);

        // Continuous hover past dwell threshold reveals.
        assert!(st.poll_reveal_dwell(
            true,
            t0 + std::time::Duration::from_millis(90 + IDLE_REVEAL_DWELL_MS)
        ));
        assert!(!st.hidden);
    }

    #[test]
    fn dock_resting_heights_and_gaps_match_unified_floating_split_spec() {
        assert_eq!(dock_resting_height(ShellSizePreset::Compact, 100), 34.0);
        assert_eq!(dock_resting_height(ShellSizePreset::Default, 100), 38.0);
        assert_eq!(dock_resting_height(ShellSizePreset::Large, 100), 42.0);
        assert_eq!(dock_resting_height(ShellSizePreset::Compact, 75), 28.0);
        assert_eq!(dock_island_gap(ShellSizePreset::Compact), 6.0);
        assert_eq!(dock_island_gap(ShellSizePreset::Default), 8.0);
        assert_eq!(dock_island_gap(ShellSizePreset::Large), 10.0);
    }

    #[test]
    fn bar_position_maps_legacy_modes_and_roundtrips_without_ipc_drift() {
        assert_eq!(
            BarPosition::from_dock_layout_mode(BottomDockLayoutMode::TopFloatingSplit),
            BarPosition::Top
        );
        assert_eq!(
            BarPosition::from_dock_layout_mode(BottomDockLayoutMode::Floating),
            BarPosition::Bottom
        );
        assert_eq!(
            BarPosition::from_dock_layout_mode(BottomDockLayoutMode::AttachedIsland),
            BarPosition::Bottom
        );
        assert_eq!(
            BarPosition::from_dock_layout_mode(BottomDockLayoutMode::FullWidthBar),
            BarPosition::Bottom
        );

        let mut cfg = ShellCustomizationConfig {
            top_pill_layout_mode: TopPillLayoutMode::Notch,
            bottom_dock_layout_mode: BottomDockLayoutMode::AttachedIsland,
            ..ShellCustomizationConfig::default()
        };
        assert_eq!(BarPosition::from_config(&cfg), BarPosition::Bottom);

        BarPosition::Top.apply_to_config(&mut cfg);
        assert_eq!(
            cfg.bottom_dock_layout_mode,
            BottomDockLayoutMode::TopFloatingSplit
        );
        assert_eq!(cfg.top_pill_layout_mode, TopPillLayoutMode::Floating);
        assert_eq!(BarPosition::from_config(&cfg), BarPosition::Top);

        BarPosition::Bottom.apply_to_config(&mut cfg);
        assert_eq!(cfg.bottom_dock_layout_mode, BottomDockLayoutMode::Floating);
        assert_eq!(cfg.top_pill_layout_mode, TopPillLayoutMode::Floating);
        assert_eq!(BarPosition::from_config(&cfg), BarPosition::Bottom);

        assert_eq!(BarPosition::Top.toggle(), BarPosition::Bottom);
        assert_eq!(BarPosition::Bottom.toggle(), BarPosition::Top);
        assert!(BarPosition::Top.unfolds_downward());
        assert!(!BarPosition::Bottom.unfolds_downward());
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
    fn expand_mode_toggles_mutually_exclusively_between_system_weather_and_controls() {
        let mode = DockExpandMode::None;
        let sys = mode.toggle(DockExpandMode::LeftSystem);
        assert_eq!(sys, DockExpandMode::LeftSystem);
        assert!(sys.is_open());
        let wx = sys.toggle(DockExpandMode::LeftWeather);
        assert_eq!(wx, DockExpandMode::LeftWeather);
        assert!(wx.is_open());
        let ctrl = wx.toggle(DockExpandMode::RightControls);
        assert_eq!(ctrl, DockExpandMode::RightControls);
        assert!(ctrl.is_open());
        assert_eq!(
            ctrl.toggle(DockExpandMode::RightControls),
            DockExpandMode::None
        );
    }

    #[test]
    fn audio_outputs_subview_uses_subview_target_height() {
        assert_eq!(
            right_controls_target_height(ControlCenterSubView::AudioOutputs, 0),
            RIGHT_CONTROLS_SUBVIEW_HEIGHT
        );
    }
}
