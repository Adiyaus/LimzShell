use super::metrics::DOCK_TOOLTIP_DWELL_MS;
use super::*;
use crate::dock_state::*;
use crate::layout::RectF;
use limzshell_core::models::{ShellShapeProfile, ShellSizePreset};

use crate::dock_state::BOTTOM_DOCK_CANVAS_HEIGHT;

fn resting_morph(privacy: bool) -> IslandMorphState {
    let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
        DockExpandMode::None,
        ControlCenterSubView::Main,
        0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        privacy,
        1920.0,
        440.0,
    );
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
    }
}

#[test]
fn split_five_capsules_hit_targets_and_transparent_click_through_gaps() {
    let morph = resting_morph(true);
    let gap = dock_island_gap(ShellSizePreset::Default);
    for pos in [BarPosition::Top, BarPosition::Bottom] {
        let layout = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            pos,
            4,
            Some(2),
            true,
            188.0,
            None,
            DockExpandMode::None,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            false,
            morph,
            0.0,
        );
        let mid_y = layout.row_y + layout.row_height * 0.5;

        // All 5 inter-capsule gaps and the TopPill slot must be Outside (click-through).
        let gap_xs = [
            layout.left_stats_island.right() + gap * 0.5,
            layout.left_weather_island.right() + gap * 0.5,
            layout.pill_center_x(),
            layout.pill_slot.right() + gap * 0.5,
            layout.center_island.right() + gap * 0.5,
            layout.right_controls_island.right() + gap * 0.5,
        ];
        for gx in gap_xs {
            assert_eq!(
                hit_test_dock_point(&layout, gx, mid_y),
                DockHitTarget::Outside,
                "Gap at x={gx} must be click-through"
            );
        }

        // HRGN must contain all 5 BottomDockHost capsules and exclude all gaps + pill_slot.
        let rects =
            compute_dock_region_rects(&layout, ShellShapeProfile::Pill, false, false, false, 1.0);
        assert_eq!(rects.len(), 5);
        for capsule in [
            layout.left_stats_island,
            layout.left_weather_island,
            layout.center_island,
            layout.right_controls_island,
            layout.right_settings_island,
        ] {
            let cx = (capsule.x + capsule.width * 0.5) as i32;
            let cy = (capsule.y + capsule.height * 0.5) as i32;
            assert!(rects.iter().any(|r| r.contains_px(cx, cy)));
        }
        for gx in gap_xs {
            assert!(
                !rects.iter().any(|r| r.contains_px(gx as i32, mid_y as i32)),
                "HRGN must exclude gap/pill at x={gx}"
            );
        }

        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.left_cpu_ram_hit.x + 8.0,
                layout.left_cpu_ram_hit.y + 8.0
            ),
            DockHitTarget::LeftCpuRamHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.weather_rect.x + 8.0,
                layout.weather_rect.y + 8.0
            ),
            DockHitTarget::LeftWeatherHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.caffeine_btn.x + 5.0,
                layout.caffeine_btn.y + 5.0
            ),
            DockHitTarget::LeftCaffeineHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.volume_btn.x + 8.0,
                layout.volume_btn.y + 8.0
            ),
            DockHitTarget::RightVolumeHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.brightness_btn.x + 8.0,
                layout.brightness_btn.y + 8.0
            ),
            DockHitTarget::RightBrightnessHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.right_status_btn.x + 8.0,
                layout.right_status_btn.y + 8.0
            ),
            DockHitTarget::RightStatusHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.win_search_btn.x + layout.win_search_btn.width * 0.5,
                layout.win_search_btn.y + layout.win_search_btn.height * 0.5
            ),
            DockHitTarget::WinSearchButton
        );
        assert!(
            layout.win_search_divider_x > layout.win_search_btn.right()
                && layout.win_search_divider_x < layout.app_slots[0].x
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.right_settings_island.x + layout.right_settings_island.width * 0.5,
                layout.right_settings_island.y + layout.right_settings_island.height * 0.5
            ),
            DockHitTarget::OpenSettings
        );
    }
}

