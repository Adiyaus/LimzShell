use std::cell::RefCell;
use std::mem::{size_of, ManuallyDrop};
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::{Duration, Instant};

use limzshell_core::models::{
    AccentColorPreset, PomodoroChimeVolume, ShellAnimationStyle, ShellBorderStyle,
    ShellCustomizationConfig, ShellShapeProfile, ShellSizePreset, SurfaceThemePreset,
};
use limzshell_core::services::updater::{current_app_version, UpdaterPhase, UpdaterStatus};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_RANGE,
};
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, KillTimer, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWLP_USERDATA, HTCAPTION, HTCLIENT, HWND_TOPMOST, IDC_ARROW,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, WM_DESTROY,
    WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{CoreBridge, CORE_EVENT_UPDATER, WM_APP_CORE_EVENT};
use crate::dock_state::BarPosition;
use crate::dock_window::{primary_monitor_rect_and_scale, EmbeddedBodySnapshot};
use crate::gpu::{is_device_lost, SharedGraphicsDevice, WindowRenderSurface};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};
use crate::window::{
    apply_window_region, compute_dock_overlay_region_rects, decode_lparam_coords, RegionRect,
};

const SETTINGS_CLASS_NAME: PCWSTR = w!("LimzShellNativeSettings");
const SETTINGS_WINDOW_TITLE: PCWSTR = w!("LimzShell Settings");
const SETTINGS_W: f32 = 700.0;
const SETTINGS_H: f32 = 540.0;
const SIDEBAR_W: f32 = 188.0;
const HEADER_H: f32 = 46.0;
const CONTENT_PAD_X: f32 = 18.0;
const CONTENT_X: f32 = SIDEBAR_W + CONTENT_PAD_X;
const CONTENT_W: f32 = SETTINGS_W - SIDEBAR_W - CONTENT_PAD_X * 2.0;
const SETTINGS_BOTTOM_PAD: f32 = 18.0;
const ROW_H: f32 = 44.0;
const EYEBROW_H: f32 = 14.0;
const EYEBROW_GAP: f32 = 7.0;
const QUIT_CONFIRM_TIMEOUT_MS: u64 = 3000;
const TIMER_QUIT_CONFIRM_ID: usize = 301;
const TIMER_RESET_CONFIRM_ID: usize = 302;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuitConfirmOutcome {
    Armed,
    Confirmed,
}

#[derive(Debug, Clone, Copy, Default)]
struct QuitConfirmState {
    armed_at: Option<Instant>,
}

impl QuitConfirmState {
    fn is_armed(&self, now: Instant) -> bool {
        self.armed_at.is_some_and(|t| {
            now.saturating_duration_since(t) < Duration::from_millis(QUIT_CONFIRM_TIMEOUT_MS)
        })
    }

    fn on_click(&mut self, now: Instant) -> QuitConfirmOutcome {
        if self.is_armed(now) {
            self.armed_at = None;
            QuitConfirmOutcome::Confirmed
        } else {
            self.armed_at = Some(now);
            QuitConfirmOutcome::Armed
        }
    }

    fn reset(&mut self) -> bool {
        self.armed_at.take().is_some()
    }

