use std::borrow::Cow;

use limzshell_core::models::{
    sanitize_target_monitor_id, AccentColorPreset, MonitorInfo, PomodoroChimeVolume,
    ShellAnimationStyle, ShellBorderStyle, ShellCustomizationConfig, ShellShapeProfile,
    ShellSizePreset, SurfaceThemePreset, TARGET_MONITOR_PRIMARY,
};
use limzshell_core::services::updater::UpdaterPhase;

use crate::dock_state::BarPosition;
use crate::icons::LucideIcon;
use crate::layout::RectF;

use super::types::{
    ControlKind, SectionCard, SettingsAction, SettingsControl, SettingsLayout, SettingsTab,
    ShortcutRowItem, TextItem,
};
use super::{
    CONTENT_W, CONTENT_X, EYEBROW_GAP, EYEBROW_H, HEADER_H, ROW_H, SETTINGS_BOTTOM_PAD, SETTINGS_H,
    SETTINGS_W, SIDEBAR_W,
};

pub(super) fn push_segmented_row(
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
            label: Cow::Borrowed(lbl),
            subtitle: None,
            active: *active,
            scroll_fixed: false,
            kind: ControlKind::SegmentedItem,
            action: *action,
        });
    }
}

pub(super) fn hit_test_layout_at(
    layout: &SettingsLayout,
    scroll_y: f32,
    lx: f32,
    ly: f32,
) -> Option<usize> {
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

pub(super) fn resolve_target_monitor_action_id(
    monitors: &[MonitorInfo],
    choice_idx: usize,
) -> String {
    if choice_idx == 0 {
        return String::from(TARGET_MONITOR_PRIMARY);
    }
    monitors
        .get(choice_idx - 1)
        .map(|m| sanitize_target_monitor_id(&m.id))
        .unwrap_or_else(|| String::from(TARGET_MONITOR_PRIMARY))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_settings_layout(
    tab: SettingsTab,
    config: &ShellCustomizationConfig,
    monitors: &[MonitorInfo],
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
        label: Cow::Borrowed("Close"),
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
            label: Cow::Borrowed(lbl),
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
                    label: Cow::Borrowed(lbl),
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
                    label: Cow::Borrowed(lbl),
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
                label: Cow::Borrowed(if quit_armed {
                    "Click again to reset"
                } else {
                    "Reset Appearance to Defaults"
                }),
                subtitle: Some(Cow::Borrowed(
                    "Restore default theme, accent, geometry, and motion settings",
                )),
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
                    label: Cow::Borrowed(lbl),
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
                label: Cow::Borrowed("-"),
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
                label: Cow::Borrowed("Scale"),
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
                label: Cow::Borrowed("+"),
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
            y += size_h + 14.0;

            // Group 3: Target Monitor selector.
            y += EYEBROW_H + EYEBROW_GAP;
            let mon_y = y;
            let active_target = sanitize_target_monitor_id(&config.target_monitor_id);
            let mut mon_divs = Vec::new();
            let mon_rows = if monitors.len() <= 1 {
                let single_sub = if let Some(mon) = monitors.first() {
                    let scale_pct = (mon.scale_factor * 100.0).round() as u32;
                    Cow::Owned(format!(
                        "{}x{} · {}% · Single display detected",
                        mon.width, mon.height, scale_pct
                    ))
                } else {
                    Cow::Borrowed("Follows Windows primary display")
                };
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 4.0,
                        y: mon_y + 2.0,
                        width: CONTENT_W - 8.0,
                        height: ROW_H - 4.0,
                    },
                    label: Cow::Borrowed("Primary Display"),
                    subtitle: Some(single_sub),
                    active: true,
                    scroll_fixed: false,
                    kind: ControlKind::ChoiceRow(LucideIcon::Monitor),
                    action: SettingsAction::TargetMonitor(0),
                });
                1usize
            } else {
                controls.push(SettingsControl {
                    rect: RectF {
                        x: CONTENT_X + 4.0,
                        y: mon_y + 2.0,
                        width: CONTENT_W - 8.0,
                        height: ROW_H - 4.0,
                    },
                    label: Cow::Borrowed("Primary Display"),
                    subtitle: Some(Cow::Borrowed("Follows Windows primary display")),
                    active: active_target == TARGET_MONITOR_PRIMARY,
                    scroll_fixed: false,
                    kind: ControlKind::ChoiceRow(LucideIcon::Monitor),
                    action: SettingsAction::TargetMonitor(0),
                });
                for (i, mon) in monitors.iter().enumerate() {
                    let row_idx = i + 1;
                    let ry = mon_y + (row_idx as f32) * ROW_H;
                    mon_divs.push(ry);
                    let label = if mon.is_primary {
                        Cow::Owned(format!("{} (Primary)", mon.name))
                    } else {
                        Cow::Owned(mon.name.clone())
                    };
                    let scale_pct = (mon.scale_factor * 100.0).round() as u32;
                    let subtitle = Cow::Owned(format!(
                        "{}x{} · {}% · {}, {}",
                        mon.width, mon.height, scale_pct, mon.x, mon.y
                    ));
                    controls.push(SettingsControl {
                        rect: RectF {
                            x: CONTENT_X + 4.0,
                            y: ry + 2.0,
                            width: CONTENT_W - 8.0,
                            height: ROW_H - 4.0,
                        },
                        label,
                        subtitle: Some(subtitle),
                        active: active_target == mon.id,
                        scroll_fixed: false,
                        kind: ControlKind::ChoiceRow(LucideIcon::Monitor),
                        action: SettingsAction::TargetMonitor(row_idx),
                    });
                }
                monitors.len() + 1
            };
            let mon_h = (mon_rows as f32) * ROW_H;
            cards.push(SectionCard {
                rect: RectF {
                    x: CONTENT_X,
                    y: mon_y,
                    width: CONTENT_W,
                    height: mon_h,
                },
                eyebrow: Some("TARGET MONITOR"),
                dividers: mon_divs,
                wells: Vec::new(),
            });
            y += mon_h;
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
                    label: Cow::Borrowed(lbl),
                    subtitle: Some(Cow::Borrowed(sub)),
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
                    label: Cow::Borrowed(lbl),
                    subtitle: Some(Cow::Borrowed(sub)),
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
                    label: Cow::Borrowed(lbl),
                    subtitle: Some(Cow::Borrowed(sub)),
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
                label: Cow::Borrowed(if quit_armed {
                    "Click again to quit"
                } else {
                    "Quit LimzShell"
                }),
                subtitle: Some(Cow::Borrowed(
                    "Exit LimzShell and restore the Windows taskbar (Ctrl + Alt + Q)",
                )),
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
                label: Cow::Borrowed(btn_label),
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
                label: Cow::Borrowed("Open Logs Folder"),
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