#[test]
fn in_place_morph_anchors_bottom_upward_and_top_downward_without_overlap() {
    let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
        DockExpandMode::LeftSystem,
        ControlCenterSubView::Main,
        0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        false,
        1920.0,
        440.0,
    );
    let bot = compute_dock_layout(
        1920.0,
        440.0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        BarPosition::Bottom,
        6,
        None,
        false,
        188.0,
        None,
        DockExpandMode::LeftSystem,
        CenterDockExpandMode::None,
        ControlCenterSubView::Main,
        PendingPowerConfirm::None,
        0,
        0,
        false,
        IslandMorphState {
            left_stats_expand: 1.0,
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
    assert!((bot.left_stats_island.bottom() - (bot.row_y + bot.row_height)).abs() < 0.5);
    assert!(bot.left_stats_island.y < bot.row_y);
    assert!(bot.left_stats_island.right() < bot.left_weather_island.x);
    assert!((bot.left_weather_island.height - bot.row_height).abs() < 0.5);
    assert!(bot.left_system_panel.is_some());
    assert!(bot.left_weather_panel.is_none());

    let ((sw2, sh2, sr2), (ww2, wh2, wr2), (rw2, rh2, rr2)) = dock_target_island_metrics(
        DockExpandMode::LeftWeather,
        ControlCenterSubView::Main,
        0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        false,
        1920.0,
        440.0,
    );
    let top = compute_dock_layout(
        1920.0,
        440.0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        BarPosition::Top,
        6,
        None,
        false,
        200.0,
        None,
        DockExpandMode::LeftWeather,
        CenterDockExpandMode::None,
        ControlCenterSubView::Main,
        PendingPowerConfirm::None,
        0,
        0,
        false,
        IslandMorphState {
            left_stats_expand: 0.0,
            left_stats_width: sw2,
            left_stats_height: sh2,
            left_stats_radius: sr2,
            left_weather_expand: 1.0,
            left_weather_width: ww2,
            left_weather_height: wh2,
            left_weather_radius: wr2,
            right_controls_expand: 0.0,
            right_controls_width: rw2,
            right_controls_height: rh2,
            right_controls_radius: rr2,
            ..Default::default()
        },
        0.0,
    );
    assert!((top.left_weather_island.y - BOTTOM_DOCK_FLOATING_MARGIN_Y).abs() < 0.5);
    assert!(top.left_weather_island.bottom() > top.row_y + top.row_height);
    assert!(top.left_stats_island.right() < top.left_weather_island.x);
    assert!((top.left_stats_island.height - top.row_height).abs() < 0.5);
    assert!(top.left_weather_island.right() < top.pill_slot.x);
    assert!(top.left_weather_panel.is_some());
    assert!(top.left_system_panel.is_none());

    let rects = compute_dock_region_rects(&top, ShellShapeProfile::Pill, false, false, false, 1.0);
    assert_eq!(rects.len(), 5);
    assert!(!rects.iter().any(|r| r.contains_px(20, 20)));
    assert!(!rects.iter().any(|r| r.contains_px(1890, 20)));
    assert!(!rects
        .iter()
        .any(|r| r.contains_px(top.pill_center_x() as i32, 20)));
    assert!(rects.iter().any(|r| r.contains_px(
        (top.left_weather_island.x + 40.0) as i32,
        (top.left_weather_island.y + 80.0) as i32
    )));
}

fn expanded_layout_for(
    mode: DockExpandMode,
    subview: ControlCenterSubView,
    mixer_count: usize,
    bar_position: BarPosition,
) -> DockLayout {
    let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
        mode,
        subview,
        mixer_count,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        false,
        1920.0,
        440.0,
    );
    compute_dock_layout(
        1920.0,
        440.0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        bar_position,
        5,
        None,
        false,
        188.0,
        None,
        mode,
        CenterDockExpandMode::None,
        subview,
        PendingPowerConfirm::None,
        mixer_count,
        4,
        false,
        IslandMorphState {
            left_stats_expand: if mode == DockExpandMode::LeftSystem {
                1.0
            } else {
                0.0
            },
            left_stats_width: sw,
            left_stats_height: sh,
            left_stats_radius: sr,
            left_weather_expand: if mode == DockExpandMode::LeftWeather {
                1.0
            } else {
                0.0
            },
            left_weather_width: ww,
            left_weather_height: wh,
            left_weather_radius: wr,
            right_controls_expand: if mode == DockExpandMode::RightControls {
                1.0
            } else {
                0.0
            },
            right_controls_width: rw,
            right_controls_height: rh,
            right_controls_radius: rr,
            ..Default::default()
        },
        0.0,
    )
}

