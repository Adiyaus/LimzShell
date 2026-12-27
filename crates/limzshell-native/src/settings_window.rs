use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::rc::Rc;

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
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWLP_USERDATA, HTCAPTION, HTCLIENT, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCHITTEST, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{CoreBridge, CORE_EVENT_UPDATER, WM_APP_CORE_EVENT};
use crate::dock_state::BarPosition;
use crate::dock_window::primary_monitor_rect_and_scale;
use crate::gpu::{is_device_lost, SharedGraphicsDevice, WindowRenderSurface};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};
use crate::window::decode_lparam_coords;

const SETTINGS_CLASS_NAME: PCWSTR = w!("LimzShellNativeSettings");
const SETTINGS_WINDOW_TITLE: PCWSTR = w!("LimzShell Settings");
const SETTINGS_W: f32 = 540.0;
const SETTINGS_BOTTOM_PAD: f32 = 20.0;
const LAYOUT_SCALE_ROW_Y: f32 = 240.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Layout,
    Behavior,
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
    ToggleHideTaskbar,
    ToggleFullscreenAutoHide,
    ToggleSuppressToasts,
    ToggleHardwareHud,
    ToggleIdleBattery,
    TogglePomodoroChime,
    ChimeVolume(PomodoroChimeVolume),
    ToggleWinKeyHook,
    ToggleAltTabHook,
    ToggleAutostart,
    UpdaterPrimaryAction,
}

#[derive(Debug, Clone)]
struct SettingsControl {
    rect: RectF,
    label: &'static str,
    active: bool,
    action: SettingsAction,
}

