use std::borrow::Cow;
use std::time::{Duration, Instant};

use limzshell_core::models::{
    AccentColorPreset, PomodoroChimeVolume, ShellAnimationStyle, ShellBorderStyle,
    ShellShapeProfile, ShellSizePreset, SurfaceThemePreset,
};
use limzshell_core::services::updater::UpdaterPhase;

use crate::dock_state::BarPosition;
use crate::icons::LucideIcon;
use crate::layout::RectF;
use crate::theme::Rgba;

use super::QUIT_CONFIRM_TIMEOUT_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QuitConfirmOutcome {
    Armed,
    Confirmed,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct QuitConfirmState {
    pub(super) armed_at: Option<Instant>,
}

impl QuitConfirmState {
    pub(super) fn is_armed(&self, now: Instant) -> bool {
        self.armed_at.is_some_and(|t| {
            now.saturating_duration_since(t) < Duration::from_millis(QUIT_CONFIRM_TIMEOUT_MS)
        })
    }

    pub(super) fn on_click(&mut self, now: Instant) -> QuitConfirmOutcome {
        if self.is_armed(now) {
            self.armed_at = None;
            QuitConfirmOutcome::Confirmed
        } else {
            self.armed_at = Some(now);
            QuitConfirmOutcome::Armed
        }
    }

    pub(super) fn reset(&mut self) -> bool {
        self.armed_at.take().is_some()
    }

    pub(super) fn expire_if_elapsed(&mut self, now: Instant) -> bool {
        if self.armed_at.is_some() && !self.is_armed(now) {
            self.armed_at = None;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsTab {
    Appearance,
    Layout,
    Behavior,
    Updates,
}

impl SettingsTab {
    pub(super) const ALL: [(Self, &'static str, LucideIcon); 4] = [
        (Self::Appearance, "Appearance", LucideIcon::Sun),
        (Self::Layout, "Layout & Dock", LucideIcon::AppWindow),
        (
            Self::Behavior,
            "Behavior & Hooks",
            LucideIcon::SlidersHorizontal,
        ),
        (Self::Updates, "Updates & About", LucideIcon::RefreshCw),
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Layout => "Layout & Dock",
            Self::Behavior => "Behavior & Hooks",
            Self::Updates => "Updates & About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsAction {
    Close,
    Tab(SettingsTab),
    Theme(SurfaceThemePreset),
    Accent(AccentColorPreset),
    Shape(ShellShapeProfile),
    Border(ShellBorderStyle),
    Anim(ShellAnimationStyle),
    BarPos(BarPosition),
    TargetMonitor(usize),
    SizePreset(ShellSizePreset),
    ScaleDelta(i16),
    ScaleBar,
    ToggleHideTaskbar,
    ToggleFullscreenAutoHide,
    ToggleIdleAutoHide,
    ToggleSuppressToasts,
    ToggleHardwareHud,
    ToggleIdleBattery,
    TogglePomodoroChime,
    ChimeVolume(PomodoroChimeVolume),
    ToggleWinKeyHook,
    ToggleAltTabHook,
    ToggleAutostart,
    ResetAppearanceDefaults,
    QuitApp,
    UpdaterPrimaryAction,
    OpenLogsFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ControlKind {
    Close,
    SidebarNav(LucideIcon),
    ThemeCard(SurfaceThemePreset),
    AccentSwatch(AccentColorPreset),
    SegmentedItem,
    MonitorCard(BarPosition),
    StepperBtn,
    ScaleTrack,
    ToggleRow,
    ChoiceRow(LucideIcon),
    DestructiveRow,
    ResetRow,
    PrimaryCta,
    SecondaryButton,
}

#[derive(Debug, Clone)]
pub(super) struct SettingsControl {
    pub(super) rect: RectF,
    pub(super) label: Cow<'static, str>,
    pub(super) subtitle: Option<Cow<'static, str>>,
    pub(super) active: bool,
    pub(super) scroll_fixed: bool,
    pub(super) kind: ControlKind,
    pub(super) action: SettingsAction,
}

#[derive(Debug, Clone)]
pub(super) struct SectionCard {
    pub(super) rect: RectF,
    /// Compact eyebrow label rendered outside above the inset grouped container.
    pub(super) eyebrow: Option<&'static str>,
    pub(super) dividers: Vec<f32>,
    pub(super) wells: Vec<RectF>,
}

#[derive(Debug, Clone)]
pub(super) struct TextItem {
    pub(super) rect: RectF,
    pub(super) text: &'static str,
    pub(super) is_subtitle: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ShortcutRowItem {
    pub(super) rect: RectF,
    pub(super) action: &'static str,
    pub(super) keys: &'static str,
}

#[derive(Debug, Clone)]
pub(super) struct SettingsLayout {
    pub(super) controls: Vec<SettingsControl>,
    pub(super) cards: Vec<SectionCard>,
    pub(super) labels: Vec<TextItem>,
    pub(super) shortcut_rows: Vec<ShortcutRowItem>,
    pub(super) preview_card: Option<RectF>,
    pub(super) scale_badge_rect: Option<RectF>,
    pub(super) updates_hero_rect: Option<RectF>,
    pub(super) content_height_dip: f32,
}

pub(super) fn accent_swatch_rgba(preset: AccentColorPreset) -> Rgba {
    match preset {
        AccentColorPreset::Indigo => Rgba::from_hex(0x8B9DFF, 1.0),
        AccentColorPreset::Emerald => Rgba::from_hex(0x34D399, 1.0),
        AccentColorPreset::Amber => Rgba::from_hex(0xFBBF24, 1.0),
        AccentColorPreset::Rose => Rgba::from_hex(0xFB7185, 1.0),
        AccentColorPreset::Ice => Rgba::from_hex(0x38BDF8, 1.0),
    }
}

pub(super) fn theme_swatch_preview(preset: SurfaceThemePreset) -> (Rgba, Rgba, Rgba) {
    match preset {
        SurfaceThemePreset::Obsidian => (
            Rgba::from_hex(0x0D0E12, 1.0),
            Rgba::from_hex(0xFFFFFF, 0.22),
            Rgba::from_hex(0xF8FAFC, 1.0),
        ),
        SurfaceThemePreset::LiquidGlass => (
            Rgba::from_hex(0x161C28, 1.0),
            Rgba::from_hex(0xFFFFFF, 0.36),
            Rgba::from_hex(0xE2E8F0, 1.0),
        ),
        SurfaceThemePreset::DaylightGlass => (
            Rgba::from_hex(0xEEF3FA, 1.0),
            Rgba::from_hex(0x0F172A, 0.25),
            Rgba::from_hex(0x0F172A, 1.0),
        ),
        SurfaceThemePreset::CyberHud => (
            Rgba::from_hex(0x050811, 1.0),
            Rgba::from_hex(0x8B9DFF, 0.65),
            Rgba::from_hex(0x8B9DFF, 1.0),
        ),
        SurfaceThemePreset::WarmStudio => (
            Rgba::from_hex(0x1B1917, 1.0),
            Rgba::from_hex(0xEDE4D3, 0.26),
            Rgba::from_hex(0xEDE4D3, 1.0),
        ),
    }
}

pub(super) fn format_updater_status_summary(phase: &UpdaterPhase) -> String {
    match phase {
        UpdaterPhase::Idle => String::from("Ready to check for updates"),
        UpdaterPhase::Checking => String::from("Checking GitHub releases..."),
        UpdaterPhase::UpToDate => String::from("You are on the latest version"),
        UpdaterPhase::UpdateAvailable { latest_version, .. } => {
            format!("Version v{latest_version} is available")
        }
        UpdaterPhase::Downloading { percent, .. } => format!("Downloading update ({percent}%)"),
        UpdaterPhase::ReadyToInstall { latest_version, .. } => {
            format!("Version v{latest_version} verified and ready to install")
        }
        UpdaterPhase::Error(msg) => msg.clone(),
    }
}