    fn expire_if_elapsed(&mut self, now: Instant) -> bool {
        if self.armed_at.is_some() && !self.is_armed(now) {
            self.armed_at = None;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Layout,
    Behavior,
    Updates,
}

impl SettingsTab {
    const ALL: [(Self, &'static str, LucideIcon); 4] = [
        (Self::Appearance, "Appearance", LucideIcon::Sun),
        (Self::Layout, "Layout & Dock", LucideIcon::AppWindow),
        (
            Self::Behavior,
            "Behavior & Hooks",
            LucideIcon::SlidersHorizontal,
        ),
        (Self::Updates, "Updates & About", LucideIcon::RefreshCw),
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Layout => "Layout & Dock",
            Self::Behavior => "Behavior & Hooks",
            Self::Updates => "Updates & About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsAction {
    Close,
    Tab(SettingsTab),
    Theme(SurfaceThemePreset),
    Accent(AccentColorPreset),
    Shape(ShellShapeProfile),
    Border(ShellBorderStyle),
    Anim(ShellAnimationStyle),
    BarPos(BarPosition),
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
enum ControlKind {
    Close,
    SidebarNav(LucideIcon),
    ThemeCard(SurfaceThemePreset),
    AccentSwatch(AccentColorPreset),
    SegmentedItem,
    MonitorCard(BarPosition),
    StepperBtn,
    ScaleTrack,
    ToggleRow,
    DestructiveRow,
    ResetRow,
    PrimaryCta,
    SecondaryButton,
}

#[derive(Debug, Clone)]
struct SettingsControl {
    rect: RectF,
    label: &'static str,
    subtitle: Option<&'static str>,
    active: bool,
    scroll_fixed: bool,
    kind: ControlKind,
    action: SettingsAction,
}

#[derive(Debug, Clone)]
struct SectionCard {
    rect: RectF,
    /// Compact eyebrow label rendered outside above the inset grouped container.
    eyebrow: Option<&'static str>,
    dividers: Vec<f32>,
    wells: Vec<RectF>,
}

#[derive(Debug, Clone)]
struct TextItem {
    rect: RectF,
    text: &'static str,
    is_subtitle: bool,
}

#[derive(Debug, Clone)]
struct ShortcutRowItem {
    rect: RectF,
    action: &'static str,
    keys: &'static str,
}

#[derive(Debug, Clone)]
struct SettingsLayout {
    controls: Vec<SettingsControl>,
    cards: Vec<SectionCard>,
    labels: Vec<TextItem>,
    shortcut_rows: Vec<ShortcutRowItem>,
    preview_card: Option<RectF>,
    scale_badge_rect: Option<RectF>,
    updates_hero_rect: Option<RectF>,
    content_height_dip: f32,
}

fn accent_swatch_rgba(preset: AccentColorPreset) -> Rgba {
    match preset {
        AccentColorPreset::Indigo => Rgba::from_hex(0x8B9DFF, 1.0),
        AccentColorPreset::Emerald => Rgba::from_hex(0x34D399, 1.0),
        AccentColorPreset::Amber => Rgba::from_hex(0xFBBF24, 1.0),
        AccentColorPreset::Rose => Rgba::from_hex(0xFB7185, 1.0),
        AccentColorPreset::Ice => Rgba::from_hex(0x38BDF8, 1.0),
    }
}

fn theme_swatch_preview(preset: SurfaceThemePreset) -> (Rgba, Rgba, Rgba) {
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

fn push_segmented_row(
    controls: &mut Vec<SettingsControl>,
    labels: &mut Vec<TextItem>,
    card_wells: &mut Vec<RectF>,
    row_y: f32,
    title: &'static str,
    items: &[(&'static str, bool, SettingsAction)],
) {
    let well_w = 236.0_f32;
    let well_h = 26.0_f32;
    let well_x = CONTENT_X + CONTENT_W - 14.0 - well_w;
    let well_y = row_y + (ROW_H - well_h) * 0.5;
    let well = RectF {
        x: well_x,
        y: well_y,
        width: well_w,
        height: well_h,
    };
    card_wells.push(well);

    labels.push(TextItem {
        rect: RectF {
            x: CONTENT_X + 14.0,
            y: row_y + 12.0,
            width: (well_x - (CONTENT_X + 22.0)).max(80.0),
            height: 20.0,
        },
        text: title,
        is_subtitle: false,
    });

    let count = items.len().max(1);
    let pad = 2.0;
    let gap = 2.0;
    let item_w = (well_w - pad * 2.0 - gap * ((count - 1) as f32)) / (count as f32);
    for (i, (lbl, active, action)) in items.iter().enumerate() {
        controls.push(SettingsControl {
            rect: RectF {
                x: well_x + pad + (i as f32) * (item_w + gap),
                y: well_y + pad,
                width: item_w,
                height: well_h - pad * 2.0,
            },
            label: lbl,
            subtitle: None,
            active: *active,
            scroll_fixed: false,
            kind: ControlKind::SegmentedItem,
            action: *action,
        });
    }
}

fn hit_test_layout_at(layout: &SettingsLayout, scroll_y: f32, lx: f32, ly: f32) -> Option<usize> {
    for (idx, ctrl) in layout.controls.iter().enumerate() {
        if ctrl.scroll_fixed && ctrl.rect.contains(lx, ly) {
            return Some(idx);
        }
    }
    if lx >= SIDEBAR_W && (HEADER_H..=SETTINGS_H - 2.0).contains(&ly) {
        let cy = ly + scroll_y;
        for (idx, ctrl) in layout.controls.iter().enumerate() {
            if !ctrl.scroll_fixed && ctrl.rect.contains(lx, cy) {
                return Some(idx);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn build_settings_layout(
    tab: SettingsTab,
    config: &ShellCustomizationConfig,
    hide_taskbar: bool,
    autostart_enabled: bool,
    autostart_subtitle: &'static str,
    intercept_win: bool,
    intercept_alt_tab: bool,
    quit_armed: bool,
    updater_phase: &UpdaterPhase,
) -> SettingsLayout {
    let mut controls = Vec::with_capacity(28);
    let mut cards = Vec::with_capacity(6);
    let mut labels = Vec::with_capacity(16);
    let mut shortcut_rows = Vec::new();
    let mut preview_card = None;
    let mut scale_badge_rect = None;
    let mut updates_hero_rect = None;

    // Fixed header ghost close button.
    controls.push(SettingsControl {
        rect: RectF {
            x: SETTINGS_W - 36.0,
            y: 11.0,
            width: 24.0,
            height: 24.0,
        },
        label: "Close",
        subtitle: None,
        active: false,
        scroll_fixed: true,
        kind: ControlKind::Close,
        action: SettingsAction::Close,
    });

    // Fixed left sidebar navigation items (`32 DIP` height, neutral translucent active pill).
    for (i, (t, lbl, icon)) in SettingsTab::ALL.into_iter().enumerate() {
        controls.push(SettingsControl {
            rect: RectF {
                x: 10.0,
                y: 74.0 + (i as f32) * 36.0,
                width: SIDEBAR_W - 20.0,
                height: 32.0,
            },
            label: lbl,
            subtitle: None,
            active: tab == t,
            scroll_fixed: true,
            kind: ControlKind::SidebarNav(icon),
            action: SettingsAction::Tab(t),
        });
    }

    let mut y = HEADER_H + 14.0;
    match tab {
        SettingsTab::Appearance => {
            let pv = RectF {
                x: CONTENT_X,
                y,
                width: CONTENT_W,
                height: 76.0,
            };
            preview_card = Some(pv);
            y = pv.bottom() + 14.0;

            // Group 1: Surface Theme Swatch Cards (external eyebrow).
            y += EYEBROW_H + EYEBROW_GAP;
            let theme_card_h = 78.0;
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: theme_card_h,
                },
                eyebrow: Some("SURFACE THEME"),
                dividers: Vec::new(),
                wells: Vec::new(),
            });
            let theme_items = [
                ("Obsidian", SurfaceThemePreset::Obsidian),
                ("Liquid", SurfaceThemePreset::LiquidGlass),
                ("Daylight", SurfaceThemePreset::DaylightGlass),
                ("Cyber", SurfaceThemePreset::CyberHud),
                ("Warm", SurfaceThemePreset::WarmStudio),
            ];
            let gap = 8.0;
            let sw_w = (CONTENT_W - 24.0 - gap * 4.0) / 5.0;
            for (i, (lbl, preset)) in theme_items.into_iter().enumerate() {
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 12.0 + (i as f32) * (sw_w + gap),
                        y: y + 10.0,
                        width: sw_w,
                        height: 58.0,
                    },
                    label: lbl,
                    subtitle: None,
                    active: config.surface_theme == preset,
                    scroll_fixed: false,
                    kind: ControlKind::ThemeCard(preset),
                    action: SettingsAction::Theme(preset),
                });
            }
            y += theme_card_h + 14.0;

            // Group 2: Accent Color Dots (external eyebrow).
            y += EYEBROW_H + EYEBROW_GAP;
            let accent_card_h = 48.0;
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: accent_card_h,
                },
                eyebrow: Some("ACCENT COLOR"),
                dividers: Vec::new(),
                wells: Vec::new(),
            });
            let accent_items = [
                ("Indigo", AccentColorPreset::Indigo),
                ("Emerald", AccentColorPreset::Emerald),
                ("Amber", AccentColorPreset::Amber),
                ("Rose", AccentColorPreset::Rose),
                ("Ice", AccentColorPreset::Ice),
            ];
            let a_gap = 6.0;
            let a_w = (CONTENT_W - 24.0 - a_gap * 4.0) / 5.0;
            for (i, (lbl, preset)) in accent_items.into_iter().enumerate() {
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 12.0 + (i as f32) * (a_w + a_gap),
                        y: y + 9.0,
                        width: a_w,
                        height: 30.0,
                    },
                    label: lbl,
                    subtitle: None,
                    active: config.accent_color == preset,
                    scroll_fixed: false,
                    kind: ControlKind::AccentSwatch(preset),
                    action: SettingsAction::Accent(preset),
                });
            }
            y += accent_card_h + 14.0;

            // Group 3: Shape Profile, Border Style, Animation Style (`44 DIP` rows).
            y += EYEBROW_H + EYEBROW_GAP;
            let geom_y = y;
            let geom_h = ROW_H * 3.0;
            let mut wells = Vec::with_capacity(3);
            let dividers = vec![geom_y + ROW_H, geom_y + ROW_H * 2.0];
            push_segmented_row(
                &mut controls,
                &mut labels,
                &mut wells,
                geom_y,
                "Shape Profile",
                &[
                    (
                        "Pill",
                        config.shape_profile == ShellShapeProfile::Pill,
                        SettingsAction::Shape(ShellShapeProfile::Pill),
                    ),
                    (
                        "Squircle",
                        config.shape_profile == ShellShapeProfile::Squircle,
                        SettingsAction::Shape(ShellShapeProfile::Squircle),
                    ),
                    (
                        "Sharp",
                        config.shape_profile == ShellShapeProfile::Sharp,
                        SettingsAction::Shape(ShellShapeProfile::Sharp),
                    ),
                ],
            );
            push_segmented_row(
                &mut controls,
                &mut labels,
                &mut wells,
                geom_y + ROW_H,
                "Border Style",
                &[
                    (
                        "Subtle",
                        config.border_style == ShellBorderStyle::Subtle,
                        SettingsAction::Border(ShellBorderStyle::Subtle),
                    ),
                    (
                        "Crisp",
                        config.border_style == ShellBorderStyle::Crisp,
                        SettingsAction::Border(ShellBorderStyle::Crisp),
                    ),
                ],
            );
            push_segmented_row(
                &mut controls,
                &mut labels,
                &mut wells,
                geom_y + ROW_H * 2.0,
                "Animation Style",
                &[
                    (
                        "Smooth",
                        config.animation_style == ShellAnimationStyle::Smooth,
                        SettingsAction::Anim(ShellAnimationStyle::Smooth),
                    ),
                    (
                        "Snappy",
                        config.animation_style == ShellAnimationStyle::Snappy,
                        SettingsAction::Anim(ShellAnimationStyle::Snappy),
                    ),
                    (
                        "Reduced",
                        config.animation_style == ShellAnimationStyle::Reduced,
                        SettingsAction::Anim(ShellAnimationStyle::Reduced),
                    ),
                ],
            );
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y: geom_y,
                    width: CONTENT_W,
                    height: geom_h,
                },
                eyebrow: Some("GEOMETRY & MOTION"),
                dividers,
                wells,
            });
            y += geom_h + 14.0;

            // Group 4: RESET APPEARANCE (2-step inline confirmation).
            y += EYEBROW_H + EYEBROW_GAP;
            controls.push(SettingsControl {
                rect: RectF {
                    x: CONTENT_X + 4.0,
                    y: y + 2.0,
                    width: CONTENT_W - 8.0,
                    height: ROW_H - 4.0,
                },
                label: if quit_armed {
                    "Click again to reset"
                } else {
                    "Reset Appearance to Defaults"
                },
                subtitle: Some("Restore default theme, accent, geometry, and motion settings"),
                active: quit_armed,
                scroll_fixed: false,
                kind: ControlKind::ResetRow,
                action: SettingsAction::ResetAppearanceDefaults,
            });
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: ROW_H,
                },
                eyebrow: Some("RESET"),
                dividers: Vec::new(),
                wells: Vec::new(),
            });
            y += ROW_H;
        }
        SettingsTab::Layout => {
            let pv = RectF {
                x: CONTENT_X,
                y,
                width: CONTENT_W,
                height: 76.0,
            };
            preview_card = Some(pv);
            y = pv.bottom() + 14.0;

            // Group 1: Visual Bar Position selector (external eyebrow).
            y += EYEBROW_H + EYEBROW_GAP;
            let pos = BarPosition::from_config(config);
            let pos_card_h = 108.0;
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: pos_card_h,
                },
                eyebrow: Some("BAR POSITION"),
                dividers: Vec::new(),
                wells: Vec::new(),
            });
            let mon_gap = 10.0;
            let mon_w = (CONTENT_W - 24.0 - mon_gap) * 0.5;
            for (i, (lbl, target_pos)) in
                [("Top", BarPosition::Top), ("Bottom", BarPosition::Bottom)]
                    .into_iter()
                    .enumerate()
            {
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 12.0 + (i as f32) * (mon_w + mon_gap),
                        y: y + 11.0,
                        width: mon_w,
                        height: 86.0,
                    },
                    label: lbl,
                    subtitle: None,
                    active: pos == target_pos,
                    scroll_fixed: false,
                    kind: ControlKind::MonitorCard(target_pos),
                    action: SettingsAction::BarPos(target_pos),
                });
            }
            y += pos_card_h + 14.0;

            // Group 2: Size Preset + Manual Scale interactive track & steppers.
            y += EYEBROW_H + EYEBROW_GAP;
            let size_y = y;
            let size_h = ROW_H + 74.0;
            let mut wells = Vec::with_capacity(1);
            let dividers = vec![size_y + ROW_H];
            push_segmented_row(
                &mut controls,
                &mut labels,
                &mut wells,
                size_y,
                "Size Preset",
                &[
                    (
                        "Compact",
                        config.bottom_dock_size == ShellSizePreset::Compact,
                        SettingsAction::SizePreset(ShellSizePreset::Compact),
                    ),
                    (
                        "Default",
                        config.bottom_dock_size == ShellSizePreset::Default,
                        SettingsAction::SizePreset(ShellSizePreset::Default),
                    ),
                    (
                        "Large",
                        config.bottom_dock_size == ShellSizePreset::Large,
                        SettingsAction::SizePreset(ShellSizePreset::Large),
                    ),
                ],
            );

            let scale_top = size_y + ROW_H + 10.0;
            labels.push(TextItem {
                rect: RectF {
                    x: CONTENT_X + 14.0,
                    y: scale_top,
                    width: CONTENT_W - 92.0,
                    height: 18.0,
                },
                text: "Manual Scale (75% - 115%)",
                is_subtitle: false,
            });
            scale_badge_rect = Some(RectF {
                x: CONTENT_X + CONTENT_W - 60.0,
                y: scale_top - 2.0,
                width: 46.0,
                height: 22.0,
            });

            let bar_y = size_y + ROW_H + 38.0;
            let btn_w = 26.0;
            let btn_h = 24.0;
            controls.push(SettingsControl {
                rect: RectF {
                    x: CONTENT_X + 14.0,
                    y: bar_y,
                    width: btn_w,
                    height: btn_h,
                },
                label: "-",
                subtitle: None,
                active: false,
                scroll_fixed: false,
                kind: ControlKind::StepperBtn,
                action: SettingsAction::ScaleDelta(-5),
            });
            let track_x = CONTENT_X + 14.0 + btn_w + 10.0;
            let track_w = CONTENT_W - 28.0 - btn_w * 2.0 - 20.0;
            controls.push(SettingsControl {
                rect: RectF {
                    x: track_x,
                    y: bar_y,
                    width: track_w,
                    height: btn_h,
                },
                label: "Scale",
                subtitle: None,
                active: false,
                scroll_fixed: false,
                kind: ControlKind::ScaleTrack,
                action: SettingsAction::ScaleBar,
            });
            controls.push(SettingsControl {
                rect: RectF {
                    x: CONTENT_X + CONTENT_W - 14.0 - btn_w,
                    y: bar_y,
                    width: btn_w,
                    height: btn_h,
                },
                label: "+",
                subtitle: None,
                active: false,
                scroll_fixed: false,
                kind: ControlKind::StepperBtn,
                action: SettingsAction::ScaleDelta(5),
            });

            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y: size_y,
                    width: CONTENT_W,
                    height: size_h,
                },
                eyebrow: Some("SIZING & SCALE"),
                dividers,
                wells,
            });
            y += size_h;
        }
        SettingsTab::Behavior => {
            // Group 1: SYSTEM & TASKBAR (`44 DIP` compact inset grouped rows).
            y += EYEBROW_H + EYEBROW_GAP;
            let group1: [(&'static str, &'static str, bool, SettingsAction); 4] = [
                (
                    "Start with Windows",
                    autostart_subtitle,
                    autostart_enabled,
                    SettingsAction::ToggleAutostart,
                ),
                (
                    "Hide Windows Taskbar",
                    "Keep the native taskbar hidden while running",
                    hide_taskbar,
                    SettingsAction::ToggleHideTaskbar,
                ),
                (
                    "Fullscreen Auto-Hide",
                    "Hide overlays during fullscreen games and videos",
                    config.auto_hide_pill_in_fullscreen,
                    SettingsAction::ToggleFullscreenAutoHide,
                ),
                (
                    "Auto-Hide Bar When Idle",
                    "Slide the bar out when idle and show a subtle edge indicator",
                    config.bottom_dock_idle_auto_hide,
                    SettingsAction::ToggleIdleAutoHide,
                ),
            ];
            let g1_h = (group1.len() as f32) * ROW_H;
            let mut g1_divs = Vec::new();
            for (i, (lbl, sub, on, act)) in group1.into_iter().enumerate() {
                let ry = y + (i as f32) * ROW_H;
                if i > 0 {
                    g1_divs.push(ry);
                }
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 4.0,
                        y: ry + 2.0,
                        width: CONTENT_W - 8.0,
                        height: ROW_H - 4.0,
                    },
                    label: lbl,
                    subtitle: Some(sub),
                    active: on,
                    scroll_fixed: false,
                    kind: ControlKind::ToggleRow,
                    action: act,
                });
            }
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: g1_h,
                },
                eyebrow: Some("SYSTEM & TASKBAR"),
                dividers: g1_divs,
                wells: Vec::new(),
            });
            y += g1_h + 14.0;

            // Group 2: HUD & NOTIFICATIONS.
            y += EYEBROW_H + EYEBROW_GAP;
            let group2: [(&'static str, &'static str, bool, SettingsAction); 4] = [
                (
                    "Suppress Native Toasts",
                    "Route desktop notifications into Top Pill",
                    config.suppress_native_toasts,
                    SettingsAction::ToggleSuppressToasts,
                ),
                (
                    "Hardware Volume/Brightness HUD",
                    "Show compact HUD on volume or brightness changes",
                    config.hardware_hud_enabled,
                    SettingsAction::ToggleHardwareHud,
                ),
                (
                    "Show Idle Battery",
                    "Display battery percentage on the resting Top Pill",
                    config.show_idle_battery,
                    SettingsAction::ToggleIdleBattery,
                ),
                (
                    "Pomodoro Chime",
                    "Play a subtle chime when sessions finish",
                    config.pomodoro_chime_enabled,
                    SettingsAction::TogglePomodoroChime,
                ),
            ];
            let g2_h = (group2.len() as f32 + 1.0) * ROW_H;
            let mut g2_divs = Vec::new();
            let mut g2_wells = Vec::new();
            for (i, (lbl, sub, on, act)) in group2.into_iter().enumerate() {
                let ry = y + (i as f32) * ROW_H;
                if i > 0 {
                    g2_divs.push(ry);
                }
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 4.0,
                        y: ry + 2.0,
                        width: CONTENT_W - 8.0,
                        height: ROW_H - 4.0,
                    },
                    label: lbl,
                    subtitle: Some(sub),
                    active: on,
                    scroll_fixed: false,
                    kind: ControlKind::ToggleRow,
                    action: act,
                });
            }
            let chime_y = y + (group2.len() as f32) * ROW_H;
            g2_divs.push(chime_y);
            push_segmented_row(
                &mut controls,
                &mut labels,
                &mut g2_wells,
                chime_y,
                "Chime Volume",
                &[
                    (
                        "Low",
                        config.pomodoro_chime_volume == PomodoroChimeVolume::Low,
                        SettingsAction::ChimeVolume(PomodoroChimeVolume::Low),
                    ),
                    (
                        "Medium",
                        config.pomodoro_chime_volume == PomodoroChimeVolume::Medium,
                        SettingsAction::ChimeVolume(PomodoroChimeVolume::Medium),
                    ),
                    (
                        "High",
                        config.pomodoro_chime_volume == PomodoroChimeVolume::High,
                        SettingsAction::ChimeVolume(PomodoroChimeVolume::High),
                    ),
                ],
            );
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: g2_h,
                },
                eyebrow: Some("HUD & NOTIFICATIONS"),
                dividers: g2_divs,
                wells: g2_wells,
            });
            y += g2_h + 14.0;

            // Group 3: KEYBOARD HOOKS.
            y += EYEBROW_H + EYEBROW_GAP;
            let group3: [(&'static str, &'static str, bool, SettingsAction); 2] = [
                (
                    "Intercept Win Key (WinSearch)",
                    "Expand unified WinSearch on solo Windows key tap",
                    intercept_win,
                    SettingsAction::ToggleWinKeyHook,
                ),
                (
                    "Intercept Alt+Tab (Window Switcher)",
                    "Expand unified horizontal switcher on Alt+Tab",
                    intercept_alt_tab,
                    SettingsAction::ToggleAltTabHook,
                ),
            ];
            let g3_h = (group3.len() as f32) * ROW_H;
            let mut g3_divs = Vec::new();
            for (i, (lbl, sub, on, act)) in group3.into_iter().enumerate() {
                let ry = y + (i as f32) * ROW_H;
                if i > 0 {
                    g3_divs.push(ry);
                }
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 4.0,
                        y: ry + 2.0,
                        width: CONTENT_W - 8.0,
                        height: ROW_H - 4.0,
                    },
                    label: lbl,
                    subtitle: Some(sub),
                    active: on,
                    scroll_fixed: false,
                    kind: ControlKind::ToggleRow,
                    action: act,
                });
            }
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: g3_h,
                },
                eyebrow: Some("KEYBOARD HOOKS"),
                dividers: g3_divs,
                wells: Vec::new(),
            });
            y += g3_h + 14.0;

            // Group 4: KEYBOARD & GESTURES cheatsheet (2-column compact card).
            y += EYEBROW_H + EYEBROW_GAP;
            const SHORTCUTS: [(&str, &str); 5] = [
                ("Open App Search", "Win"),
                ("Window Switcher", "Alt + Tab"),
                ("Quit LimzShell", "Ctrl + Alt + Q"),
                ("Adjust Volume / Brightness", "Scroll on Bar"),
                ("Switch Top Pill Tabs", "Scroll on Pill"),
            ];
            let sc_row_h = 30.0_f32;
            let sc_h = sc_row_h * (SHORTCUTS.len() as f32);
            let mut sc_divs = Vec::with_capacity(SHORTCUTS.len().saturating_sub(1));
            for (i, (act, keys)) in SHORTCUTS.into_iter().enumerate() {
                let ry = y + (i as f32) * sc_row_h;
                if i > 0 {
                    sc_divs.push(ry);
                }
                shortcut_rows.push(ShortcutRowItem {
                    rect: RectF {
                        x: CONTENT_X,
                        y: ry,
                        width: CONTENT_W,
                        height: sc_row_h,
                    },
                    action: act,
                    keys,
                });
            }
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: sc_h,
                },
                eyebrow: Some("KEYBOARD & GESTURES"),
                dividers: sc_divs,
                wells: Vec::new(),
            });
            y += sc_h + 14.0;

            // Group 5: SESSION (manual clean exit with 2-step confirmation).
            y += EYEBROW_H + EYEBROW_GAP;
            controls.push(SettingsControl {
                rect: RectF {
                    x: CONTENT_X + 4.0,
                    y: y + 2.0,
                    width: CONTENT_W - 8.0,
                    height: ROW_H - 4.0,
                },
                label: if quit_armed {
                    "Click again to quit"
                } else {
                    "Quit LimzShell"
                },
                subtitle: Some("Exit LimzShell and restore the Windows taskbar (Ctrl + Alt + Q)"),
                active: quit_armed,
                scroll_fixed: false,
                kind: ControlKind::DestructiveRow,
                action: SettingsAction::QuitApp,
            });
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y,
                    width: CONTENT_W,
                    height: ROW_H,
                },
                eyebrow: Some("SESSION"),
                dividers: Vec::new(),
                wells: Vec::new(),
            });
            y += ROW_H;
        }
        SettingsTab::Updates => {
            y += EYEBROW_H + EYEBROW_GAP;
            let hero_h = 196.0;
            let hero = RectF {
                x: CONTENT_X,
                y,
                width: CONTENT_W,
                height: hero_h,
            };
            updates_hero_rect = Some(hero);
            cards.push(SectionCard {
                rect: hero,
                eyebrow: Some("SOFTWARE & VERSION"),
                dividers: vec![hero.y + 68.0],
                wells: Vec::new(),
            });

            let (btn_label, btn_active) = match updater_phase {
                UpdaterPhase::Checking => ("Checking...", false),
                UpdaterPhase::UpdateAvailable { .. } => ("Download & Install", true),
                UpdaterPhase::Downloading { .. } => ("Downloading...", false),
                UpdaterPhase::ReadyToInstall { .. } => ("Install & Restart", true),
                UpdaterPhase::Idle | UpdaterPhase::UpToDate | UpdaterPhase::Error(_) => {
                    ("Check for Updates", true)
                }
            };
            controls.push(SettingsControl {
                rect: RectF {
                    x: hero.x + 16.0,
                    y: hero.bottom() - 48.0,
                    width: 178.0,
                    height: 34.0,
                },
                label: btn_label,
                subtitle: None,
                active: btn_active,
                scroll_fixed: false,
                kind: ControlKind::PrimaryCta,
                action: SettingsAction::UpdaterPrimaryAction,
            });
            controls.push(SettingsControl {
                rect: RectF {
                    x: hero.x + 16.0 + 178.0 + 10.0,
                    y: hero.bottom() - 48.0,
                    width: 152.0,
                    height: 34.0,
                },
                label: "Open Logs Folder",
                subtitle: None,
                active: true,
                scroll_fixed: false,
                kind: ControlKind::SecondaryButton,
                action: SettingsAction::OpenLogsFolder,
            });
            y += hero_h;
        }
    }

    SettingsLayout {
        controls,
        cards,
        labels,
        shortcut_rows,
        preview_card,
        scale_badge_rect,
        updates_hero_rect,
        content_height_dip: (y + SETTINGS_BOTTOM_PAD).ceil(),
    }
}