#[test]
fn expanded_panels_have_collapse_hit_targets_and_zero_dead_space() {
    for pos in [BarPosition::Top, BarPosition::Bottom] {
        let sys_lay = expanded_layout_for(
            DockExpandMode::LeftSystem,
            ControlCenterSubView::Main,
            0,
            pos,
        );
        let sys = sys_lay.left_system_panel.as_ref().expect("left system");
        assert!(sys.collapse_btn.width >= 20.0 && sys.collapse_btn.height >= 20.0);
        assert_eq!(
            hit_test_dock_point(
                &sys_lay,
                sys.collapse_btn.x + sys.collapse_btn.width * 0.5,
                sys.collapse_btn.y + sys.collapse_btn.height * 0.5
            ),
            DockHitTarget::PanelCollapseButton
        );
        assert_eq!(
            hit_test_dock_point(
                &sys_lay,
                sys.tab_weather_btn.x + sys.tab_weather_btn.width * 0.5,
                sys.tab_weather_btn.y + sys.tab_weather_btn.height * 0.5
            ),
            DockHitTarget::LeftTabWeather
        );
        let sys_pad = sys.bounds.bottom() - sys.caffeine_btn.bottom();
        assert!(
            (10.0..=18.0).contains(&sys_pad),
            "LeftSystem bottom dead space out of range: {sys_pad}"
        );

        let wx_lay = expanded_layout_for(
            DockExpandMode::LeftWeather,
            ControlCenterSubView::Main,
            0,
            pos,
        );
        let wx = wx_lay.left_weather_panel.as_ref().expect("left weather");
        assert!(wx.collapse_btn.width >= 20.0 && wx.collapse_btn.height >= 20.0);
        assert_eq!(
            hit_test_dock_point(
                &wx_lay,
                wx.collapse_btn.x + wx.collapse_btn.width * 0.5,
                wx.collapse_btn.y + wx.collapse_btn.height * 0.5
            ),
            DockHitTarget::PanelCollapseButton
        );
        assert_eq!(
            hit_test_dock_point(
                &wx_lay,
                wx.tab_system_btn.x + wx.tab_system_btn.width * 0.5,
                wx.tab_system_btn.y + wx.tab_system_btn.height * 0.5
            ),
            DockHitTarget::LeftTabSystem
        );
        let wx_pad = wx.bounds.bottom()
            - wx.calendar_day_rects
                .last()
                .map(|r| r.bottom())
                .unwrap_or(wx.detail_rect.bottom());
        assert!(
            (10.0..=18.0).contains(&wx_pad),
            "LeftWeather bottom dead space out of range: {wx_pad}"
        );

        for rows in [1usize, 2, 3] {
            let rc_lay = expanded_layout_for(
                DockExpandMode::RightControls,
                ControlCenterSubView::Main,
                rows,
                pos,
            );
            let ctrl = rc_lay
                .right_controls_panel
                .as_ref()
                .expect("right controls");
            assert!(ctrl.collapse_btn.width >= 20.0 && ctrl.collapse_btn.height >= 20.0);
            assert_eq!(
                hit_test_dock_point(
                    &rc_lay,
                    ctrl.collapse_btn.x + ctrl.collapse_btn.width * 0.5,
                    ctrl.collapse_btn.y + ctrl.collapse_btn.height * 0.5
                ),
                DockHitTarget::PanelCollapseButton
            );
            let rc_pad = ctrl.bounds.bottom() - ctrl.power_lock.bottom();
            assert!(
                (10.0..=18.0).contains(&rc_pad),
                "RightControls ({rows} rows) bottom dead space out of range: {rc_pad}"
            );
            assert!(
                (rc_lay.right_settings_island.height - rc_lay.row_height).abs() < 0.5,
                "Settings capsule must stay resting while RightControls expands"
            );
        }

        for sub in [
            ControlCenterSubView::WifiList,
            ControlCenterSubView::BluetoothList,
        ] {
            let sub_lay = expanded_layout_for(DockExpandMode::RightControls, sub, 0, pos);
            let ctrl = sub_lay.right_controls_panel.as_ref().expect("subview");
            assert!(ctrl.collapse_btn.width >= 20.0 && ctrl.collapse_btn.height >= 20.0);
            assert_eq!(
                hit_test_dock_point(
                    &sub_lay,
                    ctrl.collapse_btn.x + ctrl.collapse_btn.width * 0.5,
                    ctrl.collapse_btn.y + ctrl.collapse_btn.height * 0.5
                ),
                DockHitTarget::PanelCollapseButton
            );
            assert_eq!(
                hit_test_dock_point(
                    &sub_lay,
                    ctrl.subview_back.x + ctrl.subview_back.width * 0.5,
                    ctrl.subview_back.y + ctrl.subview_back.height * 0.5
                ),
                DockHitTarget::CcSubViewBack
            );
        }
    }
}

#[test]
fn app_mixer_rows_have_strictly_identical_slider_column_alignment() {
    let rc_lay = expanded_layout_for(
        DockExpandMode::RightControls,
        ControlCenterSubView::Main,
        3,
        BarPosition::Bottom,
    );
    let ctrl = rc_lay
        .right_controls_panel
        .as_ref()
        .expect("right controls");
    assert_eq!(ctrl.mixer_rows.len(), 3);
    let first_x = ctrl.mixer_rows[0].slider_track.x;
    let first_w = ctrl.mixer_rows[0].slider_track.width;
    let first_name_w = ctrl.mixer_rows[0].name_rect.width;
    let first_pct_x = ctrl.mixer_rows[0].pct_rect.x;
    assert!(first_w >= 80.0);
    for row in &ctrl.mixer_rows {
        assert!((row.slider_track.x - first_x).abs() < 0.001);
        assert!((row.slider_track.width - first_w).abs() < 0.001);
        assert!((row.name_rect.width - first_name_w).abs() < 0.001);
        assert!((row.pct_rect.x - first_pct_x).abs() < 0.001);
        assert!((row.slider_track.height - 5.0).abs() < 0.001);
    }
}

#[test]
fn control_center_power_buttons_never_truncate_labels() {
    let rc_lay = expanded_layout_for(
        DockExpandMode::RightControls,
        ControlCenterSubView::Main,
        2,
        BarPosition::Bottom,
    );
    let ctrl = rc_lay
        .right_controls_panel
        .as_ref()
        .expect("right controls");
    assert!(ctrl.power_lock.width >= 64.0);
    assert!(ctrl.power_sleep.width >= 68.0);
    assert!(ctrl.power_restart.width >= 80.0);
    assert!(ctrl.power_shutdown.width >= 90.0);
    assert!(ctrl.power_shutdown.right() <= ctrl.bounds.right() - 13.5);
}