fn is_toggle_action(action: SettingsAction) -> bool {
    matches!(
        action,
        SettingsAction::ToggleHideTaskbar
            | SettingsAction::ToggleFullscreenAutoHide
            | SettingsAction::ToggleSuppressToasts
            | SettingsAction::ToggleHardwareHud
            | SettingsAction::ToggleIdleBattery
            | SettingsAction::TogglePomodoroChime
            | SettingsAction::ToggleWinKeyHook
            | SettingsAction::ToggleAltTabHook
            | SettingsAction::ToggleAutostart
    )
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

struct SettingsFormats {
    title: IDWriteTextFormat,
    section: IDWriteTextFormat,
    pill: IDWriteTextFormat,
}

struct SettingsState {
    hwnd: HWND,
    scale: f32,
    window_height_dip: f32,
    visible: bool,
    tab: SettingsTab,
    config: ShellCustomizationConfig,
    hide_taskbar: bool,
    autostart_enabled: bool,
    intercept_win: bool,
    intercept_alt_tab: bool,
    updater_status: UpdaterStatus,
    updater_section_y: f32,
    palette: ThemePalette,
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    surface: WindowRenderSurface,
    formats: SettingsFormats,
    core: Rc<RefCell<CoreBridge>>,
    controls: Vec<SettingsControl>,
    row_labels: Vec<(RectF, &'static str)>,
    hovered_idx: Option<usize>,
    pending_broadcast: Option<ShellCustomizationConfig>,
    dirty: bool,
}

fn push_pill_row_into(
    controls: &mut Vec<SettingsControl>,
    row_labels: &mut Vec<(RectF, &'static str)>,
    y: f32,
    title: &'static str,
    items: &[(&'static str, bool, SettingsAction)],
) {
    row_labels.push((
        RectF {
            x: 18.0,
            y,
            width: SETTINGS_W - 36.0,
            height: 18.0,
        },
        title,
    ));
    let count = items.len().max(1);
    let gap = 6.0;
    let w = (SETTINGS_W - 36.0 - gap * ((count - 1) as f32)) / (count as f32);
    for (i, (lbl, active, action)) in items.iter().enumerate() {
        controls.push(SettingsControl {
            rect: RectF {
                x: 18.0 + (i as f32) * (w + gap),
                y: y + 22.0,
                width: w,
                height: 30.0,
            },
            label: lbl,
            active: *active,
            action: *action,
        });
    }
}

fn push_stepper_row_into(
    controls: &mut Vec<SettingsControl>,
    row_labels: &mut Vec<(RectF, &'static str)>,
    y: f32,
    title: &'static str,
    dec: SettingsAction,
    inc: SettingsAction,
) {
    row_labels.push((
        RectF {
            x: 18.0,
            y,
            width: SETTINGS_W - 180.0,
            height: 28.0,
        },
        title,
    ));
    controls.push(SettingsControl {
        rect: RectF {
            x: SETTINGS_W - 146.0,
            y,
            width: 34.0,
            height: 28.0,
        },
        label: "-",
        active: false,
        action: dec,
    });
    controls.push(SettingsControl {
        rect: RectF {
            x: SETTINGS_W - 52.0,
            y,
            width: 34.0,
            height: 28.0,
        },
        label: "+",
        active: false,
        action: inc,
    });
}

fn build_tab_controls(
    tab: SettingsTab,
    config: &ShellCustomizationConfig,
    hide_taskbar: bool,
    autostart_enabled: bool,
    intercept_win: bool,
    intercept_alt_tab: bool,
    updater_phase: &UpdaterPhase,
) -> (Vec<SettingsControl>, Vec<(RectF, &'static str)>, f32, f32) {
    let mut controls = Vec::with_capacity(24);
    let mut row_labels = Vec::with_capacity(12);

    // Close button in top-right header.
    controls.push(SettingsControl {
        rect: RectF {
            x: SETTINGS_W - 38.0,
            y: 10.0,
            width: 24.0,
            height: 24.0,
        },
        label: "x",
        active: false,
        action: SettingsAction::Close,
    });

    // 3 Navigation tabs (`y = 48`).
    let tab_w = (SETTINGS_W - 36.0 - 12.0) / 3.0;
    for (i, (lbl, t)) in [
        ("Appearance", SettingsTab::Appearance),
        ("Layout & Scaling", SettingsTab::Layout),
        ("Behavior & Shell", SettingsTab::Behavior),
    ]
    .into_iter()
    .enumerate()
    {
        controls.push(SettingsControl {
            rect: RectF {
                x: 18.0 + (i as f32) * (tab_w + 6.0),
                y: 48.0,
                width: tab_w,
                height: 30.0,
            },
            label: lbl,
            active: tab == t,
            action: SettingsAction::Tab(t),
        });
    }

    let mut y = 96.0;
    let mut updater_section_y = 0.0_f32;
    match tab {
        SettingsTab::Appearance => {
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
                "Surface Theme",
                &[
                    (
                        "Obsidian",
                        config.surface_theme == SurfaceThemePreset::Obsidian,
                        SettingsAction::Theme(SurfaceThemePreset::Obsidian),
                    ),
                    (
                        "Liquid",
                        config.surface_theme == SurfaceThemePreset::LiquidGlass,
                        SettingsAction::Theme(SurfaceThemePreset::LiquidGlass),
                    ),
                    (
                        "Daylight",
                        config.surface_theme == SurfaceThemePreset::DaylightGlass,
                        SettingsAction::Theme(SurfaceThemePreset::DaylightGlass),
                    ),
                    (
                        "Cyber",
                        config.surface_theme == SurfaceThemePreset::CyberHud,
                        SettingsAction::Theme(SurfaceThemePreset::CyberHud),
                    ),
                    (
                        "Warm",
                        config.surface_theme == SurfaceThemePreset::WarmStudio,
                        SettingsAction::Theme(SurfaceThemePreset::WarmStudio),
                    ),
                ],
            );
            y += 68.0;
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
                "Accent Color",
                &[
                    (
                        "Indigo",
                        config.accent_color == AccentColorPreset::Indigo,
                        SettingsAction::Accent(AccentColorPreset::Indigo),
                    ),
                    (
                        "Emerald",
                        config.accent_color == AccentColorPreset::Emerald,
                        SettingsAction::Accent(AccentColorPreset::Emerald),
                    ),
                    (
                        "Amber",
                        config.accent_color == AccentColorPreset::Amber,
                        SettingsAction::Accent(AccentColorPreset::Amber),
                    ),
                    (
                        "Rose",
                        config.accent_color == AccentColorPreset::Rose,
                        SettingsAction::Accent(AccentColorPreset::Rose),
                    ),
                    (
                        "Ice",
                        config.accent_color == AccentColorPreset::Ice,
                        SettingsAction::Accent(AccentColorPreset::Ice),
                    ),
                ],
            );
            y += 68.0;
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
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
            y += 68.0;
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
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
            y += 68.0;
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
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
        }
        SettingsTab::Layout => {
            let pos = BarPosition::from_config(config);
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
                "Bar Position",
                &[
                    (
                        "Top",
                        pos == BarPosition::Top,
                        SettingsAction::BarPos(BarPosition::Top),
                    ),
                    (
                        "Bottom",
                        pos == BarPosition::Bottom,
                        SettingsAction::BarPos(BarPosition::Bottom),
                    ),
                ],
            );
            y += 70.0;
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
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
            push_stepper_row_into(
                &mut controls,
                &mut row_labels,
                LAYOUT_SCALE_ROW_Y,
                "Manual Scale (75% - 115%)",
                SettingsAction::ScaleDelta(-5),
                SettingsAction::ScaleDelta(5),
            );
        }
        SettingsTab::Behavior => {
            let toggles: [(&'static str, bool, SettingsAction); 9] = [
                (
                    "Start with Windows",
                    autostart_enabled,
                    SettingsAction::ToggleAutostart,
                ),
                (
                    "Hide Windows Taskbar",
                    hide_taskbar,
                    SettingsAction::ToggleHideTaskbar,
                ),
                (
                    "Fullscreen Auto-Hide",
                    config.auto_hide_pill_in_fullscreen,
                    SettingsAction::ToggleFullscreenAutoHide,
                ),
                (
                    "Suppress Native Toasts",
                    config.suppress_native_toasts,
                    SettingsAction::ToggleSuppressToasts,
                ),
                (
                    "Hardware Volume/Brightness HUD",
                    config.hardware_hud_enabled,
                    SettingsAction::ToggleHardwareHud,
                ),
                (
                    "Show Idle Battery",
                    config.show_idle_battery,
                    SettingsAction::ToggleIdleBattery,
                ),
                (
                    "Pomodoro Chime",
                    config.pomodoro_chime_enabled,
                    SettingsAction::TogglePomodoroChime,
                ),
                (
                    "Intercept Win Key (WinSearch)",
                    intercept_win,
                    SettingsAction::ToggleWinKeyHook,
                ),
                (
                    "Intercept Alt+Tab (Window Switcher)",
                    intercept_alt_tab,
                    SettingsAction::ToggleAltTabHook,
                ),
            ];
            for (lbl, on, act) in toggles {
                row_labels.push((
                    RectF {
                        x: 18.0,
                        y,
                        width: SETTINGS_W - 110.0,
                        height: 28.0,
                    },
                    lbl,
                ));
                controls.push(SettingsControl {
                    rect: RectF {
                        x: SETTINGS_W - 84.0,
                        y,
                        width: 66.0,
                        height: 26.0,
                    },
                    label: if on { "On" } else { "Off" },
                    active: on,
                    action: act,
                });
                y += 35.0;
            }
            y += 6.0;
            push_pill_row_into(
                &mut controls,
                &mut row_labels,
                y,
                "Pomodoro Chime Volume",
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
            y += 66.0;
            updater_section_y = y;
            row_labels.push((
                RectF {
                    x: 18.0,
                    y,
                    width: SETTINGS_W - 200.0,
                    height: 18.0,
                },
                "Updates & About",
            ));
            let (btn_label, btn_active) = match updater_phase {
                UpdaterPhase::Checking => ("Checking...", false),
                UpdaterPhase::UpdateAvailable { .. } => ("Download & Install", true),
                UpdaterPhase::Downloading { .. } => ("Downloading...", false),
                UpdaterPhase::ReadyToInstall { .. } => ("Install & Restart", true),
                UpdaterPhase::Idle | UpdaterPhase::UpToDate | UpdaterPhase::Error(_) => {
                    ("Check for Updates", false)
                }
            };
            controls.push(SettingsControl {
                rect: RectF {
                    x: SETTINGS_W - 172.0,
                    y: y + 12.0,
                    width: 154.0,
                    height: 30.0,
                },
                label: btn_label,
                active: btn_active,
                action: SettingsAction::UpdaterPrimaryAction,
            });
        }
    }

    let max_bottom = controls
        .iter()
        .map(|c| c.rect.bottom())
        .fold(0.0_f32, f32::max);
    let height_dip = (max_bottom + SETTINGS_BOTTOM_PAD).ceil();
    (controls, row_labels, height_dip, updater_section_y)
}

impl SettingsState {
    fn rebuild_controls(&mut self) {
        let (controls, row_labels, next_h, updater_y) = build_tab_controls(
            self.tab,
            &self.config,
            self.hide_taskbar,
            self.autostart_enabled,
            self.intercept_win,
            self.intercept_alt_tab,
            &self.updater_status.phase,
        );
        self.controls = controls;
        self.row_labels = row_labels;
        self.updater_section_y = updater_y;
        let height_changed = (self.window_height_dip - next_h).abs() > 0.5;
        self.window_height_dip = next_h;
        if height_changed {
            self.resize_surface_to_current_height();
        }
        self.dirty = true;
    }

    fn resize_surface_to_current_height(&mut self) {
        let w_px = (SETTINGS_W * self.scale).round().max(1.0) as u32;
        let h_px = (self.window_height_dip * self.scale).round().max(1.0) as u32;
        if self.surface.width_px != w_px || self.surface.height_px != h_px {
            let mut dev = self.gpu.borrow_mut();
            let _ = self.surface.resize(&mut dev, w_px, h_px, self.scale);
            drop(dev);
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    w_px as i32,
                    h_px as i32,
                    SWP_NOMOVE | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn apply_action(&mut self, action: SettingsAction) {
        match action {
            SettingsAction::Close => {
                self.hide();
                return;
            }
            SettingsAction::Tab(t) => {
                self.tab = t;
                self.hovered_idx = None;
                self.rebuild_controls();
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
            SettingsAction::ToggleHideTaskbar => self.hide_taskbar = !self.hide_taskbar,
            SettingsAction::ToggleFullscreenAutoHide => {
                self.config.auto_hide_pill_in_fullscreen =
                    !self.config.auto_hide_pill_in_fullscreen;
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
                self.autostart_enabled = self.core.borrow().set_autostart_enabled(target);
                self.rebuild_controls();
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

    fn show(&mut self) {
        let (mon_rect, scale) = primary_monitor_rect_and_scale();
        self.scale = scale;
        let (iw, ia) = self.core.borrow().hook_flags();
        self.intercept_win = iw;
        self.intercept_alt_tab = ia;
        self.hide_taskbar = self.core.borrow().taskbar_settings().hide_taskbar;
        self.autostart_enabled = self.core.borrow().is_autostart_enabled();
        self.updater_status = self.core.borrow().updater_status_snapshot();
        self.rebuild_controls();
        self.resize_surface_to_current_height();

        let w_px = (SETTINGS_W * scale).round() as i32;
        let h_px = (self.window_height_dip * scale).round() as i32;
        let x = mon_rect.left + ((mon_rect.right - mon_rect.left) - w_px) / 2;
        let y = mon_rect.top + ((mon_rect.bottom - mon_rect.top) - h_px) / 2;

        self.visible = true;
        self.dirty = true;
        let _ = self.render_if_dirty();
        let _ = self.gpu.borrow().commit();
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w_px, h_px, SWP_SHOWWINDOW);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    fn hide(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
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

            let shell = RectF {
                x: 2.0,
                y: 2.0,
                width: SETTINGS_W - 4.0,
                height: self.window_height_dip - 4.0,
            };
            self.surface.solid_brush.SetColor(&p.surface_mid.to_d2d());
            ctx.FillRoundedRectangle(&rr(shell, 18.0), &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.specular_top.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F { x: 20.0, y: 3.0 },
                D2D_POINT_2F {
                    x: SETTINGS_W - 20.0,
                    y: 3.0,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );
            self.surface.solid_brush.SetColor(&p.border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(shell, 18.0), &self.surface.solid_brush, 1.0, None);

            // Draggable header bar with Lucide Settings icon.
            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &self.surface.solid_brush,
                    LucideIcon::Settings,
                    28.0,
                    22.0,
                    16.0,
                    p.text_secondary,
                );
            }

            self.draw_text(
                "LimzShell Settings",
                &self.formats.title,
                RectF {
                    x: 44.0,
                    y: 10.0,
                    width: 240.0,
                    height: 24.0,
                },
                p.text_primary,
            );
            self.surface.solid_brush.SetColor(&p.divider.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F { x: 18.0, y: 40.0 },
                D2D_POINT_2F {
                    x: SETTINGS_W - 18.0,
                    y: 40.0,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );

            // Row & section labels.
            for (r, text) in &self.row_labels {
                self.draw_text(text, &self.formats.section, *r, p.text_secondary);
            }

            // Live unified scale readout on Layout tab.
            if self.tab == SettingsTab::Layout {
                let scale_s = format!("{}%", self.config.bottom_dock_scale_percent);
                self.draw_text(
                    &scale_s,
                    &self.formats.pill,
                    RectF {
                        x: SETTINGS_W - 110.0,
                        y: LAYOUT_SCALE_ROW_Y,
                        width: 56.0,
                        height: 28.0,
                    },
                    p.text_primary,
                );
            }

            // Compact Updates & About status readout on Behavior tab.
            if self.tab == SettingsTab::Behavior && self.updater_section_y > 0.0 {
                let div_y = self.updater_section_y - 10.0;
                self.surface.solid_brush.SetColor(&p.divider.to_d2d());
                ctx.DrawLine(
                    D2D_POINT_2F { x: 18.0, y: div_y },
                    D2D_POINT_2F {
                        x: SETTINGS_W - 18.0,
                        y: div_y,
                    },
                    &self.surface.solid_brush,
                    1.0,
                    None,
                );
                let version_line = format!(
                    "LimzShell v{}  |  {}",
                    current_app_version(),
                    format_updater_status_summary(&self.updater_status.phase)
                );
                let status_col = match self.updater_status.phase {
                    UpdaterPhase::UpdateAvailable { .. } | UpdaterPhase::ReadyToInstall { .. } => {
                        p.accent
                    }
                    UpdaterPhase::Error(_) => p.semantic_crimson,
                    _ => p.text_secondary,
                };
                self.draw_text(
                    &version_line,
                    &self.formats.section,
                    RectF {
                        x: 18.0,
                        y: self.updater_section_y + 22.0,
                        width: SETTINGS_W - 200.0,
                        height: 20.0,
                    },
                    status_col,
                );
            }

            // Interactive controls with real swatches, capsule switches, and Lucide close icon.
            for (idx, ctrl) in self.controls.iter().enumerate() {
                let hov = self.hovered_idx == Some(idx);

                if ctrl.action == SettingsAction::Close {
                    if hov {
                        self.surface
                            .solid_brush
                            .SetColor(&p.semantic_crimson_soft.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &self.surface.solid_brush);
                    }
                    let col = if hov {
                        p.semantic_crimson
                    } else {
                        p.text_secondary
                    };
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
                    continue;
                }

                if is_toggle_action(ctrl.action) {
                    // Modern capsule toggle switch (pill track + sliding circular knob).
                    let sw_w = 38.0;
                    let sw_h = 20.0;
                    let sw_r = RectF {
                        x: ctrl.rect.right() - sw_w,
                        y: ctrl.rect.y + (ctrl.rect.height - sw_h) * 0.5,
                        width: sw_w,
                        height: sw_h,
                    };
                    let track_bg = if ctrl.active {
                        p.accent
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.well_bg
                    };
                    let track_bdr = if ctrl.active { p.accent } else { p.card_border };
                    self.surface.solid_brush.SetColor(&track_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(sw_r, sw_h * 0.5), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&track_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(sw_r, sw_h * 0.5),
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                    let knob_x = if ctrl.active {
                        sw_r.right() - 10.0
                    } else {
                        sw_r.x + 10.0
                    };
                    let knob_col = if ctrl.active {
                        p.text_on_accent
                    } else {
                        p.text_secondary
                    };
                    self.surface.solid_brush.SetColor(&knob_col.to_d2d());
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F {
                                x: knob_x,
                                y: sw_r.y + sw_h * 0.5,
                            },
                            radiusX: 6.5,
                            radiusY: 6.5,
                        },
                        &self.surface.solid_brush,
                    );
                    continue;
                }

                let bg = if ctrl.active {
                    p.tile_active_bg
                } else if hov {
                    p.hover_bg
                } else {
                    p.card_bg
                };
                let border = if ctrl.active {
                    p.tile_active_border
                } else {
                    p.card_border
                };
                let fg = if ctrl.active || hov {
                    p.text_primary
                } else {
                    p.text_body
                };
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &self.surface.solid_brush);
                self.surface.solid_brush.SetColor(&border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(ctrl.rect, 8.0), &self.surface.solid_brush, 1.0, None);

                match ctrl.action {
                    SettingsAction::Tab(_) => {
                        self.draw_text(ctrl.label, &self.formats.pill, ctrl.rect, fg);
                        if ctrl.active {
                            let ind = RectF {
                                x: ctrl.rect.x + 16.0,
                                y: ctrl.rect.bottom() - 2.0,
                                width: ctrl.rect.width - 32.0,
                                height: 2.0,
                            };
                            self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                            ctx.FillRoundedRectangle(&rr(ind, 1.0), &self.surface.solid_brush);
                        }
                    }
                    SettingsAction::Theme(preset) => {
                        // Visual theme swatch chip + label.
                        let (sw_bg, sw_bdr, sw_ink) = theme_swatch_preview(preset);
                        let chip = RectF {
                            x: ctrl.rect.x + 7.0,
                            y: ctrl.rect.y + 8.0,
                            width: 14.0,
                            height: 14.0,
                        };
                        self.surface.solid_brush.SetColor(&sw_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(chip, 4.0), &self.surface.solid_brush);
                        self.surface.solid_brush.SetColor(&sw_bdr.to_d2d());
                        ctx.DrawRoundedRectangle(
                            &rr(chip, 4.0),
                            &self.surface.solid_brush,
                            1.0,
                            None,
                        );
                        self.surface.solid_brush.SetColor(&sw_ink.to_d2d());
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: chip.x + 7.0,
                                    y: chip.y + 7.0,
                                },
                                radiusX: 2.2,
                                radiusY: 2.2,
                            },
                            &self.surface.solid_brush,
                        );
                        self.draw_text(
                            ctrl.label,
                            &self.formats.pill,
                            RectF {
                                x: chip.right() + 2.0,
                                y: ctrl.rect.y,
                                width: ctrl.rect.width - 25.0,
                                height: ctrl.rect.height,
                            },
                            fg,
                        );
                    }
                    SettingsAction::Accent(preset) => {
                        // Real circular accent color dot + label.
                        let dot_col = accent_swatch_rgba(preset);
                        let dot_cx = ctrl.rect.x + 14.0;
                        let dot_cy = ctrl.rect.y + ctrl.rect.height * 0.5;
                        self.surface.solid_brush.SetColor(&dot_col.to_d2d());
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: dot_cx,
                                    y: dot_cy,
                                },
                                radiusX: 5.0,
                                radiusY: 5.0,
                            },
                            &self.surface.solid_brush,
                        );
                        if ctrl.active {
                            self.surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                            ctx.DrawEllipse(
                                &D2D1_ELLIPSE {
                                    point: D2D_POINT_2F {
                                        x: dot_cx,
                                        y: dot_cy,
                                    },
                                    radiusX: 6.5,
                                    radiusY: 6.5,
                                },
                                &self.surface.solid_brush,
                                1.2,
                                None,
                            );
                        }
                        self.draw_text(
                            ctrl.label,
                            &self.formats.pill,
                            RectF {
                                x: ctrl.rect.x + 22.0,
                                y: ctrl.rect.y,
                                width: ctrl.rect.width - 24.0,
                                height: ctrl.rect.height,
                            },
                            fg,
                        );
                    }
                    SettingsAction::BarPos(pos) => {
                        let icon = match pos {
                            BarPosition::Top => LucideIcon::ChevronUp,
                            BarPosition::Bottom => LucideIcon::ChevronDown,
                        };
                        let icon_col = if ctrl.active { p.accent } else { fg };
                        let cx = ctrl.rect.x + ctrl.rect.width * 0.5 - 28.0;
                        let cy = ctrl.rect.y + ctrl.rect.height * 0.5;
                        {
                            let gpu = self.gpu.borrow();
                            draw_lucide_centered(
                                ctx,
                                &gpu,
                                &self.surface.solid_brush,
                                icon,
                                cx,
                                cy,
                                13.0,
                                icon_col,
                            );
                        }
                        self.draw_text(
                            ctrl.label,
                            &self.formats.pill,
                            RectF {
                                x: ctrl.rect.x + 12.0,
                                y: ctrl.rect.y,
                                width: ctrl.rect.width - 12.0,
                                height: ctrl.rect.height,
                            },
                            fg,
                        );
                    }
                    SettingsAction::UpdaterPrimaryAction => {
                        let icon = match self.updater_status.phase {
                            UpdaterPhase::ReadyToInstall { .. } => LucideIcon::Check,
                            _ => LucideIcon::RefreshCw,
                        };
                        let icon_col = if ctrl.active { p.accent } else { fg };
                        {
                            let gpu = self.gpu.borrow();
                            draw_lucide_centered(
                                ctx,
                                &gpu,
                                &self.surface.solid_brush,
                                icon,
                                ctrl.rect.x + 16.0,
                                ctrl.rect.y + ctrl.rect.height * 0.5,
                                13.0,
                                icon_col,
                            );
                        }
                        self.draw_text(
                            ctrl.label,
                            &self.formats.pill,
                            RectF {
                                x: ctrl.rect.x + 22.0,
                                y: ctrl.rect.y,
                                width: ctrl.rect.width - 26.0,
                                height: ctrl.rect.height,
                            },
                            fg,
                        );
                    }
                    _ => {
                        self.draw_text(ctrl.label, &self.formats.pill, ctrl.rect, fg);
                    }
                }
            }

            ctx.EndDraw(None, None)?;
            let hr = self.surface.swap_chain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(windows::core::Error::from(hr));
            }
        }
        Ok(())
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
        let updater_status = core.borrow().updater_status_snapshot();
        let (intercept_win, intercept_alt_tab) = core.borrow().hook_flags();
        let (_, _, initial_h_dip, _) = build_tab_controls(
            SettingsTab::Appearance,
            &config,
            hide_taskbar,
            autostart_enabled,
            intercept_win,
            intercept_alt_tab,
            &updater_status.phase,
        );

        let (_, scale) = primary_monitor_rect_and_scale();
        let w_px = (SETTINGS_W * scale).round().max(1.0) as u32;
        let h_px = (initial_h_dip * scale).round().max(1.0) as u32;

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
                title: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    14.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                section: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                pill: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
            };
            (surf, fmts)
        };

        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );

        let mut boxed = Box::new(SettingsState {
            hwnd,
            scale,
            window_height_dip: initial_h_dip,
            visible: false,
            tab: SettingsTab::Appearance,
            config,
            hide_taskbar,
            autostart_enabled,
            intercept_win,
            intercept_alt_tab,
            updater_status,
            updater_section_y: 0.0,
            palette,
            gpu,
            surface,
            formats,
            core,
            controls: Vec::new(),
            row_labels: Vec::new(),
            hovered_idx: None,
            pending_broadcast: None,
            dirty: false,
        });
        boxed.core.borrow().register_settings_hwnd(hwnd);
        boxed.rebuild_controls();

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

    pub fn toggle(&self) {
        unsafe {
            let st = &mut *self.state;
            if st.visible {
                st.hide();
            } else {
                st.show();
            }
        }
    }

    pub fn open(&self) {
        unsafe {
            (*self.state).show();
        }
    }

    pub fn open_and_check_updates(&self) {
        unsafe {
            let st = &mut *self.state;
            st.tab = SettingsTab::Behavior;
            st.hovered_idx = None;
            st.show();
            st.core.borrow().check_for_updates_async();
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
            let (sx, sy) = decode_lparam_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            if ScreenToClient(hwnd, &mut pt).as_bool() {
                let lx = pt.x as f32 / st.scale;
                let ly = pt.y as f32 / st.scale;
                // Draggable header bar (excluding close button on far right).
                if ly <= 40.0 && lx < SETTINGS_W - 44.0 {
                    return LRESULT(HTCAPTION as isize);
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
            let hit = st.controls.iter().position(|c| c.rect.contains(lx, ly));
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
            if let Some(action) = st
                .controls
                .iter()
                .find(|c| c.rect.contains(lx, ly))
                .map(|c| c.action)
            {
                st.apply_action(action);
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

fn format_updater_status_summary(phase: &UpdaterPhase) -> String {
    match phase {
        UpdaterPhase::Idle => String::from("Ready to check"),
        UpdaterPhase::Checking => String::from("Checking GitHub..."),
        UpdaterPhase::UpToDate => String::from("Up to date"),
        UpdaterPhase::UpdateAvailable { latest_version, .. } => {
            format!("v{latest_version} available")
        }
        UpdaterPhase::Downloading { percent, .. } => format!("Downloading {percent}%"),
        UpdaterPhase::ReadyToInstall { latest_version, .. } => {
            format!("v{latest_version} verified")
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

    #[test]
    fn layout_tab_only_exposes_bar_position_size_and_scale_with_zero_dead_space() {
        let cfg = ShellCustomizationConfig::default();
        let (controls, labels, h_dip, _) = build_tab_controls(
            SettingsTab::Layout,
            &cfg,
            true,
            false,
            true,
            true,
            &UpdaterPhase::Idle,
        );

        let all_labels: Vec<&str> = controls
            .iter()
            .map(|c| c.label)
            .chain(labels.iter().map(|(_, l)| *l))
            .collect();

        assert!(all_labels.contains(&"Bar Position"));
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

        for tab in [
            SettingsTab::Appearance,
            SettingsTab::Layout,
            SettingsTab::Behavior,
        ] {
            let (ctrls, _, tab_h, _) =
                build_tab_controls(tab, &cfg, true, false, true, true, &UpdaterPhase::Idle);
            let max_bottom = ctrls
                .iter()
                .map(|c| c.rect.bottom())
                .fold(0.0_f32, f32::max);
            let dead_space = tab_h - max_bottom;
            assert!(
                (16.0..=24.0).contains(&dead_space),
                "{tab:?} dead space out of bounds: {dead_space}"
            );
        }
        assert!(h_dip < 320.0, "Layout tab should stay compact: {h_dip}");
    }
}