struct SettingsFormats {
    brand_title: IDWriteTextFormat,
    header_title: IDWriteTextFormat,
    eyebrow: IDWriteTextFormat,
    row_label: IDWriteTextFormat,
    row_subtitle: IDWriteTextFormat,
    badge: IDWriteTextFormat,
    pill: IDWriteTextFormat,
    nav: IDWriteTextFormat,
}

struct SettingsState {
    hwnd: HWND,
    scale: f32,
    visible: bool,
    tab: SettingsTab,
    scroll_y: f32,
    config: ShellCustomizationConfig,
    hide_taskbar: bool,
    autostart_enabled: bool,
    autostart_subtitle: &'static str,
    intercept_win: bool,
    intercept_alt_tab: bool,
    quit_confirm: QuitConfirmState,
    reset_confirm: QuitConfirmState,
    updater_status: UpdaterStatus,
    palette: ThemePalette,
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    surface: WindowRenderSurface,
    formats: SettingsFormats,
    core: Rc<RefCell<CoreBridge>>,
    layout: SettingsLayout,
    hovered_idx: Option<usize>,
    pending_broadcast: Option<ShellCustomizationConfig>,
    embedded_mode: bool,
    embedded_w: f32,
    embedded_h: f32,
    embedded_alpha: f32,
    embedded_radius: f32,
    last_win_x_px: Option<i32>,
    last_win_y_px: Option<i32>,
    last_region_sig: Vec<RegionRect>,
    pending_close_notify: bool,
    dirty: bool,
}

impl SettingsState {
    fn max_scroll(&self) -> f32 {
        (self.layout.content_height_dip - SETTINGS_H).max(0.0)
    }