#[test]
fn pill_expand_displaces_all_six_slots_in_both_top_and_bottom() {
    let morph = resting_morph(false);
    let gap = dock_island_gap(ShellSizePreset::Default);

    for pos in [BarPosition::Top, BarPosition::Bottom] {
        let pill_idle = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            pos,
            6,
            None,
            false,
            180.0,
            None,
            DockExpandMode::None,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            false,
            morph,
            0.0,
        );
        let pill_exp = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            pos,
            6,
            None,
            false,
            420.0,
            None,
            DockExpandMode::None,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            false,
            morph,
            0.0,
        );
        assert!(pill_exp.left_stats_island.x < pill_idle.left_stats_island.x - 100.0);
        assert!(pill_exp.left_weather_island.x < pill_idle.left_weather_island.x - 100.0);
        assert!(pill_exp.center_island.x > pill_idle.center_island.x + 100.0);
        assert!(pill_exp.right_controls_island.x > pill_idle.right_controls_island.x + 100.0);
        assert!(pill_exp.right_settings_island.x > pill_idle.right_settings_island.x + 100.0);
        assert!(
            ((pill_exp.left_weather_island.x - pill_exp.left_stats_island.right()) - gap).abs()
                < 0.5
        );
        assert!(((pill_exp.pill_slot.x - pill_exp.left_weather_island.right()) - gap).abs() < 0.5);
        assert!(((pill_exp.center_island.x - pill_exp.pill_slot.right()) - gap).abs() < 0.5);
        assert!(
            ((pill_exp.right_controls_island.x - pill_exp.center_island.right()) - gap).abs() < 0.5
        );
        assert!(
            ((pill_exp.right_settings_island.x - pill_exp.right_controls_island.right()) - gap)
                .abs()
                < 0.5
        );
    }
}

#[test]
fn unified_center_island_expands_vertically_for_winsearch_and_alttab_without_overlap() {
    let gap = dock_island_gap(ShellSizePreset::Default);
    let base_morph = resting_morph(false);

    // Both WinSearch and AltTab expand vertically: downward on Top, upward on Bottom.
    for (mode, alttab_w, min_body_h) in [
        (CenterDockExpandMode::WinSearch, 0.0_f32, 400.0_f32),
        (CenterDockExpandMode::AltTab, 540.0_f32, 180.0_f32),
    ] {
        for pos in [BarPosition::Top, BarPosition::Bottom] {
            let (cw, ch, cr) = center_dock_target_metrics(
                mode,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                5,
                None,
                alttab_w,
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
            );
            let mut morph = base_morph;
            morph.center_expand = 1.0;
            morph.center_width = cw;
            morph.center_height = ch;
            morph.center_radius = cr;

            let lay = compute_dock_layout(
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                5,
                None,
                false,
                188.0,
                None,
                DockExpandMode::None,
                mode,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                morph,
                0.0,
            );

            assert!(
                lay.center_island.height > lay.row_height + min_body_h,
                "{mode:?} ({pos:?}) must expand vertically, got height {}",
                lay.center_island.height
            );
            let body = lay.center_body_rect.expect("embedded body rect");
            assert!(body.x >= lay.center_island.x);
            assert!(body.right() <= lay.center_island.right());
            assert!(body.y >= lay.center_island.y);
            assert!(body.bottom() <= lay.center_island.bottom());

            let (dx1, dy1, dx2, dy2) = lay
                .center_divider_line
                .expect("horizontal hairline divider");
            assert!(
                    (dy1 - dy2).abs() < 0.01 && dx2 > dx1 + 20.0,
                    "{mode:?} ({pos:?}) divider must be horizontal, got ({dx1}, {dy1}) -> ({dx2}, {dy2})"
                );

            if pos == BarPosition::Top {
                assert!((lay.center_island.y - lay.row_y).abs() < 0.5);
                assert!(body.y >= lay.row_y + lay.row_height);
                for slot in &lay.app_slots {
                    assert!(slot.bottom() <= body.y);
                }
            } else {
                assert!((lay.center_island.bottom() - (lay.row_y + lay.row_height)).abs() < 0.5);
                assert!(body.bottom() <= lay.row_y);
                for slot in &lay.app_slots {
                    assert!(slot.y >= body.bottom());
                }
            }

            // Pinned apps & WinSearch button remain live and non-overlapping with body.
            assert_eq!(lay.app_slots.len(), 5);
            assert_eq!(
                hit_test_dock_point(&lay, lay.win_search_btn.x + 8.0, lay.win_search_btn.y + 8.0),
                DockHitTarget::WinSearchButton
            );
            assert!(((lay.center_island.x - lay.pill_slot.right()) - gap).abs() < 0.5);
            assert!(((lay.right_controls_island.x - lay.center_island.right()) - gap).abs() < 0.5);
            assert!(lay.right_settings_island.right() <= 1920.0 - 7.5);
        }
    }

    // AltTab target width scales with requested deck width, clamped to [rest_w, max_w].
    let (w_small, _, _) = center_dock_target_metrics(
        CenterDockExpandMode::AltTab,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        3,
        None,
        358.0,
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    );
    let (w_large, _, _) = center_dock_target_metrics(
        CenterDockExpandMode::AltTab,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        3,
        None,
        888.0,
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    );
    assert!(w_large > w_small + 300.0);
}

