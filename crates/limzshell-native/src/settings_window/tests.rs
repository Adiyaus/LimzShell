use std::time::{Duration, Instant};

use limzshell_core::models::{MonitorInfo, ShellCustomizationConfig, TARGET_MONITOR_PRIMARY};
use limzshell_core::services::updater::UpdaterPhase;

use crate::layout::RectF;

use super::layout::{build_settings_layout, hit_test_layout_at, resolve_target_monitor_action_id};
use super::types::{
    ControlKind, QuitConfirmOutcome, QuitConfirmState, SettingsAction, SettingsTab,
};
use super::{
    CONTENT_W, CONTENT_X, HEADER_H, QUIT_CONFIRM_TIMEOUT_MS, SETTINGS_H, SETTINGS_W, SIDEBAR_W,
};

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
            &[],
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
        &[],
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
        .map(|c| c.label.as_ref())
        .chain(lay.labels.iter().map(|t| t.text))
        .chain(lay.cards.iter().filter_map(|c| c.eyebrow))
        .collect();

    assert!(all_labels.contains(&"BAR POSITION"));
    assert!(all_labels.contains(&"TARGET MONITOR"));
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
        &[],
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
        &[],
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
        &[],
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
        &[],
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
        &[],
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

#[test]
fn layout_tab_target_monitor_handles_single_and_multi_monitor_selection() {
    let single = vec![MonitorInfo {
        id: String::from("\\\\.\\DISPLAY1@0,0:1920x1080"),
        name: String::from("Display 1"),
        width: 1920,
        height: 1080,
        x: 0,
        y: 0,
        scale_factor: 1.0,
        is_primary: true,
    }];
    let cfg_default = ShellCustomizationConfig::default();
    let lay_single = build_settings_layout(
        SettingsTab::Layout,
        &cfg_default,
        &single,
        true,
        false,
        "Launch LimzShell automatically at sign-in",
        true,
        true,
        false,
        &UpdaterPhase::Idle,
    );
    let single_choices: Vec<_> = lay_single
        .controls
        .iter()
        .filter(|c| matches!(c.action, SettingsAction::TargetMonitor(_)))
        .collect();
    assert_eq!(single_choices.len(), 1);
    assert_eq!(single_choices[0].label.as_ref(), "Primary Display");
    assert!(single_choices[0].active);

    let dual = vec![
        single[0].clone(),
        MonitorInfo {
            id: String::from("\\\\.\\DISPLAY2@1920,0:2560x1440"),
            name: String::from("Display 2"),
            width: 2560,
            height: 1440,
            x: 1920,
            y: 0,
            scale_factor: 1.25,
            is_primary: false,
        },
    ];
    let cfg_ext = ShellCustomizationConfig {
        target_monitor_id: resolve_target_monitor_action_id(&dual, 2),
        ..ShellCustomizationConfig::default()
    };
    assert_eq!(
        cfg_ext.target_monitor_id,
        "\\\\.\\DISPLAY2@1920,0:2560x1440"
    );
    assert_eq!(
        resolve_target_monitor_action_id(&dual, 0),
        TARGET_MONITOR_PRIMARY
    );
    assert_eq!(
        resolve_target_monitor_action_id(&dual, 99),
        TARGET_MONITOR_PRIMARY
    );

    let lay_dual = build_settings_layout(
        SettingsTab::Layout,
        &cfg_ext,
        &dual,
        true,
        false,
        "Launch LimzShell automatically at sign-in",
        true,
        true,
        false,
        &UpdaterPhase::Idle,
    );
    let dual_choices: Vec<_> = lay_dual
        .controls
        .iter()
        .filter(|c| matches!(c.action, SettingsAction::TargetMonitor(_)))
        .collect();
    assert_eq!(dual_choices.len(), 3);
    assert!(!dual_choices[0].active);
    assert!(!dual_choices[1].active);
    assert!(dual_choices[2].active);
    assert_eq!(dual_choices[2].label.as_ref(), "Display 2");
    for c in &dual_choices {
        assert!(!c.label.contains('\u{2014}'));
        if let Some(sub) = &c.subtitle {
            assert!(!sub.contains('\u{2014}'));
        }
    }
}