    fn rebuild_controls(&mut self) {
        let now = Instant::now();
        let armed = match self.tab {
            SettingsTab::Appearance => self.reset_confirm.is_armed(now),
            _ => self.quit_confirm.is_armed(now),
        };
        self.layout = build_settings_layout(
            self.tab,
            &self.config,
            self.hide_taskbar,
            self.autostart_enabled,
            self.autostart_subtitle,
            self.intercept_win,
            self.intercept_alt_tab,
            armed,
            &self.updater_status.phase,
        );
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll());
        self.dirty = true;
    }

    fn reset_quit_confirm(&mut self) {
        let mut changed = false;
        if self.quit_confirm.reset() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
            }
            changed = true;
        }
        if self.reset_confirm.reset() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
            }
            changed = true;
        }
        if changed {
            self.rebuild_controls();
        }
    }

    fn hit_test_control(&self, lx: f32, ly: f32) -> Option<usize> {
        hit_test_layout_at(&self.layout, self.scroll_y, lx, ly)
    }

    fn apply_action(&mut self, action: SettingsAction, click_x: f32) {
        match action {
            SettingsAction::Close => {
                self.hide();
                return;
            }
            SettingsAction::Tab(t) => {
                if self.tab != t {
                    self.tab = t;
                    self.scroll_y = 0.0;
                    self.hovered_idx = None;
                    if self.quit_confirm.reset() {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
                        }
                    }
                    if self.reset_confirm.reset() {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
                        }
                    }
                    self.rebuild_controls();
                }
                return;
            }
            SettingsAction::Theme(v) => self.config.surface_theme = v,
            SettingsAction::Accent(v) => self.config.accent_color = v,
            SettingsAction::Shape(v) => self.config.shape_profile = v,
            SettingsAction::Border(v) => self.config.border_style = v,
            SettingsAction::Anim(v) => self.config.animation_style = v,
            SettingsAction::BarPos(pos) => pos.apply_to_config(&mut self.config),
            SettingsAction::SizePreset(v) => {
                self.config.top_pill_size = v;
                self.config.bottom_dock_size = v;
            }
            SettingsAction::ScaleDelta(d) => {
                let next = (self.config.bottom_dock_scale_percent as i16 + d).clamp(75, 115) as u16;
                self.config.top_pill_scale_percent = next;
                self.config.bottom_dock_scale_percent = next;
            }
            SettingsAction::ScaleBar => {
                if let Some(ctrl) = self
                    .layout
                    .controls
                    .iter()
                    .find(|c| c.action == SettingsAction::ScaleBar)
                {
                    let ratio =
                        ((click_x - ctrl.rect.x) / ctrl.rect.width.max(1.0)).clamp(0.0, 1.0);
                    let raw = 75.0 + ratio * 40.0;
                    let snapped = ((raw / 5.0).round() as u16 * 5).clamp(75, 115);
                    self.config.top_pill_scale_percent = snapped;
                    self.config.bottom_dock_scale_percent = snapped;
                }
            }
            SettingsAction::ToggleHideTaskbar => self.hide_taskbar = !self.hide_taskbar,
            SettingsAction::ToggleFullscreenAutoHide => {
                self.config.auto_hide_pill_in_fullscreen =
                    !self.config.auto_hide_pill_in_fullscreen;
            }
            SettingsAction::ToggleIdleAutoHide => {
                let next = !self.config.bottom_dock_idle_auto_hide;
                self.config.bottom_dock_idle_auto_hide = next;
                self.config.top_pill_idle_auto_hide = next;
            }
            SettingsAction::ToggleSuppressToasts => {
                self.config.suppress_native_toasts = !self.config.suppress_native_toasts;
            }
            SettingsAction::ToggleHardwareHud => {
                self.config.hardware_hud_enabled = !self.config.hardware_hud_enabled;
            }
            SettingsAction::ToggleIdleBattery => {
                self.config.show_idle_battery = !self.config.show_idle_battery;
            }
            SettingsAction::TogglePomodoroChime => {
                self.config.pomodoro_chime_enabled = !self.config.pomodoro_chime_enabled;
            }
            SettingsAction::ChimeVolume(v) => self.config.pomodoro_chime_volume = v,
            SettingsAction::ToggleWinKeyHook => {
                self.intercept_win = !self.intercept_win;
                self.core
                    .borrow_mut()
                    .set_hook_flags(self.intercept_win, self.intercept_alt_tab);
                self.rebuild_controls();
                return;
            }
            SettingsAction::ToggleAltTabHook => {
                self.intercept_alt_tab = !self.intercept_alt_tab;
                self.core
                    .borrow_mut()
                    .set_hook_flags(self.intercept_win, self.intercept_alt_tab);
                self.rebuild_controls();
                return;
            }
            SettingsAction::ToggleAutostart => {
                let target = !self.autostart_enabled;
                let core = self.core.borrow();
                self.autostart_enabled = core.set_autostart_enabled(target);
                self.autostart_subtitle = core.autostart_status_note();
                drop(core);
                self.rebuild_controls();
                return;
            }
            SettingsAction::ResetAppearanceDefaults => {
                match self.reset_confirm.on_click(Instant::now()) {
                    QuitConfirmOutcome::Armed => {
                        unsafe {
                            let _ = SetTimer(
                                self.hwnd,
                                TIMER_RESET_CONFIRM_ID,
                                QUIT_CONFIRM_TIMEOUT_MS as u32,
                                None,
                            );
                        }
                        self.rebuild_controls();
                        return;
                    }
                    QuitConfirmOutcome::Confirmed => {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
                        }
                        self.config = ShellCustomizationConfig::default();
                    }
                }
            }
            SettingsAction::OpenLogsFolder => {
                open_limzshell_logs_folder();
                return;
            }
            SettingsAction::QuitApp => {
                match self.quit_confirm.on_click(Instant::now()) {
                    QuitConfirmOutcome::Armed => {
                        unsafe {
                            let _ = SetTimer(
                                self.hwnd,
                                TIMER_QUIT_CONFIRM_ID,
                                QUIT_CONFIRM_TIMEOUT_MS as u32,
                                None,
                            );
                        }
                        self.rebuild_controls();
                    }
                    QuitConfirmOutcome::Confirmed => unsafe {
                        let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
                        PostQuitMessage(0);
                    },
                }
                return;
            }
            SettingsAction::UpdaterPrimaryAction => {
                match self.updater_status.phase {
                    UpdaterPhase::Idle | UpdaterPhase::UpToDate | UpdaterPhase::Error(_) => {
                        self.core.borrow().check_for_updates_async();
                    }
                    UpdaterPhase::UpdateAvailable { .. } => {
                        self.core.borrow().download_update_async();
                    }
                    UpdaterPhase::ReadyToInstall { .. } => {
                        if self.core.borrow().install_downloaded_update().is_ok() {
                            unsafe {
                                PostQuitMessage(0);
                            }
                        }
                    }
                    UpdaterPhase::Checking | UpdaterPhase::Downloading { .. } => {}
                }
                return;
            }
        }

        self.palette = ThemePalette::resolve(
            self.config.surface_theme,
            self.config.accent_color,
            self.config.border_style,
        );
        let (mon_rect, scale) = primary_monitor_rect_and_scale();
        self.core.borrow_mut().save_and_apply_customization(
            &self.config,
            self.hide_taskbar,
            mon_rect.into(),
            scale,
        );
        self.pending_broadcast = Some(self.config.clone());
        self.rebuild_controls();
    }

    fn sync_window_region(&mut self) {
        if !self.visible {
            apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
            return;
        }
        let (w, h, r) = if self.embedded_mode {
            if self.embedded_w <= 2.0 || self.embedded_h <= 2.0 {
                apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
                return;
            }
            (
                self.embedded_w.clamp(1.0, SETTINGS_W),
                self.embedded_h.clamp(1.0, SETTINGS_H),
                self.embedded_radius.max(4.0),
            )
        } else {
            (SETTINGS_W, SETTINGS_H, 16.0)
        };
        let rect = RectF {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
        };
        let rects = compute_dock_overlay_region_rects(rect, r, self.scale);
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    fn refresh_live_state_before_open(&mut self) {
        let (_, scale) = primary_monitor_rect_and_scale();
        self.scale = scale;
        let (iw, ia) = self.core.borrow().hook_flags();
        self.intercept_win = iw;
        self.intercept_alt_tab = ia;
        self.hide_taskbar = self.core.borrow().taskbar_settings().hide_taskbar;
        self.autostart_enabled = self.core.borrow().is_autostart_enabled();
        self.autostart_subtitle = self.core.borrow().autostart_status_note();
        self.updater_status = self.core.borrow().updater_status_snapshot();
        self.rebuild_controls();

        let w_px = (SETTINGS_W * scale).round() as u32;
        let h_px = (SETTINGS_H * scale).round() as u32;
        if self.surface.width_px != w_px || self.surface.height_px != h_px {
            let mut dev = self.gpu.borrow_mut();
            let _ = self.surface.resize(&mut dev, w_px, h_px, scale);
        }
    }

    fn open_embedded(&mut self, body: Option<EmbeddedBodySnapshot>) {
        self.refresh_live_state_before_open();
        self.embedded_mode = true;
        self.pending_close_notify = false;
        self.visible = true;
        self.last_win_x_px = None;
        self.last_win_y_px = None;

        let w_px = (SETTINGS_W * self.scale).round() as i32;
        let h_px = (SETTINGS_H * self.scale).round() as i32;
        let (x, y) = if let Some(b) = body {
            self.embedded_w = b.width_dip.clamp(1.0, SETTINGS_W);
            self.embedded_h = b.height_dip.clamp(1.0, SETTINGS_H);
            self.embedded_radius = b.radius_dip.max(4.0);
            self.embedded_alpha = ((b.expand_progress - 0.15) / 0.85).clamp(0.0, 1.0);
            (b.screen_x_px, b.screen_y_px)
        } else {
            let (mon_rect, _) = primary_monitor_rect_and_scale();
            self.embedded_w = SETTINGS_W;
            self.embedded_h = SETTINGS_H;
            self.embedded_radius = 16.0;
            self.embedded_alpha = 1.0;
            (
                mon_rect.left + ((mon_rect.right - mon_rect.left) - w_px) / 2,
                mon_rect.top + ((mon_rect.bottom - mon_rect.top) - h_px) / 2,
            )
        };
        self.last_win_x_px = Some(x);
        self.last_win_y_px = Some(y);
        self.dirty = true;
        self.sync_window_region();
        let _ = self.render_if_dirty();
        let _ = self.gpu.borrow().commit();
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w_px, h_px, SWP_SHOWWINDOW);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    fn sync_embedded_body(&mut self, body: Option<EmbeddedBodySnapshot>) {
        if !self.visible || !self.embedded_mode {
            return;
        }
        let Some(body) = body else {
            self.hide_internal(false);
            return;
        };
        if self.last_win_x_px != Some(body.screen_x_px)
            || self.last_win_y_px != Some(body.screen_y_px)
        {
            self.last_win_x_px = Some(body.screen_x_px);
            self.last_win_y_px = Some(body.screen_y_px);
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    body.screen_x_px,
                    body.screen_y_px,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE,
                );
            }
        }
        let next_w = body.width_dip.clamp(1.0, SETTINGS_W);
        let next_h = body.height_dip.clamp(1.0, SETTINGS_H);
        let next_r = body.radius_dip.max(4.0);
        let next_alpha = ((body.expand_progress - 0.15) / 0.85).clamp(0.0, 1.0);
        if (self.embedded_w - next_w).abs() > 0.25
            || (self.embedded_h - next_h).abs() > 0.25
            || (self.embedded_radius - next_r).abs() > 0.25
            || (self.embedded_alpha - next_alpha).abs() > 0.01
        {
            self.embedded_w = next_w;
            self.embedded_h = next_h;
            self.embedded_radius = next_r;
            self.embedded_alpha = next_alpha;
            self.dirty = true;
            self.sync_window_region();
        }
    }

    fn hide_internal(&mut self, notify_dock: bool) {
        if !self.visible {
            return;
        }
        self.reset_quit_confirm();
        self.visible = false;
        if notify_dock && self.embedded_mode {
            self.pending_close_notify = true;
        }
        self.sync_window_region();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn hide(&mut self) {
        self.hide_internal(true);
    }

    fn render_if_dirty(&mut self) -> bool {
        if !self.visible || !self.dirty {
            return false;
        }
        self.dirty = false;
        if self.surface.generation != self.gpu.borrow().generation() {
            let dev = self.gpu.borrow();
            if let Ok(surf) = dev.create_window_surface(
                self.hwnd,
                self.surface.width_px,
                self.surface.height_px,
                self.scale,
            ) {
                self.surface = surf;
            }
        }
        let res = self.draw_frame();
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                let _ = self.gpu.borrow_mut().recreate();
                let dev = self.gpu.borrow();
                if let Ok(surf) = dev.create_window_surface(
                    self.hwnd,
                    self.surface.width_px,
                    self.surface.height_px,
                    self.scale,
                ) {
                    self.surface = surf;
                    let _ = self.draw_frame();
                }
            }
        }
        true
    }

    fn draw_frame(&self) -> windows::core::Result<()> {
        let ctx = &self.surface.d2d_ctx;
        let p = self.palette;

        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let inset = if self.embedded_mode { 1.0 } else { 2.0 };
            let shell_r = if self.embedded_mode {
                (self.embedded_radius - 1.0).max(4.0)
            } else {
                16.0
            };
            let clip_w = if self.embedded_mode {
                self.embedded_w.clamp(2.0, SETTINGS_W)
            } else {
                SETTINGS_W
            };
            let clip_h = if self.embedded_mode {
                self.embedded_h.clamp(2.0, SETTINGS_H)
            } else {
                SETTINGS_H
            };
            let shell = RectF {
                x: inset,
                y: inset,
                width: (SETTINGS_W - inset * 2.0).max(2.0),
                height: (SETTINGS_H - inset * 2.0).max(2.0),
            };
            let embedded_layer = if self.embedded_mode {
                let clip_rect = RectF {
                    x: inset,
                    y: inset,
                    width: (clip_w - inset * 2.0).max(1.0),
                    height: (clip_h - inset * 2.0).max(1.0),
                };
                let clip_r = shell_r
                    .min(clip_rect.width * 0.5)
                    .min(clip_rect.height * 0.5)
                    .max(1.0);
                let geom = self
                    .gpu
                    .borrow()
                    .d2d_factory
                    .CreateRoundedRectangleGeometry(&rr(clip_rect, clip_r))?;
                let params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: to_d2d_rect(clip_rect),
                    geometricMask: ManuallyDrop::new(Some(geom.into())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: self.embedded_alpha.clamp(0.0, 1.0),
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                ctx.PushLayer(&params, None);
                Some(params)
            } else {
                None
            };

            self.surface.solid_brush.SetColor(&p.surface_mid.to_d2d());
            ctx.FillRoundedRectangle(&rr(shell, shell_r), &self.surface.solid_brush);

            // Deeper left sidebar panel clipped to left column.
            ctx.PushAxisAlignedClip(
                &to_d2d_rect(RectF {
                    x: inset,
                    y: inset,
                    width: SIDEBAR_W - inset,
                    height: SETTINGS_H - inset * 2.0,
                }),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            self.surface
                .solid_brush
                .SetColor(&p.surface_bottom.to_d2d());
            ctx.FillRoundedRectangle(&rr(shell, shell_r), &self.surface.solid_brush);
            ctx.PopAxisAlignedClip();

            // Subtle 6% vertical hairline divider between sidebar and content pane.
            let sidebar_div = if p.is_light {
                Rgba::from_hex(0x0F172A, 0.08)
            } else {
                Rgba::from_hex(0xFFFFFF, 0.06)
            };
            self.surface.solid_brush.SetColor(&sidebar_div.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: SIDEBAR_W,
                    y: 2.0,
                },
                D2D_POINT_2F {
                    x: SIDEBAR_W,
                    y: SETTINGS_H - 2.0,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );

            // Top specular rim.
            self.surface.solid_brush.SetColor(&p.specular_top.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F { x: 18.0, y: 3.0 },
                D2D_POINT_2F {
                    x: SETTINGS_W - 18.0,
                    y: 3.0,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );

            // Restrained sidebar brand header: calm 26x26 glass well (no neon accent box).
            let brand_badge = RectF {
                x: 14.0,
                y: 16.0,
                width: 26.0,
                height: 26.0,
            };
            self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(brand_badge, 7.0), &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&sidebar_div.to_d2d());
            ctx.DrawRoundedRectangle(&rr(brand_badge, 7.0), &self.surface.solid_brush, 1.0, None);
            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &self.surface.solid_brush,
                    LucideIcon::Settings,
                    brand_badge.x + brand_badge.width * 0.5,
                    brand_badge.y + brand_badge.height * 0.5,
                    13.5,
                    p.text_secondary,
                );
            }
            self.draw_text(
                "LimzShell",
                &self.formats.brand_title,
                RectF {
                    x: 48.0,
                    y: 13.0,
                    width: SIDEBAR_W - 56.0,
                    height: 18.0,
                },
                p.text_primary,
            );
            self.draw_tabular_text(
                current_app_version(),
                &self.formats.row_subtitle,
                RectF {
                    x: 48.0,
                    y: 31.0,
                    width: SIDEBAR_W - 56.0,
                    height: 14.0,
                },
                p.text_muted,
            );

            // Right header title + subtle hairline divider.
            self.draw_text(
                self.tab.title(),
                &self.formats.header_title,
                RectF {
                    x: CONTENT_X,
                    y: 13.0,
                    width: 280.0,
                    height: 22.0,
                },
                p.text_primary,
            );
            self.surface.solid_brush.SetColor(&sidebar_div.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: SIDEBAR_W + 1.0,
                    y: HEADER_H,
                },
                D2D_POINT_2F {
                    x: SETTINGS_W - 2.0,
                    y: HEADER_H,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );

            // Fixed chrome controls (sidebar tabs + close button).
            for (idx, ctrl) in self.layout.controls.iter().enumerate() {
                if ctrl.scroll_fixed {
                    self.draw_control(idx, ctrl, p);
                }
            }

            // Scrollable right content pane.
            ctx.PushAxisAlignedClip(
                &to_d2d_rect(RectF {
                    x: SIDEBAR_W + 1.0,
                    y: HEADER_H + 1.0,
                    width: SETTINGS_W - SIDEBAR_W - 3.0,
                    height: SETTINGS_H - HEADER_H - 3.0,
                }),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            ctx.SetTransform(&Matrix3x2::translation(0.0, -self.scroll_y));

            if let Some(pv) = self.layout.preview_card {
                self.draw_live_bar_preview(pv, p);
            }

            for card in &self.layout.cards {
                if let Some(eyebrow) = card.eyebrow {
                    self.draw_text(
                        eyebrow,
                        &self.formats.eyebrow,
                        RectF {
                            x: card.rect.x + 2.0,
                            y: card.rect.y - EYEBROW_H - EYEBROW_GAP,
                            width: card.rect.width - 4.0,
                            height: EYEBROW_H,
                        },
                        p.text_muted,
                    );
                }
                self.surface.solid_brush.SetColor(&p.card_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(card.rect, 10.0), &self.surface.solid_brush);
                self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                ctx.DrawRoundedRectangle(
                    &rr(card.rect, 10.0),
                    &self.surface.solid_brush,
                    1.0,
                    None,
                );
                for &div_y in &card.dividers {
                    self.surface.solid_brush.SetColor(&p.divider.to_d2d());
                    ctx.DrawLine(
                        D2D_POINT_2F {
                            x: card.rect.x + 14.0,
                            y: div_y,
                        },
                        D2D_POINT_2F {
                            x: card.rect.right() - 14.0,
                            y: div_y,
                        },
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                }
                for well in &card.wells {
                    self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(*well, 7.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(*well, 7.0), &self.surface.solid_brush, 1.0, None);
                }
            }

            for item in &self.layout.labels {
                let (fmt, col) = if item.is_subtitle {
                    (&self.formats.row_subtitle, p.text_secondary)
                } else {
                    (&self.formats.row_label, p.text_primary)
                };
                self.draw_text(item.text, fmt, item.rect, col);
            }

            for sc in &self.layout.shortcut_rows {
                let key_w = ((sc.keys.chars().count() as f32) * 6.5 + 18.0).clamp(44.0, 128.0);
                let key_h = 20.0_f32;
                let key_r = RectF {
                    x: sc.rect.right() - 14.0 - key_w,
                    y: sc.rect.y + (sc.rect.height - key_h) * 0.5,
                    width: key_w,
                    height: key_h,
                };
                self.draw_text(
                    sc.action,
                    &self.formats.row_label,
                    RectF {
                        x: sc.rect.x + 14.0,
                        y: sc.rect.y + (sc.rect.height - 16.0) * 0.5,
                        width: (key_r.x - sc.rect.x - 24.0).max(40.0),
                        height: 16.0,
                    },
                    p.text_body,
                );
                self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(key_r, 5.0), &self.surface.solid_brush);
                self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(key_r, 5.0), &self.surface.solid_brush, 1.0, None);
                self.draw_text(sc.keys, &self.formats.badge, key_r, p.text_primary);
            }

            if let Some(badge_r) = self.layout.scale_badge_rect {
                self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(badge_r, 6.0), &self.surface.solid_brush);
                self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(badge_r, 6.0), &self.surface.solid_brush, 1.0, None);
                let scale_s = format!("{}%", self.config.bottom_dock_scale_percent);
                self.draw_tabular_text(&scale_s, &self.formats.badge, badge_r, p.text_primary);
            }

            if let Some(hero) = self.layout.updates_hero_rect {
                self.draw_updates_hero_content(hero, p);
            }

            for (idx, ctrl) in self.layout.controls.iter().enumerate() {
                if !ctrl.scroll_fixed {
                    self.draw_control(idx, ctrl, p);
                }
            }

            ctx.SetTransform(&Matrix3x2::identity());
            ctx.PopAxisAlignedClip();

            // Subtle scroll indicator thumb when content exceeds viewport.
            let max_s = self.max_scroll();
            if max_s > 1.0 {
                let track_h = SETTINGS_H - HEADER_H - 20.0;
                let ratio =
                    ((SETTINGS_H - HEADER_H) / self.layout.content_height_dip).clamp(0.2, 0.9);
                let thumb_h = (track_h * ratio).max(28.0);
                let progress = (self.scroll_y / max_s).clamp(0.0, 1.0);
                let thumb_y = HEADER_H + 10.0 + progress * (track_h - thumb_h);
                let thumb = RectF {
                    x: SETTINGS_W - 8.0,
                    y: thumb_y,
                    width: 3.0,
                    height: thumb_h,
                };
                self.surface.solid_brush.SetColor(&p.text_muted.to_d2d());
                ctx.FillRoundedRectangle(&rr(thumb, 1.5), &self.surface.solid_brush);
            }

            // Crisp outer border only in standalone mode; embedded mode reuses BottomDockHost's shell border.
            if !self.embedded_mode {
                self.surface.solid_brush.SetColor(&p.border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(shell, shell_r), &self.surface.solid_brush, 1.0, None);
            }

            if let Some(layer_params) = embedded_layer {
                ctx.PopLayer();
                let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
                let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
            }

            ctx.EndDraw(None, None)?;
            let hr = self.surface.swap_chain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(windows::core::Error::from(hr));
            }
        }
        Ok(())
    }

    fn draw_live_bar_preview(&self, rect: RectF, p: ThemePalette) {
        let ctx = &self.surface.d2d_ctx;
        let pos = BarPosition::from_config(&self.config);
        let cap_r = match self.config.shape_profile {
            ShellShapeProfile::Pill => 7.0,
            ShellShapeProfile::Squircle => 5.0,
            ShellShapeProfile::Sharp => 2.5,
        };
        let border_w = if self.config.border_style == ShellBorderStyle::Crisp {
            1.3
        } else {
            0.9
        };
        unsafe {
            // Miniature desktop backdrop inside rounded card.
            let backdrop_bg = if p.is_light {
                Rgba::from_hex(0xDCE5F2, 1.0)
            } else {
                p.well_bg
            };
            self.surface.solid_brush.SetColor(&backdrop_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(rect, 12.0), &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(rect, 12.0), &self.surface.solid_brush, 1.0, None);

            // Subtle label in opposite vertical corner.
            let label_y = match pos {
                BarPosition::Top => rect.bottom() - 22.0,
                BarPosition::Bottom => rect.y + 8.0,
            };
            self.draw_text(
                "Live Preview",
                &self.formats.row_subtitle,
                RectF {
                    x: rect.x + 12.0,
                    y: label_y,
                    width: 120.0,
                    height: 14.0,
                },
                p.text_muted,
            );

            // 6 modular Floating Split Bar capsules: Stats | Weather | Pill | Apps | Controls | Settings.
            let widths = [52.0_f32, 30.0, 62.0, 92.0, 56.0, 16.0];
            let gap = 5.0;
            let bar_h = 15.0;
            let total_w: f32 = widths.iter().sum::<f32>() + gap * 5.0;
            let mut x = rect.x + (rect.width - total_w) * 0.5;
            let bar_y = match pos {
                BarPosition::Top => rect.y + 12.0,
                BarPosition::Bottom => rect.bottom() - 12.0 - bar_h,
            };

            for (i, w) in widths.into_iter().enumerate() {
                let cap = RectF {
                    x,
                    y: bar_y,
                    width: w,
                    height: bar_h,
                };
                self.surface.solid_brush.SetColor(&p.surface_mid.to_d2d());
                ctx.FillRoundedRectangle(&rr(cap, cap_r), &self.surface.solid_brush);
                self.surface.solid_brush.SetColor(&p.border.to_d2d());
                ctx.DrawRoundedRectangle(
                    &rr(cap, cap_r),
                    &self.surface.solid_brush,
                    border_w,
                    None,
                );

                // Minimal interior cues per capsule.
                let cy = cap.y + cap.height * 0.5;
                match i {
                    0 => {
                        self.surface
                            .solid_brush
                            .SetColor(&p.text_secondary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 7.0,
                                    y: cy - 1.5,
                                    width: 16.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &self.surface.solid_brush,
                        );
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 28.0,
                                    y: cy - 1.5,
                                    width: 14.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &self.surface.solid_brush,
                        );
                    }
                    1 => {
                        self.surface
                            .solid_brush
                            .SetColor(&p.brightness_fill.to_d2d());
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: cap.x + 9.0,
                                    y: cy,
                                },
                                radiusX: 2.5,
                                radiusY: 2.5,
                            },
                            &self.surface.solid_brush,
                        );
                        self.surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 15.0,
                                    y: cy - 1.5,
                                    width: 9.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &self.surface.solid_brush,
                        );
                    }
                    2 => {
                        self.surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 15.0,
                                    y: cy - 2.0,
                                    width: 32.0,
                                    height: 4.0,
                                },
                                2.0,
                            ),
                            &self.surface.solid_brush,
                        );
                    }
                    3 => {
                        // Tiny Search glyph cue + hairline divider + 4 pinned app tiles.
                        {
                            let gpu = self.gpu.borrow();
                            draw_lucide_centered(
                                ctx,
                                &gpu,
                                &self.surface.solid_brush,
                                LucideIcon::Search,
                                cap.x + 9.0,
                                cy,
                                6.5,
                                p.text_secondary,
                            );
                        }
                        self.surface.solid_brush.SetColor(&p.divider.to_d2d());
                        ctx.DrawLine(
                            D2D_POINT_2F {
                                x: cap.x + 16.0,
                                y: cap.y + 3.5,
                            },
                            D2D_POINT_2F {
                                x: cap.x + 16.0,
                                y: cap.bottom() - 3.5,
                            },
                            &self.surface.solid_brush,
                            0.8,
                            None,
                        );
                        for k in 0..4 {
                            let col = if k == 1 { p.accent } else { p.text_secondary };
                            self.surface.solid_brush.SetColor(&col.to_d2d());
                            let ix = cap.x + 21.0 + (k as f32) * 16.5;
                            ctx.FillRoundedRectangle(
                                &rr(
                                    RectF {
                                        x: ix,
                                        y: cy - 3.5,
                                        width: 7.0,
                                        height: 7.0,
                                    },
                                    2.0,
                                ),
                                &self.surface.solid_brush,
                            );
                        }
                    }
                    4 => {
                        self.surface
                            .solid_brush
                            .SetColor(&p.text_secondary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 8.0,
                                    y: cy - 1.5,
                                    width: 18.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &self.surface.solid_brush,
                        );
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 32.0,
                                    y: cy - 1.5,
                                    width: 16.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &self.surface.solid_brush,
                        );
                    }
                    5 => {
                        self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: cap.x + cap.width * 0.5,
                                    y: cy,
                                },
                                radiusX: 2.6,
                                radiusY: 2.6,
                            },
                            &self.surface.solid_brush,
                        );
                    }
                    _ => {}
                }
                x += w + gap;
            }
        }
    }

    fn draw_updates_hero_content(&self, hero: RectF, p: ThemePalette) {
        let ctx = &self.surface.d2d_ctx;
        unsafe {
            let icon_box = RectF {
                x: hero.x + 16.0,
                y: hero.y + 16.0,
                width: 36.0,
                height: 36.0,
            };
            self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(icon_box, 9.0), &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(icon_box, 9.0), &self.surface.solid_brush, 1.0, None);
            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &self.surface.solid_brush,
                    LucideIcon::Settings,
                    icon_box.x + icon_box.width * 0.5,
                    icon_box.y + icon_box.height * 0.5,
                    17.0,
                    p.text_secondary,
                );
            }

            self.draw_text(
                "LimzShell",
                &self.formats.header_title,
                RectF {
                    x: icon_box.right() + 12.0,
                    y: hero.y + 16.0,
                    width: 110.0,
                    height: 22.0,
                },
                p.text_primary,
            );
            let ver_badge = RectF {
                x: icon_box.right() + 100.0,
                y: hero.y + 17.0,
                width: 56.0,
                height: 20.0,
            };
            self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(ver_badge, 6.0), &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(ver_badge, 6.0), &self.surface.solid_brush, 1.0, None);
            let ver_str = format!("v{}", current_app_version());
            self.draw_tabular_text(&ver_str, &self.formats.badge, ver_badge, p.text_primary);

            let eng_pill = RectF {
                x: icon_box.right() + 12.0,
                y: hero.y + 42.0,
                width: 214.0,
                height: 18.0,
            };
            self.draw_text(
                "Rust + Direct2D + DirectComposition",
                &self.formats.row_subtitle,
                eng_pill,
                p.text_secondary,
            );

            // Live updater status line with semantic tone.
            let status_text = format_updater_status_summary(&self.updater_status.phase);
            let status_col = match self.updater_status.phase {
                UpdaterPhase::UpdateAvailable { .. } | UpdaterPhase::ReadyToInstall { .. } => {
                    p.accent
                }
                UpdaterPhase::UpToDate => p.semantic_emerald,
                UpdaterPhase::Error(_) => p.semantic_crimson,
                _ => p.text_secondary,
            };
            self.draw_text(
                "Software Update",
                &self.formats.row_label,
                RectF {
                    x: hero.x + 16.0,
                    y: hero.y + 82.0,
                    width: hero.width - 32.0,
                    height: 18.0,
                },
                p.text_primary,
            );
            self.draw_text(
                &status_text,
                &self.formats.row_subtitle,
                RectF {
                    x: hero.x + 16.0,
                    y: hero.y + 104.0,
                    width: hero.width - 32.0,
                    height: 18.0,
                },
                status_col,
            );

            // Progress bar while downloading.
            if let UpdaterPhase::Downloading { percent, .. } = self.updater_status.phase {
                let track = RectF {
                    x: hero.x + 16.0,
                    y: hero.y + 130.0,
                    width: hero.width - 32.0,
                    height: 6.0,
                };
                self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(track, 3.0), &self.surface.solid_brush);
                let fill_w = (track.width * (percent.min(100) as f32 / 100.0)).max(6.0);
                self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                ctx.FillRoundedRectangle(
                    &rr(
                        RectF {
                            x: track.x,
                            y: track.y,
                            width: fill_w,
                            height: track.height,
                        },
                        3.0,
                    ),
                    &self.surface.solid_brush,
                );
            }
        }
    }

    fn draw_control(&self, idx: usize, ctrl: &SettingsControl, p: ThemePalette) {
        let ctx = &self.surface.d2d_ctx;
        let hov = self.hovered_idx == Some(idx);

        unsafe {
            match ctrl.kind {
                ControlKind::Close => {
                    // Ghost close button: 100% transparent at rest, subtle neutral fill on hover.
                    if hov {
                        self.surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &self.surface.solid_brush);
                    }
                    let col = if hov { p.text_primary } else { p.text_muted };
                    let gpu = self.gpu.borrow();
                    draw_lucide_centered(
                        ctx,
                        &gpu,
                        &self.surface.solid_brush,
                        LucideIcon::X,
                        ctrl.rect.x + ctrl.rect.width * 0.5,
                        ctrl.rect.y + ctrl.rect.height * 0.5,
                        13.0,
                        col,
                    );
                }
                ControlKind::SidebarNav(icon) => {
                    // Neutral translucent active pill (no neon accent block, no vertical left stripe).
                    let active_bg = if p.is_light {
                        Rgba::from_hex(0x0F172A, 0.07)
                    } else {
                        Rgba::from_hex(0xFFFFFF, 0.08)
                    };
                    let subtle_hov = if p.is_light {
                        Rgba::from_hex(0x0F172A, 0.04)
                    } else {
                        Rgba::from_hex(0xFFFFFF, 0.04)
                    };
                    if ctrl.active {
                        self.surface.solid_brush.SetColor(&active_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &self.surface.solid_brush);
                    } else if hov {
                        self.surface.solid_brush.SetColor(&subtle_hov.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &self.surface.solid_brush);
                    }
                    let fg = if ctrl.active || hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    let icon_col = if ctrl.active {
                        p.accent
                    } else if hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &self.surface.solid_brush,
                            icon,
                            ctrl.rect.x + 16.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            13.5,
                            icon_col,
                        );
                    }
                    self.draw_text(
                        ctrl.label,
                        &self.formats.nav,
                        RectF {
                            x: ctrl.rect.x + 32.0,
                            y: ctrl.rect.y + 7.0,
                            width: ctrl.rect.width - 38.0,
                            height: 18.0,
                        },
                        fg,
                    );
                }
                ControlKind::ThemeCard(preset) => {
                    let (sw_bg, sw_bdr, sw_ink) = theme_swatch_preview(preset);
                    let card_bg = if ctrl.active {
                        p.tile_active_bg
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.well_bg
                    };
                    let card_bdr = if ctrl.active { p.accent } else { p.card_border };
                    self.surface.solid_brush.SetColor(&card_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 10.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&card_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(ctrl.rect, 10.0),
                        &self.surface.solid_brush,
                        if ctrl.active { 1.4 } else { 1.0 },
                        None,
                    );

                    // Mini surface preview inside card (`R_inner = 6.0`).
                    let swatch = RectF {
                        x: ctrl.rect.x + 6.0,
                        y: ctrl.rect.y + 6.0,
                        width: ctrl.rect.width - 12.0,
                        height: 28.0,
                    };
                    self.surface.solid_brush.SetColor(&sw_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(swatch, 6.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&sw_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(swatch, 6.0),
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                    self.surface.solid_brush.SetColor(&sw_ink.to_d2d());
                    ctx.FillRoundedRectangle(
                        &rr(
                            RectF {
                                x: swatch.x + 8.0,
                                y: swatch.y + 12.0,
                                width: 22.0,
                                height: 3.5,
                            },
                            1.75,
                        ),
                        &self.surface.solid_brush,
                    );
                    self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F {
                                x: swatch.right() - 10.0,
                                y: swatch.y + 14.0,
                            },
                            radiusX: 3.2,
                            radiusY: 3.2,
                        },
                        &self.surface.solid_brush,
                    );

                    if ctrl.active {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &self.surface.solid_brush,
                            LucideIcon::Check,
                            ctrl.rect.right() - 12.0,
                            ctrl.rect.bottom() - 12.0,
                            10.0,
                            p.accent,
                        );
                    }

                    let lbl_r = RectF {
                        x: ctrl.rect.x + 4.0,
                        y: swatch.bottom() + 4.0,
                        width: ctrl.rect.width - if ctrl.active { 20.0 } else { 8.0 },
                        height: 16.0,
                    };
                    self.draw_text(
                        ctrl.label,
                        &self.formats.badge,
                        lbl_r,
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_body
                        },
                    );
                }
                ControlKind::AccentSwatch(preset) => {
                    if hov {
                        self.surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &self.surface.solid_brush);
                    }
                    let dot_col = accent_swatch_rgba(preset);
                    let dot_cx = ctrl.rect.x + 15.0;
                    let dot_cy = ctrl.rect.y + ctrl.rect.height * 0.5;
                    self.surface.solid_brush.SetColor(&dot_col.to_d2d());
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F {
                                x: dot_cx,
                                y: dot_cy,
                            },
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &self.surface.solid_brush,
                    );
                    if ctrl.active {
                        let ring_col = if p.is_light {
                            Rgba::from_hex(0x0F172A, 0.45)
                        } else {
                            Rgba::from_hex(0xFFFFFF, 0.65)
                        };
                        self.surface.solid_brush.SetColor(&ring_col.to_d2d());
                        ctx.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: dot_cx,
                                    y: dot_cy,
                                },
                                radiusX: 9.5,
                                radiusY: 9.5,
                            },
                            &self.surface.solid_brush,
                            1.3,
                            None,
                        );
                    }
                    self.draw_text(
                        ctrl.label,
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x + 26.0,
                            y: ctrl.rect.y,
                            width: ctrl.rect.width - 28.0,
                            height: ctrl.rect.height,
                        },
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_secondary
                        },
                    );
                }
                ControlKind::SegmentedItem => {
                    if ctrl.active {
                        let active_fill = if p.is_light {
                            Rgba::from_hex(0xFFFFFF, 1.0)
                        } else {
                            Rgba::from_hex(0xFFFFFF, 0.10)
                        };
                        let top_spec = if p.is_light {
                            Rgba::from_hex(0x0F172A, 0.08)
                        } else {
                            Rgba::from_hex(0xFFFFFF, 0.14)
                        };
                        self.surface.solid_brush.SetColor(&active_fill.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 5.0), &self.surface.solid_brush);
                        self.surface.solid_brush.SetColor(&top_spec.to_d2d());
                        ctx.DrawLine(
                            D2D_POINT_2F {
                                x: ctrl.rect.x + 5.0,
                                y: ctrl.rect.y + 0.5,
                            },
                            D2D_POINT_2F {
                                x: ctrl.rect.right() - 5.0,
                                y: ctrl.rect.y + 0.5,
                            },
                            &self.surface.solid_brush,
                            1.0,
                            None,
                        );
                    } else if hov {
                        self.surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 5.0), &self.surface.solid_brush);
                    }
                    self.draw_text(
                        ctrl.label,
                        &self.formats.pill,
                        ctrl.rect,
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_secondary
                        },
                    );
                }
                ControlKind::MonitorCard(target_pos) => {
                    let bg = if ctrl.active {
                        p.tile_active_bg
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.well_bg
                    };
                    let bdr = if ctrl.active { p.accent } else { p.card_border };
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 10.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(ctrl.rect, 10.0),
                        &self.surface.solid_brush,
                        if ctrl.active { 1.4 } else { 1.0 },
                        None,
                    );

                    // Mini monitor screen bezel inside card.
                    let mon = RectF {
                        x: ctrl.rect.x + 14.0,
                        y: ctrl.rect.y + 10.0,
                        width: ctrl.rect.width - 28.0,
                        height: 46.0,
                    };
                    self.surface
                        .solid_brush
                        .SetColor(&p.surface_bottom.to_d2d());
                    ctx.FillRoundedRectangle(&rr(mon, 6.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&p.border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(mon, 6.0), &self.surface.solid_brush, 1.0, None);

                    // Mini bar anchored at top or bottom of mini monitor.
                    let bar_y = match target_pos {
                        BarPosition::Top => mon.y + 5.0,
                        BarPosition::Bottom => mon.bottom() - 11.0,
                    };
                    let bar_col = if ctrl.active {
                        p.accent
                    } else {
                        p.text_secondary
                    };
                    self.surface.solid_brush.SetColor(&bar_col.to_d2d());
                    ctx.FillRoundedRectangle(
                        &rr(
                            RectF {
                                x: mon.x + 18.0,
                                y: bar_y,
                                width: mon.width - 36.0,
                                height: 6.0,
                            },
                            3.0,
                        ),
                        &self.surface.solid_brush,
                    );

                    if ctrl.active {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &self.surface.solid_brush,
                            LucideIcon::Check,
                            ctrl.rect.right() - 16.0,
                            ctrl.rect.bottom() - 14.0,
                            12.0,
                            p.accent,
                        );
                    }
                    self.draw_text(
                        ctrl.label,
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x,
                            y: mon.bottom() + 6.0,
                            width: ctrl.rect.width,
                            height: 18.0,
                        },
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_body
                        },
                    );
                }
                ControlKind::StepperBtn => {
                    let bg = if hov { p.hover_bg } else { p.well_bg };
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(ctrl.rect, 7.0),
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                    self.draw_text(ctrl.label, &self.formats.pill, ctrl.rect, p.text_primary);
                }
                ControlKind::ScaleTrack => {
                    let ratio = ((self.config.bottom_dock_scale_percent.clamp(75, 115) as f32
                        - 75.0)
                        / 40.0)
                        .clamp(0.0, 1.0);
                    let cy = ctrl.rect.y + ctrl.rect.height * 0.5;
                    let track = RectF {
                        x: ctrl.rect.x,
                        y: cy - 3.0,
                        width: ctrl.rect.width,
                        height: 6.0,
                    };
                    self.surface
                        .solid_brush
                        .SetColor(&p.slider_track_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(track, 3.0), &self.surface.solid_brush);
                    let fill_w = (track.width * ratio).max(6.0);
                    self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                    ctx.FillRoundedRectangle(
                        &rr(
                            RectF {
                                x: track.x,
                                y: track.y,
                                width: fill_w,
                                height: track.height,
                            },
                            3.0,
                        ),
                        &self.surface.solid_brush,
                    );
                    let knob_x = track.x + track.width * ratio;
                    self.surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: knob_x, y: cy },
                            radiusX: if hov { 6.5 } else { 5.5 },
                            radiusY: if hov { 6.5 } else { 5.5 },
                        },
                        &self.surface.solid_brush,
                    );
                }
                ControlKind::ToggleRow => {
                    if hov {
                        self.surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &self.surface.solid_brush);
                    }
                    self.draw_text(
                        ctrl.label,
                        &self.formats.row_label,
                        RectF {
                            x: ctrl.rect.x + 10.0,
                            y: ctrl.rect.y + 4.0,
                            width: ctrl.rect.width - 60.0,
                            height: 17.0,
                        },
                        p.text_primary,
                    );
                    if let Some(sub) = ctrl.subtitle {
                        self.draw_text(
                            sub,
                            &self.formats.row_subtitle,
                            RectF {
                                x: ctrl.rect.x + 10.0,
                                y: ctrl.rect.y + 21.0,
                                width: ctrl.rect.width - 60.0,
                                height: 15.0,
                            },
                            p.text_muted,
                        );
                    }

                    // Precision native toggle switch (`32 x 18 DIP`, radius `9.0`, white knob when ON).
                    let sw_w = 32.0;
                    let sw_h = 18.0;
                    let sw_r = RectF {
                        x: ctrl.rect.right() - 10.0 - sw_w,
                        y: ctrl.rect.y + (ctrl.rect.height - sw_h) * 0.5,
                        width: sw_w,
                        height: sw_h,
                    };
                    let track_off = if p.is_light {
                        Rgba::from_hex(0x0F172A, 0.14)
                    } else {
                        Rgba::from_hex(0xFFFFFF, 0.12)
                    };
                    let track_bg = if ctrl.active {
                        if p.is_light {
                            p.accent
                        } else {
                            p.accent.with_alpha(0.88)
                        }
                    } else {
                        track_off
                    };
                    self.surface.solid_brush.SetColor(&track_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(sw_r, 9.0), &self.surface.solid_brush);
                    if !ctrl.active {
                        self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                        ctx.DrawRoundedRectangle(
                            &rr(sw_r, 9.0),
                            &self.surface.solid_brush,
                            1.0,
                            None,
                        );
                    }
                    let knob_x = if ctrl.active {
                        sw_r.right() - 9.0
                    } else {
                        sw_r.x + 9.0
                    };
                    let knob_col = if ctrl.active || p.is_light {
                        Rgba::from_hex(0xFFFFFF, 1.0)
                    } else {
                        Rgba::from_hex(0xD4D8E1, 1.0)
                    };
                    let knob_ellipse = D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: knob_x,
                            y: sw_r.y + sw_h * 0.5,
                        },
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    self.surface.solid_brush.SetColor(&knob_col.to_d2d());
                    ctx.FillEllipse(&knob_ellipse, &self.surface.solid_brush);
                    self.surface
                        .solid_brush
                        .SetColor(&Rgba::from_hex(0x000000, 0.12).to_d2d());
                    ctx.DrawEllipse(&knob_ellipse, &self.surface.solid_brush, 0.75, None);
                }
                ControlKind::DestructiveRow => {
                    let row_bg = if ctrl.active {
                        p.semantic_crimson.with_alpha(if hov { 0.22 } else { 0.16 })
                    } else if hov {
                        p.hover_bg
                    } else {
                        Rgba::from_hex(0x000000, 0.0)
                    };
                    if row_bg.a > 0.001 {
                        self.surface.solid_brush.SetColor(&row_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &self.surface.solid_brush);
                    }
                    if ctrl.active {
                        self.surface
                            .solid_brush
                            .SetColor(&p.semantic_crimson.with_alpha(0.55).to_d2d());
                        ctx.DrawRoundedRectangle(
                            &rr(ctrl.rect, 7.0),
                            &self.surface.solid_brush,
                            1.0,
                            None,
                        );
                    }
                    let title_col = if ctrl.active {
                        p.semantic_crimson
                    } else {
                        p.text_primary
                    };
                    self.draw_text(
                        ctrl.label,
                        &self.formats.row_label,
                        RectF {
                            x: ctrl.rect.x + 10.0,
                            y: ctrl.rect.y + 4.0,
                            width: ctrl.rect.width - 96.0,
                            height: 17.0,
                        },
                        title_col,
                    );
                    if let Some(sub) = ctrl.subtitle {
                        self.draw_text(
                            sub,
                            &self.formats.row_subtitle,
                            RectF {
                                x: ctrl.rect.x + 10.0,
                                y: ctrl.rect.y + 21.0,
                                width: ctrl.rect.width - 96.0,
                                height: 15.0,
                            },
                            p.text_muted,
                        );
                    }

                    let pill_w = 72.0;
                    let pill_h = 24.0;
                    let pill_r = RectF {
                        x: ctrl.rect.right() - 10.0 - pill_w,
                        y: ctrl.rect.y + (ctrl.rect.height - pill_h) * 0.5,
                        width: pill_w,
                        height: pill_h,
                    };
                    let pill_bg = if ctrl.active {
                        p.semantic_crimson
                    } else if hov {
                        p.semantic_crimson
                            .with_alpha(if p.is_light { 0.20 } else { 0.24 })
                    } else {
                        p.semantic_crimson_soft
                    };
                    let pill_bdr = if ctrl.active {
                        p.semantic_crimson
                    } else {
                        p.semantic_crimson.with_alpha(0.38)
                    };
                    let pill_fg = if ctrl.active {
                        Rgba::from_hex(0xFFFFFF, 1.0)
                    } else {
                        p.semantic_crimson
                    };
                    self.surface.solid_brush.SetColor(&pill_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(pill_r, 6.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&pill_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(pill_r, 6.0),
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &self.surface.solid_brush,
                            LucideIcon::Power,
                            pill_r.x + 14.0,
                            pill_r.y + pill_r.height * 0.5,
                            11.5,
                            pill_fg,
                        );
                    }
                    self.draw_text(
                        if ctrl.active { "Confirm" } else { "Quit" },
                        &self.formats.badge,
                        RectF {
                            x: pill_r.x + 22.0,
                            y: pill_r.y + 4.0,
                            width: pill_r.width - 26.0,
                            height: 16.0,
                        },
                        pill_fg,
                    );
                }
                ControlKind::ResetRow => {
                    let row_bg = if ctrl.active {
                        p.semantic_amber.with_alpha(if hov { 0.22 } else { 0.16 })
                    } else if hov {
                        p.hover_bg
                    } else {
                        Rgba::from_hex(0x000000, 0.0)
                    };
                    if row_bg.a > 0.001 {
                        self.surface.solid_brush.SetColor(&row_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &self.surface.solid_brush);
                    }
                    if ctrl.active {
                        self.surface
                            .solid_brush
                            .SetColor(&p.semantic_amber.with_alpha(0.55).to_d2d());
                        ctx.DrawRoundedRectangle(
                            &rr(ctrl.rect, 7.0),
                            &self.surface.solid_brush,
                            1.0,
                            None,
                        );
                    }
                    let title_col = if ctrl.active {
                        p.semantic_amber
                    } else {
                        p.text_primary
                    };
                    self.draw_text(
                        ctrl.label,
                        &self.formats.row_label,
                        RectF {
                            x: ctrl.rect.x + 10.0,
                            y: ctrl.rect.y + 4.0,
                            width: ctrl.rect.width - 96.0,
                            height: 17.0,
                        },
                        title_col,
                    );
                    if let Some(sub) = ctrl.subtitle {
                        self.draw_text(
                            sub,
                            &self.formats.row_subtitle,
                            RectF {
                                x: ctrl.rect.x + 10.0,
                                y: ctrl.rect.y + 21.0,
                                width: ctrl.rect.width - 96.0,
                                height: 15.0,
                            },
                            p.text_muted,
                        );
                    }

                    let pill_w = 78.0;
                    let pill_h = 24.0;
                    let pill_r = RectF {
                        x: ctrl.rect.right() - 10.0 - pill_w,
                        y: ctrl.rect.y + (ctrl.rect.height - pill_h) * 0.5,
                        width: pill_w,
                        height: pill_h,
                    };
                    let pill_bg = if ctrl.active {
                        p.semantic_amber
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.well_bg
                    };
                    let pill_bdr = if ctrl.active {
                        p.semantic_amber
                    } else {
                        p.card_border
                    };
                    let pill_fg = if ctrl.active {
                        Rgba::from_hex(0x0B0D12, 1.0)
                    } else if hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    self.surface.solid_brush.SetColor(&pill_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(pill_r, 6.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&pill_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(pill_r, 6.0),
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &self.surface.solid_brush,
                            LucideIcon::RotateCw,
                            pill_r.x + 14.0,
                            pill_r.y + pill_r.height * 0.5,
                            11.5,
                            pill_fg,
                        );
                    }
                    self.draw_text(
                        if ctrl.active { "Confirm" } else { "Reset" },
                        &self.formats.badge,
                        RectF {
                            x: pill_r.x + 22.0,
                            y: pill_r.y + 4.0,
                            width: pill_r.width - 26.0,
                            height: 16.0,
                        },
                        pill_fg,
                    );
                }
                ControlKind::SecondaryButton => {
                    let bg = if hov { p.hover_bg } else { p.well_bg };
                    let fg = if hov { p.text_primary } else { p.text_body };
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(ctrl.rect, 8.0),
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &self.surface.solid_brush,
                            LucideIcon::Folder,
                            ctrl.rect.x + 18.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            13.5,
                            if hov {
                                p.text_primary
                            } else {
                                p.text_secondary
                            },
                        );
                    }
                    self.draw_text(
                        ctrl.label,
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x + 24.0,
                            y: ctrl.rect.y,
                            width: ctrl.rect.width - 30.0,
                            height: ctrl.rect.height,
                        },
                        fg,
                    );
                }
                ControlKind::PrimaryCta => {
                    let bg = if ctrl.active {
                        if hov {
                            p.accent.with_alpha(0.90)
                        } else {
                            p.accent
                        }
                    } else {
                        p.tile_active_bg
                    };
                    let fg = if ctrl.active {
                        p.text_on_accent
                    } else {
                        p.text_secondary
                    };
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &self.surface.solid_brush);
                    let icon = match self.updater_status.phase {
                        UpdaterPhase::ReadyToInstall { .. } => LucideIcon::Check,
                        _ => LucideIcon::RefreshCw,
                    };
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &self.surface.solid_brush,
                            icon,
                            ctrl.rect.x + 20.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            13.5,
                            fg,
                        );
                    }
                    self.draw_text(
                        ctrl.label,
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x + 24.0,
                            y: ctrl.rect.y,
                            width: ctrl.rect.width - 30.0,
                            height: ctrl.rect.height,
                        },
                        fg,
                    );
                }
            }
        }
    }

    fn draw_text(&self, text: &str, fmt: &IDWriteTextFormat, rect: RectF, color: Rgba) {
        let wide: Vec<u16> = HSTRING::from(text).as_wide().to_vec();
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawText(
                &wide,
                fmt,
                &to_d2d_rect(rect),
                &self.surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn draw_tabular_text(&self, text: &str, fmt: &IDWriteTextFormat, rect: RectF, color: Rgba) {
        if text.is_empty() || rect.width <= 1.0 || rect.height <= 1.0 {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let dev = self.gpu.borrow();
        let Ok(layout) = (unsafe {
            dev.dwrite
                .CreateTextLayout(&wide, fmt, rect.width.max(1.0), rect.height.max(1.0))
        }) else {
            return;
        };
        unsafe {
            let _ = layout.SetTypography(
                &dev.tabular,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                },
            );
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawTextLayout(
                D2D_POINT_2F {
                    x: rect.x,
                    y: rect.y,
                },
                &layout,
                &self.surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }
}

pub struct SettingsHost {
    hwnd: HWND,
    state: *mut SettingsState,
}

impl SettingsHost {
    pub fn create(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        core: Rc<RefCell<CoreBridge>>,
        config: ShellCustomizationConfig,
    ) -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }
            .map_err(|e| format!("LoadCursorW failed: {e}"))?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: SETTINGS_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0 {
            return Err(String::from("RegisterClassExW(Settings) failed"));
        }

        let hide_taskbar = core.borrow().taskbar_settings().hide_taskbar;
        let autostart_enabled = core.borrow().is_autostart_enabled();
        let autostart_subtitle = core.borrow().autostart_status_note();
        let updater_status = core.borrow().updater_status_snapshot();
        let (intercept_win, intercept_alt_tab) = core.borrow().hook_flags();
        let initial_layout = build_settings_layout(
            SettingsTab::Appearance,
            &config,
            hide_taskbar,
            autostart_enabled,
            autostart_subtitle,
            intercept_win,
            intercept_alt_tab,
            false,
            &updater_status.phase,
        );

        let (_, scale) = primary_monitor_rect_and_scale();
        let w_px = (SETTINGS_W * scale).round().max(1.0) as u32;
        let h_px = (SETTINGS_H * scale).round().max(1.0) as u32;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                SETTINGS_CLASS_NAME,
                SETTINGS_WINDOW_TITLE,
                WS_POPUP,
                0,
                0,
                w_px as i32,
                h_px as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW(Settings) failed: {e}"))?;

        let (surface, formats) = {
            let dev = gpu.borrow();
            let surf = dev.create_window_surface(hwnd, w_px, h_px, scale)?;
            let fmts = SettingsFormats {
                brand_title: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    13.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                header_title: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    15.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                eyebrow: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                row_label: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    12.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                row_subtitle: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                badge: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                pill: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                nav: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    12.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
            };
            (surf, fmts)
        };

        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );

        let boxed = Box::new(SettingsState {
            hwnd,
            scale,
            visible: false,
            tab: SettingsTab::Appearance,
            scroll_y: 0.0,
            config,
            hide_taskbar,
            autostart_enabled,
            autostart_subtitle,
            intercept_win,
            intercept_alt_tab,
            quit_confirm: QuitConfirmState::default(),
            reset_confirm: QuitConfirmState::default(),
            updater_status,
            palette,
            gpu,
            surface,
            formats,
            core,
            layout: initial_layout,
            hovered_idx: None,
            pending_broadcast: None,
            embedded_mode: true,
            embedded_w: SETTINGS_W,
            embedded_h: SETTINGS_H,
            embedded_alpha: 0.0,
            embedded_radius: 16.0,
            last_win_x_px: None,
            last_win_y_px: None,
            last_region_sig: Vec::new(),
            pending_close_notify: false,
            dirty: false,
        });
        boxed.core.borrow().register_settings_hwnd(hwnd);

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }

        Ok(Self {
            hwnd,
            state: state_ptr,
        })
    }

    pub fn open_embedded(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe {
            (*self.state).open_embedded(body);
        }
    }

    pub fn open_embedded_and_check_updates(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe {
            let st = &mut *self.state;
            st.tab = SettingsTab::Updates;
            st.scroll_y = 0.0;
            st.hovered_idx = None;
            st.open_embedded(body);
            st.core.borrow().check_for_updates_async();
        }
    }

    pub fn sync_embedded_body(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe {
            (*self.state).sync_embedded_body(body);
        }
    }

    pub fn close_embedded(&self) {
        unsafe {
            (*self.state).hide_internal(false);
        }
    }

    pub fn take_pending_close_notify(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_close_notify;
            st.pending_close_notify = false;
            val
        }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).visible }
    }

    pub fn sync_external_config(&self, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            st.config = config.clone();
            st.palette = ThemePalette::resolve(
                st.config.surface_theme,
                st.config.accent_color,
                st.config.border_style,
            );
            st.rebuild_controls();
        }
    }

    pub fn take_pending_broadcast(&self) -> Option<ShellCustomizationConfig> {
        unsafe { (*self.state).pending_broadcast.take() }
    }

    pub fn render_if_dirty(&self) -> bool {
        unsafe { (*self.state).render_if_dirty() }
    }
}