#[test]
fn left_weather_panel_calendar_controls_have_non_overlapping_bounds_and_hit_targets() {
    let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
        DockExpandMode::LeftWeather,
        ControlCenterSubView::Main,
        0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        false,
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    );
    let lay = compute_dock_layout(
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        BarPosition::Bottom,
        5,
        None,
        false,
        188.0,
        None,
        DockExpandMode::LeftWeather,
        CenterDockExpandMode::None,
        ControlCenterSubView::Main,
        PendingPowerConfirm::None,
        0,
        0,
        true,
        IslandMorphState {
            left_stats_width: sw,
            left_stats_height: sh,
            left_stats_radius: sr,
            left_weather_expand: 1.0,
            left_weather_width: ww,
            left_weather_height: wh,
            left_weather_radius: wr,
            right_controls_width: rw,
            right_controls_height: rh,
            right_controls_radius: rr,
            ..Default::default()
        },
        0.0,
    );
    let wx = lay.left_weather_panel.as_ref().expect("left weather");
    let today_btn = wx.calendar_today_btn.expect("today button visible");
    assert_eq!(wx.calendar_day_rects.len(), 42);
    assert!(wx.calendar_month_label.right() < today_btn.x);
    assert!(today_btn.right() < wx.calendar_prev_btn.x);
    assert!(wx.calendar_prev_btn.right() < wx.calendar_next_btn.x);
    assert!(wx.calendar_next_btn.right() <= wx.bounds.right() - 13.5);
    assert!(wx.detail_rect.bottom() < wx.calendar_divider_y);
    assert!(wx.calendar_divider_y < wx.calendar_today_header.y);

    assert_eq!(
        hit_test_dock_point(
            &lay,
            wx.calendar_prev_btn.x + wx.calendar_prev_btn.width * 0.5,
            wx.calendar_prev_btn.y + wx.calendar_prev_btn.height * 0.5
        ),
        DockHitTarget::CalendarPrevMonth
    );
    assert_eq!(
        hit_test_dock_point(
            &lay,
            wx.calendar_next_btn.x + wx.calendar_next_btn.width * 0.5,
            wx.calendar_next_btn.y + wx.calendar_next_btn.height * 0.5
        ),
        DockHitTarget::CalendarNextMonth
    );
    assert_eq!(
        hit_test_dock_point(
            &lay,
            today_btn.x + today_btn.width * 0.5,
            today_btn.y + today_btn.height * 0.5
        ),
        DockHitTarget::CalendarToday
    );
    assert_eq!(
        hit_test_dock_point(
            &lay,
            wx.calendar_day_rects[10].x + 8.0,
            wx.calendar_day_rects[10].y + 8.0
        ),
        DockHitTarget::CalendarDay(10)
    );
}

#[test]
fn idle_auto_hide_region_includes_edge_strip_and_fullscreen_returns_empty() {
    let morph = resting_morph(false);
    for pos in [BarPosition::Top, BarPosition::Bottom] {
        let lay = compute_dock_layout(
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            pos,
            5,
            None,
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
            morph,
            0.0,
        );
        // Idle hidden outside fullscreen exposes the full-width edge reveal strip while keeping the visual indicator centered.
        let idle_rects =
            compute_dock_region_rects(&lay, ShellShapeProfile::Pill, false, true, false, 1.0);
        assert_eq!(idle_rects.len(), 1);
        assert_eq!(lay.idle_reveal_strip.x, 0.0);
        assert!((lay.idle_reveal_strip.width - 1920.0).abs() < 0.5);
        let ind_cx = (lay.idle_indicator_rect.x + lay.idle_indicator_rect.width * 0.5) as i32;
        let ind_cy = (lay.idle_indicator_rect.y + lay.idle_indicator_rect.height * 0.5) as i32;
        assert!(idle_rects[0].contains_px(ind_cx, ind_cy));
        assert!(idle_rects[0].contains_px(20, ind_cy));
        assert!(idle_rects[0].contains_px(1900, ind_cy));

        // Fullscreen hidden always returns empty (zero edge indicator).
        let fs_rects =
            compute_dock_region_rects(&lay, ShellShapeProfile::Pill, true, true, false, 1.0);
        assert!(fs_rects.is_empty());
    }
}

