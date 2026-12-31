use super::monitor::{
    clamp_dpi_scale, compute_dock_window_bounds, format_monitor_id, select_target_monitor_index,
    sort_resolved_monitors, ResolvedMonitor,
};
use super::state::{
    apply_idle_hide_timer_tick, effective_fullscreen_hidden_for, effective_hidden_for,
    resolve_dock_hover_action, DockHoverAction,
};
use crate::dock_layout::*;
use crate::dock_state::*;
use limzshell_core::models::{MonitorInfo, ShellCustomizationConfig, TARGET_MONITOR_PRIMARY};
use windows::Win32::Foundation::RECT;

use crate::dock_layout::dock_target_island_metrics;
use crate::dock_state::dock_island_gap;
use crate::layout::compute_morph_pill_rect;
use crate::window::compute_pill_window_bounds;
use limzshell_core::models::{ShellAnimationStyle, ShellShapeProfile, ShellSizePreset};

#[test]
fn winsearch_hover_closes_preview_without_toggling_search() {
    assert_eq!(
        resolve_dock_hover_action(DockHitTarget::WinSearchButton),
        DockHoverAction::ClosePreview
    );
    assert_eq!(
        resolve_dock_hover_action(DockHitTarget::AppSlot(2)),
        DockHoverAction::InspectAppSlot(2)
    );
    assert_eq!(
        resolve_dock_hover_action(DockHitTarget::PreviewCardBody),
        DockHoverAction::KeepPreviewOpen
    );
    assert_eq!(
        resolve_dock_hover_action(DockHitTarget::PreviewCloseButton),
        DockHoverAction::KeepPreviewOpen
    );
}

#[test]
fn fullscreen_override_bypasses_hidden_for_search_alttab_and_settings_and_restores_on_close() {
    // Without override in fullscreen, both effective flags stay hidden.
    assert!(effective_fullscreen_hidden_for(
        true,
        CenterDockExpandMode::None,
        false,
        DockExpandMode::None,
    ));
    assert!(effective_hidden_for(
        true,
        true,
        CenterDockExpandMode::None,
        false,
        DockExpandMode::None,
    ));

    // WinSearch active overrides fullscreen + idle hide.
    assert!(!effective_fullscreen_hidden_for(
        true,
        CenterDockExpandMode::WinSearch,
        true,
        DockExpandMode::None,
    ));
    assert!(!effective_hidden_for(
        true,
        true,
        CenterDockExpandMode::WinSearch,
        true,
        DockExpandMode::None,
    ));

    // AltTab active overrides fullscreen + idle hide.
    assert!(!effective_fullscreen_hidden_for(
        true,
        CenterDockExpandMode::AltTab,
        false,
        DockExpandMode::None,
    ));
    assert!(!effective_hidden_for(
        true,
        true,
        CenterDockExpandMode::AltTab,
        false,
        DockExpandMode::None,
    ));

    // Embedded RightSettings active overrides fullscreen + idle hide.
    assert!(!effective_fullscreen_hidden_for(
        true,
        CenterDockExpandMode::None,
        false,
        DockExpandMode::RightSettings,
    ));
    assert!(!effective_hidden_for(
        true,
        true,
        CenterDockExpandMode::None,
        false,
        DockExpandMode::RightSettings,
    ));

    // Closing back to None in fullscreen restores hidden state.
    assert!(effective_fullscreen_hidden_for(
        true,
        CenterDockExpandMode::None,
        false,
        DockExpandMode::None,
    ));
    assert!(effective_hidden_for(
        true,
        false,
        CenterDockExpandMode::None,
        false,
        DockExpandMode::None,
    ));
}

#[test]
fn idle_hide_timer_guard_ignores_fire_during_fullscreen() {
    let mut idle = IdleAutoHideState::new(true);
    assert_eq!(
        idle.sync_activity(false),
        IdleHideTimerAction::ArmHide(crate::dock_state::IDLE_AUTO_HIDE_DELAY_MS)
    );
    // Timer firing while fullscreen must not latch idle_hide.hidden = true.
    assert!(!apply_idle_hide_timer_tick(&mut idle, true, false));
    assert!(!idle.hidden);

    // Outside fullscreen, firing the timer hides as expected.
    assert!(apply_idle_hide_timer_tick(&mut idle, false, false));
    assert!(idle.hidden);
}