impl Drop for SettingsHost {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
            let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let _ = Box::from_raw(self.state);
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_NCHITTEST => {
            if !st.embedded_mode {
                let (sx, sy) = decode_lparam_coords(lparam);
                let mut pt = POINT { x: sx, y: sy };
                if ScreenToClient(hwnd, &mut pt).as_bool() {
                    let lx = pt.x as f32 / st.scale;
                    let ly = pt.y as f32 / st.scale;
                    if ly <= HEADER_H && lx < SETTINGS_W - 44.0 {
                        return LRESULT(HTCAPTION as isize);
                    }
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && st.visible {
                st.hide();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            let hit = st.hit_test_control(lx, ly);
            if hit != st.hovered_idx {
                st.hovered_idx = hit;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            if let Some(idx) = st.hit_test_control(lx, ly) {
                let action = st.layout.controls[idx].action;
                st.apply_action(action, lx);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let max_s = st.max_scroll();
            if max_s > 0.0 {
                let delta = ((wparam.0 >> 16) as u16) as i16;
                let step = if delta < 0 { 36.0 } else { -36.0 };
                let next = (st.scroll_y + step).clamp(0.0, max_s);
                if (next - st.scroll_y).abs() > 0.5 {
                    st.scroll_y = next;
                    st.dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_QUIT_CONFIRM_ID {
                let _ = KillTimer(hwnd, TIMER_QUIT_CONFIRM_ID);
                if st.quit_confirm.expire_if_elapsed(Instant::now()) {
                    st.rebuild_controls();
                }
            } else if wparam.0 == TIMER_RESET_CONFIRM_ID {
                let _ = KillTimer(hwnd, TIMER_RESET_CONFIRM_ID);
                if st.reset_confirm.expire_if_elapsed(Instant::now()) {
                    st.rebuild_controls();
                }
            }
            LRESULT(0)
        }
        WM_APP_CORE_EVENT => {
            if wparam.0 == CORE_EVENT_UPDATER {
                st.updater_status = st.core.borrow().updater_status_snapshot();
                st.rebuild_controls();
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn open_limzshell_logs_folder() {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base).join("LimzShell");
    let _ = std::fs::create_dir_all(&dir);
    let wide = HSTRING::from(dir.as_os_str());
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn format_updater_status_summary(phase: &UpdaterPhase) -> String {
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

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn rr(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects_overlap(a: RectF, b: RectF) -> bool {
        a.x < b.right() - 0.5
            && a.right() > b.x + 0.5
            && a.y < b.bottom() - 0.5
            && a.bottom() > b.y + 0.5
    }

    #[test]
    fn all_four_tabs_have_non_overlapping_controls_in_bounds_and_zero_dead_space() {
        let cfg = ShellCustomizationConfig::default();

        for tab in [
            SettingsTab::Appearance,
            SettingsTab::Layout,
            SettingsTab::Behavior,
            SettingsTab::Updates,
        ] {
            let lay = build_settings_layout(
                tab,
                &cfg,
                true,
                false,
                "Launch LimzShell automatically at sign-in",
                true,
                true,
                false,
                &UpdaterPhase::Idle,
            );

            // Every control stays inside its column bounds.
            for ctrl in &lay.controls {
                if ctrl.action == SettingsAction::Close {
                    assert!(ctrl.rect.right() <= SETTINGS_W);
                    assert!(ctrl.rect.bottom() <= HEADER_H);
                } else if ctrl.scroll_fixed {
                    assert!(ctrl.rect.x >= 0.0 && ctrl.rect.right() <= SIDEBAR_W);
                } else {
                    assert!(
                        ctrl.rect.x >= CONTENT_X - 0.5
                            && ctrl.rect.right() <= CONTENT_X + CONTENT_W + 0.5,
                        "{tab:?} control '{}' out of content X bounds: {:?}",
                        ctrl.label,
                        ctrl.rect
                    );
                    assert!(
                        ctrl.rect.y >= HEADER_H,
                        "{tab:?} control '{}' intrudes into header: {:?}",
                        ctrl.label,
                        ctrl.rect
                    );
                }
            }

            // Pairwise non-overlap across all controls in the tab.
            for i in 0..lay.controls.len() {
                for j in (i + 1)..lay.controls.len() {
                    let a = &lay.controls[i];
                    let b = &lay.controls[j];
                    assert!(
                        !rects_overlap(a.rect, b.rect),
                        "{tab:?} controls '{}' and '{}' overlap: {:?} vs {:?}",
                        a.label,
                        b.label,
                        a.rect,
                        b.rect
                    );
                }
            }

            // Cards must never overlap each other and bottom padding must be tight (zero dead space).
            for i in 0..lay.cards.len() {
                for j in (i + 1)..lay.cards.len() {
                    assert!(
                        !rects_overlap(lay.cards[i].rect, lay.cards[j].rect),
                        "{tab:?} section cards {i} and {j} overlap"
                    );
                }
            }
            let max_card_bottom = lay
                .cards
                .iter()
                .map(|c| c.rect.bottom())
                .fold(0.0_f32, f32::max);
            let dead_space = lay.content_height_dip - max_card_bottom;
            assert!(
                (14.0..=24.0).contains(&dead_space),
                "{tab:?} bottom dead space out of range: {dead_space}"
            );
        }
    }

    #[test]
    fn layout_tab_exposes_preview_bar_position_size_and_scale_without_legacy_modes() {
        let cfg = ShellCustomizationConfig::default();
        let lay = build_settings_layout(
            SettingsTab::Layout,
            &cfg,
            true,
            false,
            "Launch LimzShell automatically at sign-in",
            true,
            true,
            false,
            &UpdaterPhase::Idle,
        );
        assert!(lay.preview_card.is_some());
        assert!(lay.scale_badge_rect.is_some());

        let all_labels: Vec<&str> = lay
            .controls
            .iter()
            .map(|c| c.label)
            .chain(lay.labels.iter().map(|t| t.text))
            .chain(lay.cards.iter().filter_map(|c| c.eyebrow))
            .collect();

        assert!(all_labels.contains(&"BAR POSITION"));
        assert!(all_labels.contains(&"Top"));
        assert!(all_labels.contains(&"Bottom"));
        assert!(all_labels.contains(&"Size Preset"));
        assert!(all_labels.contains(&"Manual Scale (75% - 115%)"));

        for legacy in ["Notch", "Attached", "Full Bar", "Full Width", "Top Split"] {
            assert!(
                !all_labels.contains(&legacy),
                "Legacy layout control should not exist: {legacy}"
            );
        }
    }

    #[test]
    fn appearance_and_behavior_and_updates_tabs_match_expected_structure() {
        let cfg = ShellCustomizationConfig::default();
        let app = build_settings_layout(
            SettingsTab::Appearance,
            &cfg,
            true,
            false,
            "Launch LimzShell automatically at sign-in",
            true,
            true,
            false,
            &UpdaterPhase::Idle,
        );
        assert!(app.preview_card.is_some());
        assert_eq!(app.cards.len(), 4);
        assert!(app.controls.iter().any(|c| {
            c.label == "Reset Appearance to Defaults"
                && c.action == SettingsAction::ResetAppearanceDefaults
        }));

        let beh = build_settings_layout(
            SettingsTab::Behavior,
            &cfg,
            true,
            false,
            "Launch LimzShell automatically at sign-in",
            true,
            true,
            false,
            &UpdaterPhase::Idle,
        );
        assert_eq!(beh.cards.len(), 5);
        assert_eq!(beh.shortcut_rows.len(), 5);
        let toggle_count = beh
            .controls
            .iter()
            .filter(|c| c.kind == ControlKind::ToggleRow)
            .count();
        assert_eq!(toggle_count, 10);
        assert!(beh
            .controls
            .iter()
            .any(|c| c.label == "Auto-Hide Bar When Idle"
                && c.action == SettingsAction::ToggleIdleAutoHide));
        assert!(beh
            .controls
            .iter()
            .any(|c| c.label == "Quit LimzShell" && c.action == SettingsAction::QuitApp));

        let beh_armed = build_settings_layout(
            SettingsTab::Behavior,
            &cfg,
            true,
            false,
            "Launch LimzShell automatically at sign-in",
            true,
            true,
            true,
            &UpdaterPhase::Idle,
        );
        assert!(beh_armed
            .controls
            .iter()
            .any(|c| c.label == "Click again to quit"
                && c.active
                && c.action == SettingsAction::QuitApp));

        let upd = build_settings_layout(
            SettingsTab::Updates,
            &cfg,
            true,
            false,
            "Launch LimzShell automatically at sign-in",
            true,
            true,
            false,
            &UpdaterPhase::Downloading {
                latest_version: String::from("2.1.0"),
                percent: 42,
            },
        );
        assert!(upd.updates_hero_rect.is_some());
        assert!(upd
            .controls
            .iter()
            .any(|c| c.action == SettingsAction::UpdaterPrimaryAction));
        assert!(upd
            .controls
            .iter()
            .any(|c| c.label == "Open Logs Folder" && c.action == SettingsAction::OpenLogsFolder));
    }

    #[test]
    fn scroll_offset_hit_testing_maps_scrolled_behavior_controls_and_clips_header() {
        let cfg = ShellCustomizationConfig::default();
        let lay = build_settings_layout(
            SettingsTab::Behavior,
            &cfg,
            true,
            false,
            "Launch LimzShell automatically at sign-in",
            true,
            true,
            false,
            &UpdaterPhase::Idle,
        );
        let max_scroll = (lay.content_height_dip - SETTINGS_H).max(0.0);
        assert!(max_scroll > 0.0, "Behavior tab should scroll cleanly");

        // Last row ("Quit LimzShell") should be reachable when scrolled to bottom.
        let (last_idx, last_ctrl) = lay
            .controls
            .iter()
            .enumerate()
            .rev()
            .find(|(_, c)| c.action == SettingsAction::QuitApp)
            .expect("Quit LimzShell destructive row");
        let click_x = last_ctrl.rect.x + 20.0;
        let viewport_y = last_ctrl.rect.y + 10.0 - max_scroll;
        assert!((HEADER_H..=SETTINGS_H - 2.0).contains(&viewport_y));
        assert_eq!(
            hit_test_layout_at(&lay, max_scroll, click_x, viewport_y),
            Some(last_idx)
        );
        // Clicks inside header area must never hit scrolled content rows.
        assert_eq!(
            hit_test_layout_at(&lay, max_scroll, click_x, HEADER_H - 10.0),
            None
        );
    }

    #[test]
    fn quit_confirm_state_machine_handles_two_step_timeout_and_reset() {
        let t0 = Instant::now();
        let mut qc = QuitConfirmState::default();
        assert!(!qc.is_armed(t0));

        // 1st click -> armed
        assert_eq!(qc.on_click(t0), QuitConfirmOutcome::Armed);
        assert!(qc.is_armed(t0 + Duration::from_millis(500)));

        // 2nd click within timeout -> confirmed and disarmed
        assert_eq!(
            qc.on_click(t0 + Duration::from_millis(1200)),
            QuitConfirmOutcome::Confirmed
        );
        assert!(!qc.is_armed(t0 + Duration::from_millis(1200)));

        // Timeout auto-resets armed -> idle
        assert_eq!(qc.on_click(t0), QuitConfirmOutcome::Armed);
        let after_timeout = t0 + Duration::from_millis(QUIT_CONFIRM_TIMEOUT_MS + 10);
        assert!(!qc.is_armed(after_timeout));
        assert!(qc.expire_if_elapsed(after_timeout));
        // Clicking again after timeout re-arms instead of quitting immediately
        assert_eq!(qc.on_click(after_timeout), QuitConfirmOutcome::Armed);

        // Tab switch / close resets armed -> idle
        assert!(qc.reset());
        assert!(!qc.is_armed(after_timeout));
        assert!(!qc.reset());
    }
}