#[test]
fn right_settings_in_place_morph_clamps_to_screen_and_updates_hrgn() {
    for pos in [BarPosition::Top, BarPosition::Bottom] {
        for canvas_w in [1920.0_f32, 1280.0_f32] {
            let (sw, sh, sr) = right_settings_target_metrics(
                DockExpandMode::RightSettings,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                canvas_w,
                BOTTOM_DOCK_CANVAS_HEIGHT,
            );
            assert!((sw - RIGHT_SETTINGS_EXPAND_WIDTH).abs() < 0.5);
            assert!((sh - RIGHT_SETTINGS_EXPAND_HEIGHT).abs() < 0.5);

            let mut morph = resting_morph(false);
            morph.right_settings_expand = 1.0;
            morph.right_settings_width = sw;
            morph.right_settings_height = sh;
            morph.right_settings_radius = sr;

            let lay = compute_dock_layout(
                canvas_w,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                5,
                None,
                false,
                188.0,
                None,
                DockExpandMode::RightSettings,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                morph,
                0.0,
            );

            assert!(lay.right_settings_island.x >= 8.0);
            assert!(lay.right_settings_island.right() <= canvas_w - 7.5);
            if pos == BarPosition::Top {
                assert!((lay.right_settings_island.y - lay.row_y).abs() < 0.5);
                assert!(lay.right_settings_island.bottom() <= BOTTOM_DOCK_CANVAS_HEIGHT);
            } else {
                assert!(
                    (lay.right_settings_island.bottom() - (lay.row_y + lay.row_height)).abs() < 0.5
                );
                assert!(lay.right_settings_island.y >= 4.0);
            }
            assert_eq!(
                lay.active_expanded_rect(DockExpandMode::RightSettings),
                Some(lay.right_settings_island)
            );

            let rects =
                compute_dock_region_rects(&lay, ShellShapeProfile::Pill, false, false, false, 1.0);
            assert_eq!(rects.len(), 5);
            let cx = (lay.right_settings_island.x + lay.right_settings_island.width * 0.5) as i32;
            let cy = (lay.right_settings_island.y + lay.right_settings_island.height * 0.5) as i32;
            assert!(rects.iter().any(|r| r.contains_px(cx, cy)));
        }
    }
}

#[test]
fn right_controls_audio_output_chip_and_subview_bounds_and_hit_testing() {
    let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
        DockExpandMode::RightControls,
        ControlCenterSubView::Main,
        2,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        false,
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    );
    let main_lay = compute_dock_layout(
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        BarPosition::Bottom,
        5,
        None,
        false,
        188.0,
        None,
        DockExpandMode::RightControls,
        CenterDockExpandMode::None,
        ControlCenterSubView::Main,
        PendingPowerConfirm::None,
        2,
        0,
        false,
        IslandMorphState {
            left_stats_width: sw,
            left_stats_height: sh,
            left_stats_radius: sr,
            left_weather_width: ww,
            left_weather_height: wh,
            left_weather_radius: wr,
            right_controls_expand: 1.0,
            right_controls_width: rw,
            right_controls_height: rh,
            right_controls_radius: rr,
            ..Default::default()
        },
        0.0,
    );
    let ctrl = main_lay
        .right_controls_panel
        .as_ref()
        .expect("right controls main");
    assert!(ctrl.vol_output_chip.width >= 90.0);
    assert!(ctrl.vol_label.right() <= ctrl.vol_output_chip.x);
    assert!(ctrl.vol_output_chip.right() <= ctrl.vol_value.x);
    assert!(ctrl.vol_output_chip.bottom() <= ctrl.vol_slider_track.y);
    assert_eq!(
        hit_test_dock_point(
            &main_lay,
            ctrl.vol_output_chip.x + ctrl.vol_output_chip.width * 0.5,
            ctrl.vol_output_chip.y + ctrl.vol_output_chip.height * 0.5
        ),
        DockHitTarget::CcAudioOutputChip
    );

    let ((sw2, sh2, sr2), (ww2, wh2, wr2), (rw2, rh2, rr2)) = dock_target_island_metrics(
        DockExpandMode::RightControls,
        ControlCenterSubView::AudioOutputs,
        0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        false,
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    );
    let sub_lay = compute_dock_layout(
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        BarPosition::Bottom,
        5,
        None,
        false,
        188.0,
        None,
        DockExpandMode::RightControls,
        CenterDockExpandMode::None,
        ControlCenterSubView::AudioOutputs,
        PendingPowerConfirm::None,
        0,
        3,
        false,
        IslandMorphState {
            left_stats_width: sw2,
            left_stats_height: sh2,
            left_stats_radius: sr2,
            left_weather_width: ww2,
            left_weather_height: wh2,
            left_weather_radius: wr2,
            right_controls_expand: 1.0,
            right_controls_width: rw2,
            right_controls_height: rh2,
            right_controls_radius: rr2,
            ..Default::default()
        },
        0.0,
    );
    let sub = sub_lay
        .right_controls_panel
        .as_ref()
        .expect("right controls audio outputs subview");
    assert_eq!(sub.subview, ControlCenterSubView::AudioOutputs);
    assert_eq!(sub.subview_rows.len(), 3);
    assert_eq!(
        hit_test_dock_point(
            &sub_lay,
            sub.subview_rows[1].x + 20.0,
            sub.subview_rows[1].y + 12.0
        ),
        DockHitTarget::CcSubViewRow(1)
    );
}