#[test]
fn bottom_position_aligns_all_four_islands_within_1px_and_keeps_hrgn_in_bounds() {
    let mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    for scale in [1.0_f32, 1.25, 1.5, 1.75] {
        let (dock_x, dock_y, dock_w_px, dock_h_px, logical_w) =
            compute_dock_window_bounds(mon, scale, BarPosition::Bottom);
        let logical_h = (dock_h_px as f32) / scale;
        assert_eq!(dock_x, mon.left);
        assert!(dock_y >= mon.top);
        assert_eq!(dock_y + dock_h_px as i32, mon.bottom);

        let resting_h = dock_resting_height(ShellSizePreset::Default, 100);
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::None,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            logical_w,
            logical_h,
        );
        let layout = compute_dock_layout(
            logical_w,
            logical_h,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BarPosition::Bottom,
            6,
            Some(3),
            false,
            188.0,
            None,
            DockExpandMode::None,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            false,
            IslandMorphState {
                left_stats_expand: 0.0,
                left_stats_width: sw,
                left_stats_height: sh,
                left_stats_radius: sr,
                left_weather_expand: 0.0,
                left_weather_width: ww,
                left_weather_height: wh,
                left_weather_radius: wr,
                right_controls_expand: 0.0,
                right_controls_width: rw,
                right_controls_height: rh,
                right_controls_radius: rr,
                ..Default::default()
            },
            0.0,
        );

        let (_, pill_y, _, pill_h_px) = compute_pill_window_bounds(
            mon,
            Some(layout.pill_center_x()),
            scale,
            BarPosition::Bottom,
        );
        assert_eq!(pill_y + pill_h_px as i32, mon.bottom);

        let pill_rect = compute_morph_pill_rect(
            crate::state_machine::TOP_PILL_CANVAS_WIDTH,
            188.0,
            resting_h,
            BarPosition::Bottom,
        );

        let expected_bottom_px = mon.bottom as f32 - BOTTOM_DOCK_FLOATING_MARGIN_Y * scale;
        let expected_top_px = expected_bottom_px - resting_h * scale;

        let stats_top_px = dock_y as f32 + layout.left_stats_island.y * scale;
        let stats_bot_px = dock_y as f32 + layout.left_stats_island.bottom() * scale;
        let weather_top_px = dock_y as f32 + layout.left_weather_island.y * scale;
        let weather_bot_px = dock_y as f32 + layout.left_weather_island.bottom() * scale;
        let center_top_px = dock_y as f32 + layout.center_island.y * scale;
        let center_bot_px = dock_y as f32 + layout.center_island.bottom() * scale;
        let controls_top_px = dock_y as f32 + layout.right_controls_island.y * scale;
        let controls_bot_px = dock_y as f32 + layout.right_controls_island.bottom() * scale;
        let settings_top_px = dock_y as f32 + layout.right_settings_island.y * scale;
        let settings_bot_px = dock_y as f32 + layout.right_settings_island.bottom() * scale;
        let pill_top_px = pill_y as f32 + pill_rect.y * scale;
        let pill_bot_px = pill_y as f32 + pill_rect.bottom() * scale;

        for (name, top, bot) in [
            ("LeftStats", stats_top_px, stats_bot_px),
            ("LeftWeather", weather_top_px, weather_bot_px),
            ("TopPillHost", pill_top_px, pill_bot_px),
            ("CenterAppsDock", center_top_px, center_bot_px),
            ("RightControls", controls_top_px, controls_bot_px),
            ("RightSettings", settings_top_px, settings_bot_px),
        ] {
            assert!(
                (top - expected_top_px).abs() <= 1.0,
                "{name} top misaligned at scale {scale}: got {top}, expected {expected_top_px}"
            );
            assert!(
                    (bot - expected_bottom_px).abs() <= 1.0,
                    "{name} bottom misaligned at scale {scale}: got {bot}, expected {expected_bottom_px}"
                );
            assert!(top >= mon.top as f32 && bot <= mon.bottom as f32);
        }

        let rects =
            compute_dock_region_rects(&layout, ShellShapeProfile::Pill, false, false, false, scale);
        assert_eq!(rects.len(), 5);
        for r in &rects {
            assert!(r.left >= 0 && r.top >= 0, "negative HRGN rect: {r:?}");
            assert!(
                r.right <= dock_w_px as i32 && r.bottom <= dock_h_px as i32,
                "HRGN rect exceeds HWND bounds ({dock_w_px}x{dock_h_px}): {r:?}"
            );
        }
    }
}

#[test]
fn top_bottom_top_cycle_and_left_right_expand_keeps_pill_and_center_in_lockstep() {
    let mut config = ShellCustomizationConfig::default();
    BarPosition::Top.apply_to_config(&mut config);
    assert_eq!(BarPosition::from_config(&config), BarPosition::Top);
    BarPosition::Bottom.apply_to_config(&mut config);
    assert_eq!(BarPosition::from_config(&config), BarPosition::Bottom);
    BarPosition::Top.apply_to_config(&mut config);
    assert_eq!(BarPosition::from_config(&config), BarPosition::Top);

    let gap = dock_island_gap(ShellSizePreset::Default);
    let mut anim = DockAnimator::new(ShellAnimationStyle::Smooth);
    let ((rest_sw, rest_sh, rest_sr), (rest_ww, rest_wh, rest_wr), (rest_rw, rest_rh, rest_rr)) =
        dock_target_island_metrics(
            DockExpandMode::None,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
    anim.sync_left_stats_morph(false, rest_sw, rest_sh, rest_sr, true);
    anim.sync_left_weather_morph(false, rest_ww, rest_wh, rest_wr, true);
    anim.sync_right_controls_morph(false, rest_rw, rest_rh, rest_rr, true);
    assert!(!anim.is_active());

    for mode in [
        DockExpandMode::LeftSystem,
        DockExpandMode::LeftWeather,
        DockExpandMode::RightControls,
    ] {
        let ((tsw, tsh, tsr), (tww, twh, twr), (trw, trh, trr)) = dock_target_island_metrics(
            mode,
            ControlCenterSubView::Main,
            2,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
        anim.sync_left_stats_morph(mode == DockExpandMode::LeftSystem, tsw, tsh, tsr, false);
        anim.sync_left_weather_morph(mode == DockExpandMode::LeftWeather, tww, twh, twr, false);
        anim.sync_right_controls_morph(mode == DockExpandMode::RightControls, trw, trh, trr, false);
        assert!(
            anim.is_active(),
            "animator must activate when expanding {mode:?}"
        );

        let mut max_region_h = 0i32;
        for _ in 0..180 {
            anim.step(1.0 / 120.0, false);
            let morph = IslandMorphState {
                left_stats_expand: anim.left_stats_expand.position,
                left_stats_width: anim.left_stats_width.position,
                left_stats_height: anim.left_stats_height.position,
                left_stats_radius: anim.left_stats_radius.position,
                left_weather_expand: anim.left_weather_expand.position,
                left_weather_width: anim.left_weather_width.position,
                left_weather_height: anim.left_weather_height.position,
                left_weather_radius: anim.left_weather_radius.position,
                right_controls_expand: anim.right_controls_expand.position,
                right_controls_width: anim.right_controls_width.position,
                right_controls_height: anim.right_controls_height.position,
                right_controls_radius: anim.right_controls_radius.position,
                ..Default::default()
            };
            let lay = compute_dock_layout(
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                BarPosition::Top,
                6,
                None,
                false,
                188.0,
                None,
                mode,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                2,
                0,
                false,
                morph,
                0.0,
            );
            assert!(
                ((lay.left_weather_island.x - lay.left_stats_island.right()) - gap).abs() < 0.5,
                "stats-to-weather gap drifted during {mode:?}"
            );
            assert!(
                ((lay.pill_slot.x - lay.left_weather_island.right()) - gap).abs() < 0.5,
                "weather-to-pill gap drifted during {mode:?}"
            );
            assert!(
                ((lay.center_island.x - lay.pill_slot.right()) - gap).abs() < 0.5,
                "pill-to-center gap drifted during {mode:?}"
            );
            assert!(
                ((lay.right_controls_island.x - lay.center_island.right()) - gap).abs() < 0.5,
                "center-to-controls gap drifted during {mode:?}"
            );
            assert!(
                ((lay.right_settings_island.x - lay.right_controls_island.right()) - gap).abs()
                    < 0.5,
                "controls-to-settings gap drifted during {mode:?}"
            );
            let rects =
                compute_dock_region_rects(&lay, ShellShapeProfile::Pill, false, false, false, 1.0);
            for r in &rects {
                max_region_h = max_region_h.max(r.bottom - r.top);
            }
            if !anim.is_active() {
                break;
            }
        }
        assert!(!anim.is_active(), "animator must settle for {mode:?}");
        assert!(
            max_region_h > 150,
            "HRGN must expand vertically for {mode:?}, got {max_region_h}px"
        );

        // Collapse back to resting.
        anim.sync_left_stats_morph(false, rest_sw, rest_sh, rest_sr, false);
        anim.sync_left_weather_morph(false, rest_ww, rest_wh, rest_wr, false);
        anim.sync_right_controls_morph(false, rest_rw, rest_rh, rest_rr, false);
        for _ in 0..180 {
            anim.step(1.0 / 120.0, false);
            if !anim.is_active() {
                break;
            }
        }
        assert!(!anim.is_active());
    }
}

#[test]
fn monitor_id_formatting_and_dpi_clamping_are_deterministic() {
    let right_rect = RECT {
        left: 1920,
        top: 0,
        right: 3840,
        bottom: 1080,
    };
    assert_eq!(
        format_monitor_id("\\\\.\\DISPLAY2\0\0", right_rect),
        "\\\\.\\DISPLAY2@1920,0:1920x1080"
    );

    let left_rect = RECT {
        left: -2560,
        top: -120,
        right: 0,
        bottom: 1320,
    };
    assert_eq!(
        format_monitor_id("  \\\\.\\DISPLAY3  ", left_rect),
        "\\\\.\\DISPLAY3@-2560,-120:2560x1440"
    );

    assert_eq!(clamp_dpi_scale(0), 1.0);
    assert_eq!(clamp_dpi_scale(96), 1.0);
    assert_eq!(clamp_dpi_scale(144), 1.5);
    assert_eq!(clamp_dpi_scale(24), 0.5);
    assert_eq!(clamp_dpi_scale(960), 4.0);
}

#[test]
fn sort_resolved_monitors_orders_primary_first_then_left_and_top() {
    let make = |id: &str, left: i32, top: i32, w: i32, h: i32, primary: bool| ResolvedMonitor {
        info: MonitorInfo {
            id: id.to_string(),
            name: String::new(),
            width: w as u32,
            height: h as u32,
            x: left,
            y: top,
            scale_factor: 1.0,
            is_primary: primary,
        },
        rect: RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        },
        work_rect: RECT {
            left,
            top,
            right: left + w,
            bottom: top + h - 40,
        },
        scale: 1.0,
        hmonitor_raw: 0,
    };

    let mut list = vec![
        make(
            "\\\\.\\DISPLAY3@1920,0:1920x1080",
            1920,
            0,
            1920,
            1080,
            false,
        ),
        make(
            "\\\\.\\DISPLAY2@-1920,0:1920x1080",
            -1920,
            0,
            1920,
            1080,
            false,
        ),
        make("\\\\.\\DISPLAY1@0,0:2560x1440", 0, 0, 2560, 1440, true),
    ];
    sort_resolved_monitors(&mut list);

    assert!(list[0].info.is_primary);
    assert_eq!(list[0].info.name, "Display 1");
    assert_eq!(list[1].rect.left, -1920);
    assert_eq!(list[1].info.name, "Display 2");
    assert_eq!(list[2].rect.left, 1920);
    assert_eq!(list[2].info.name, "Display 3");
}

#[test]
fn select_target_monitor_index_handles_primary_exact_match_and_disconnect_fallback() {
    assert_eq!(
        select_target_monitor_index(&[], TARGET_MONITOR_PRIMARY),
        None
    );

    let monitors = vec![
        MonitorInfo {
            id: String::from("\\\\.\\DISPLAY2@-1920,0:1920x1080"),
            name: String::from("Display 2"),
            width: 1920,
            height: 1080,
            x: -1920,
            y: 0,
            scale_factor: 1.0,
            is_primary: false,
        },
        MonitorInfo {
            id: String::from("\\\\.\\DISPLAY1@0,0:2560x1440"),
            name: String::from("Display 1"),
            width: 2560,
            height: 1440,
            x: 0,
            y: 0,
            scale_factor: 1.25,
            is_primary: true,
        },
    ];

    assert_eq!(
        select_target_monitor_index(&monitors, TARGET_MONITOR_PRIMARY),
        Some(1)
    );
    assert_eq!(select_target_monitor_index(&monitors, ""), Some(1));
    assert_eq!(
        select_target_monitor_index(&monitors, "\\\\.\\DISPLAY2@-1920,0:1920x1080"),
        Some(0)
    );
    // Disconnected external monitor falls back safely to primary.
    assert_eq!(
        select_target_monitor_index(&monitors, "\\\\.\\DISPLAY9@3840,0:1920x1080"),
        Some(1)
    );
}