#[test]
fn left_system_task_manager_button_bounds_non_overlap_and_hit_testing() {
    let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
        DockExpandMode::LeftSystem,
        ControlCenterSubView::Main,
        0,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        false,
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    );
    let lay = compute_dock_layout(
        1920.0,
        BOTTOM_DOCK_CANVAS_HEIGHT,
        ShellSizePreset::Default,
        100,
        ShellShapeProfile::Pill,
        BarPosition::Bottom,
        5,
        None,
        false,
        188.0,
        None,
        DockExpandMode::LeftSystem,
        CenterDockExpandMode::None,
        ControlCenterSubView::Main,
        PendingPowerConfirm::None,
        0,
        0,
        false,
        IslandMorphState {
            left_stats_expand: 1.0,
            left_stats_width: sw,
            left_stats_height: sh,
            left_stats_radius: sr,
            left_weather_width: ww,
            left_weather_height: wh,
            left_weather_radius: wr,
            right_controls_width: rw,
            right_controls_height: rh,
            right_controls_radius: rr,
            ..Default::default()
        },
        0.0,
    );
    let sys = lay.left_system_panel.as_ref().expect("left system panel");
    assert!(sys.task_manager_btn.width >= 88.0);
    assert!(sys.task_manager_btn.height >= 16.0);
    assert!(sys.proc_header.right() <= sys.task_manager_btn.x);
    assert!(sys.task_manager_btn.right() <= sys.bounds.right() - 13.5);
    assert!(sys.task_manager_btn.bottom() <= sys.proc_rows[0].y + 0.5);
    assert!(sys.bounds.bottom() - sys.caffeine_btn.bottom() <= 16.0);
    assert_eq!(
        hit_test_dock_point(
            &lay,
            sys.task_manager_btn.x + sys.task_manager_btn.width * 0.5,
            sys.task_manager_btn.y + sys.task_manager_btn.height * 0.5
        ),
        DockHitTarget::LeftSystemTaskManagerButton
    );
}

#[test]
fn center_pinned_apps_strip_centers_symmetrically_across_resting_and_expanded_modes() {
    let base_morph = resting_morph(false);

    for pos in [BarPosition::Top, BarPosition::Bottom] {
        // Resting (center_expand == 0.0): strip fills capsule without clipping.
        let rest_lay = compute_dock_layout(
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            pos,
            5,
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
            base_morph,
            0.0,
        );
        assert_eq!(rest_lay.app_slots.len(), 5);
        let rest_last = rest_lay.app_slots.last().expect("resting slots");
        assert!(rest_lay.win_search_btn.x >= rest_lay.center_island.x + 9.5);
        assert!(rest_last.right() <= rest_lay.center_island.right() - 9.5);
        assert!(
            ((rest_lay.win_search_btn.x - rest_lay.center_island.x)
                - (rest_lay.center_island.right() - rest_last.right()))
            .abs()
                <= 1.0
        );

        // Expanded WinSearch & Alt+Tab (center_expand == 1.0): symmetric left/right margins <= 1.0 DIP.
        for (mode, alttab_w) in [
            (CenterDockExpandMode::WinSearch, 0.0_f32),
            (CenterDockExpandMode::AltTab, 540.0_f32),
        ] {
            let (cw, ch, cr) = center_dock_target_metrics(
                mode,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                5,
                Some(3),
                alttab_w,
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
            );
            let mut morph = base_morph;
            morph.center_expand = 1.0;
            morph.center_width = cw;
            morph.center_height = ch;
            morph.center_radius = cr;

            let lay = compute_dock_layout(
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                5,
                Some(3),
                false,
                188.0,
                None,
                DockExpandMode::None,
                mode,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                morph,
                0.0,
            );

            assert_eq!(lay.app_slots.len(), 5);
            let last_slot = lay.app_slots.last().expect("expanded slots");
            let left_margin = lay.win_search_btn.x - lay.center_island.x;
            let right_margin = lay.center_island.right() - last_slot.right();
            assert!(
                    (left_margin - right_margin).abs() <= 1.0,
                    "{mode:?} ({pos:?}) asymmetric strip margins: left={left_margin:.2}, right={right_margin:.2}"
                );
            assert!((lay.win_search_divider_x - (lay.win_search_btn.right() + 4.5)).abs() < 0.01);

            // Hit-test accuracy at the new centered coordinates.
            assert_eq!(
                hit_test_dock_point(
                    &lay,
                    lay.win_search_btn.x + lay.win_search_btn.width * 0.5,
                    lay.win_search_btn.y + lay.win_search_btn.height * 0.5
                ),
                DockHitTarget::WinSearchButton
            );
            for (idx, slot) in lay.app_slots.iter().enumerate() {
                assert_eq!(
                    hit_test_dock_point(
                        &lay,
                        slot.x + slot.width * 0.5,
                        slot.y + slot.height * 0.5
                    ),
                    DockHitTarget::AppSlot(idx)
                );
            }
        }
    }
}

#[test]
fn dock_tooltip_dwell_transitions_and_auto_dismiss_when_blocked() {
    let mut tt = DockTooltipState::default();
    assert_eq!(tt.visible_target(), None);

    // Hovering an informative target arms the 350ms dwell timer.
    assert_eq!(
        tt.on_hover_changed(DockHitTarget::LeftCaffeineHit, false),
        DockTooltipTimerAction::Arm(DOCK_TOOLTIP_DWELL_MS)
    );
    assert_eq!(tt.visible_target(), None);

    // Firing the timer reveals the tooltip for that target.
    assert!(tt.on_timer_fired(false));
    assert_eq!(tt.visible_target(), Some(DockHitTarget::LeftCaffeineHit));
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::LeftCaffeineHit, true),
        Some("Caffeine: On")
    );
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::LeftCaffeineHit, false),
        Some("Caffeine: Off")
    );
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::WinSearchButton, false),
        Some("Search Apps (Win)")
    );
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::OpenSettings, false),
        Some("Settings")
    );
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::LeftCpuRamHit, false),
        Some("System Monitor")
    );
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::RightVolumeHit, false),
        Some("Scroll to adjust volume")
    );
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::RightBrightnessHit, false),
        Some("Scroll to adjust brightness")
    );
    assert_eq!(
        resting_bar_tooltip_label(DockHitTarget::RightStatusHit, false),
        Some("Control Center")
    );

    // When an overlay/flyout opens (blocked = true), tooltip auto-dismisses.
    assert_eq!(
        tt.on_hover_changed(DockHitTarget::LeftCaffeineHit, true),
        DockTooltipTimerAction::Cancel
    );
    assert_eq!(tt.visible_target(), None);

    // Timer firing while blocked never shows tooltip.
    assert_eq!(
        tt.on_hover_changed(DockHitTarget::WinSearchButton, false),
        DockTooltipTimerAction::Arm(DOCK_TOOLTIP_DWELL_MS)
    );
    assert!(!tt.on_timer_fired(true));
    assert_eq!(tt.visible_target(), None);

    // Moving to Outside cancels dwell and clears visibility.
    assert_eq!(
        tt.on_hover_changed(DockHitTarget::RightVolumeHit, false),
        DockTooltipTimerAction::Arm(DOCK_TOOLTIP_DWELL_MS)
    );
    assert!(tt.on_timer_fired(false));
    assert_eq!(
        tt.on_hover_changed(DockHitTarget::Outside, false),
        DockTooltipTimerAction::Cancel
    );
    assert_eq!(tt.visible_target(), None);
}

#[test]
fn dock_tooltip_rect_clamps_horizontally_and_anchors_inside_screen() {
    let canvas_w = 1280.0_f32;
    let canvas_h = BOTTOM_DOCK_CANVAS_HEIGHT;

    // Top bar near left edge: tooltip sits below target and clamps >= 8.0.
    let left_edge_target = RectF {
        x: 2.0,
        y: 6.0,
        width: 26.0,
        height: 36.0,
    };
    let top_left = compute_dock_tooltip_rect(
        left_edge_target,
        "Scroll to adjust brightness",
        BarPosition::Top,
        canvas_w,
        canvas_h,
    );
    assert!(top_left.x >= 8.0, "left clamp failed: {}", top_left.x);
    assert!(
        top_left.y >= left_edge_target.bottom() + 4.0,
        "Top bar tooltip must sit below capsule: y={}",
        top_left.y
    );

    // Bottom bar near right edge: tooltip sits above target and clamps <= canvas_w - 8.0.
    let right_edge_target = RectF {
        x: canvas_w - 28.0,
        y: canvas_h - 44.0,
        width: 24.0,
        height: 38.0,
    };
    let bot_right = compute_dock_tooltip_rect(
        right_edge_target,
        "Scroll to adjust brightness",
        BarPosition::Bottom,
        canvas_w,
        canvas_h,
    );
    assert!(
        bot_right.right() <= canvas_w - 8.0 + 0.01,
        "right clamp failed: right={} canvas_w={}",
        bot_right.right(),
        canvas_w
    );
    assert!(
        bot_right.bottom() <= right_edge_target.y - 4.0,
        "Bottom bar tooltip must sit above capsule: bottom={} target_y={}",
        bot_right.bottom(),
        right_edge_target.y
    );
}

#[test]
fn resting_bar_numeric_boxes_fit_100_percent_without_clipping() {
    for preset in [
        ShellSizePreset::Compact,
        ShellSizePreset::Default,
        ShellSizePreset::Large,
    ] {
        for scale in [75u16, 100, 115] {
            let lay = compute_dock_layout(
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                preset,
                scale,
                ShellShapeProfile::Pill,
                BarPosition::Bottom,
                4,
                None,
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
                IslandMorphState::default(),
                0.0,
            );
            // CPU/RAM value slot = width - 25.0 >= 34.0 DIP (fits "100%" in 11.5pt tabular SemiBold).
            assert!(lay.cpu_rect.width - 25.0 >= 34.0);
            assert!(lay.ram_rect.width - 25.0 >= 34.0);
            // Volume & Brightness value slots >= 35.0 DIP (fits "100%" / "Mute").
            assert!(lay.volume_btn.width - 23.0 >= 35.0);
            assert!(lay.brightness_btn.width - 22.0 >= 35.0);
        }
    }
}
