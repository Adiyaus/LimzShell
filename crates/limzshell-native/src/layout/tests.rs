use super::*;
use crate::dock_state::{BarPosition, BOTTOM_DOCK_FLOATING_MARGIN_Y};
use crate::state_machine::{
    get_top_pill_size_metrics, ActiveTab, TopPillMode, TOP_PILL_CANVAS_HEIGHT,
};
use limzshell_core::models::ShellSizePreset;

use crate::state_machine::TOP_PILL_CANVAS_WIDTH;

#[test]
fn morph_pill_rect_locks_top_at_top_bar_and_locks_bottom_at_bottom_bar() {
    let top_idle = compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 188.0, 38.0, BarPosition::Top);
    let top_exp = compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 454.0, 244.0, BarPosition::Top);
    assert_eq!(top_idle.y, BOTTOM_DOCK_FLOATING_MARGIN_Y);
    assert_eq!(top_exp.y, BOTTOM_DOCK_FLOATING_MARGIN_Y);
    assert!(top_exp.bottom() > top_idle.bottom());
    assert!(top_exp.bottom() + 6.0 <= TOP_PILL_CANVAS_HEIGHT);

    let bot_idle = compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 188.0, 38.0, BarPosition::Bottom);
    let bot_exp = compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 454.0, 256.0, BarPosition::Bottom);
    assert_eq!(
        bot_idle.bottom(),
        TOP_PILL_CANVAS_HEIGHT - BOTTOM_DOCK_FLOATING_MARGIN_Y
    );
    assert_eq!(
        bot_exp.bottom(),
        TOP_PILL_CANVAS_HEIGHT - BOTTOM_DOCK_FLOATING_MARGIN_Y
    );
    assert!(bot_exp.y < bot_idle.y);
    assert!(bot_exp.y >= 2.0);
    assert!(bot_exp.bottom() + 6.0 <= TOP_PILL_CANVAS_HEIGHT);
}

#[test]
fn expanded_layout_fits_all_five_tabs_without_clipping_in_top_and_bottom() {
    for (width, pos) in [
        (432.0, BarPosition::Top),
        (454.0, BarPosition::Bottom),
        (466.0, BarPosition::Bottom),
    ] {
        for active in ActiveTab::ALL {
            let layout = compute_expanded_layout(
                TOP_PILL_CANVAS_WIDTH,
                width,
                244.0,
                pos,
                active,
                3,
                3,
                &[(true, true), (true, false), (false, false)],
            )
            .unwrap();

            let tabs = [
                layout.tab_media,
                layout.tab_pomodoro,
                layout.tab_stash,
                layout.tab_battery,
                layout.tab_notifications,
                layout.close_btn,
            ];
            for rect in tabs {
                assert!(rect.width > 0.0 && rect.height > 0.0);
                assert!(rect.x >= layout.pill.x - 0.5);
                assert!(rect.right() <= layout.pill.right() + 0.5);
                assert!(rect.y >= layout.pill.y - 0.5);
                assert!(rect.bottom() <= layout.pill.bottom() + 0.5);
            }
            for pair in tabs.windows(2) {
                assert!(pair[0].right() <= pair[1].x + 0.01);
            }
            assert_eq!(layout.notifications.rows.len(), 3);
            assert_eq!(layout.stash.rows.len(), 3);
        }
    }
}

#[test]
fn hit_test_resolves_notifications_stash_and_incoming_banner_actions() {
    for pos in [BarPosition::Top, BarPosition::Bottom] {
        let expanded = compute_expanded_layout(
            TOP_PILL_CANVAS_WIDTH,
            454.0,
            244.0,
            pos,
            ActiveTab::Stash,
            2,
            2,
            &[(true, true), (false, false)],
        )
        .unwrap();
        let center = |r: RectF| (r.x + r.width * 0.5, r.y + r.height * 0.5);

        let (zx, zy) = center(expanded.stash.rows[0].zip_btn);
        assert_eq!(
            hit_test_point(
                zx,
                zy,
                expanded.pill,
                TopPillMode::ManualExpanded {
                    pinned_manual: true
                },
                ActiveTab::Stash,
                Some(&expanded),
                None,
                None,
                None,
                0.0,
                0.0,
            ),
            HitTarget::StashRowZip(0)
        );

        let (px, py) = center(expanded.stash.rows[1].pin_btn);
        assert_eq!(
            hit_test_point(
                px,
                py,
                expanded.pill,
                TopPillMode::ManualExpanded {
                    pinned_manual: true
                },
                ActiveTab::Stash,
                Some(&expanded),
                None,
                None,
                None,
                0.0,
                0.0,
            ),
            HitTarget::StashRowPin(1)
        );

        let inc = compute_incoming_notif_layout(TOP_PILL_CANVAS_WIDTH, 384.0, 78.0, pos);
        let (dx, dy) = center(inc.dismiss_btn);
        assert_eq!(
            hit_test_point(
                dx,
                dy,
                inc.pill,
                TopPillMode::IncomingNotification,
                ActiveTab::Media,
                None,
                None,
                Some(&inc),
                None,
                0.0,
                0.0,
            ),
            HitTarget::IncomingNotifDismiss
        );
        let (bx, by) = center(inc.title);
        assert_eq!(
            hit_test_point(
                bx,
                by,
                inc.pill,
                TopPillMode::IncomingNotification,
                ActiveTab::Media,
                None,
                None,
                Some(&inc),
                None,
                0.0,
                0.0,
            ),
            HitTarget::IncomingNotifOpen
        );
    }
}

#[test]
fn continuous_scroll_hit_tests_scrolled_rows_and_clamps_bounds() {
    let flags = [
        (true, true),
        (true, false),
        (false, false),
        (false, false),
        (true, false),
    ];
    for pos in [BarPosition::Top, BarPosition::Bottom] {
        let expanded = compute_expanded_layout(
            TOP_PILL_CANVAS_WIDTH,
            454.0,
            244.0,
            pos,
            ActiveTab::Stash,
            0,
            5,
            &flags,
        )
        .unwrap();

        assert_eq!(expanded.notifications.rows.len(), 5);
        assert_eq!(expanded.stash.rows.len(), 5);

        let stride = expanded.stash.row_height + expanded.stash.row_gap;
        let max_scroll = max_list_scroll_y(
            5,
            expanded.stash.row_height,
            expanded.stash.row_gap,
            expanded.stash.list_rect.height,
        );
        assert!(max_scroll > stride);

        let visual_row0_center_x = expanded.stash.rows[0].title.x + 10.0;
        let visual_row0_center_y = expanded.stash.rows[0].row.y + expanded.stash.row_height * 0.5;
        assert_eq!(
            hit_test_point(
                visual_row0_center_x,
                visual_row0_center_y,
                expanded.pill,
                TopPillMode::ManualExpanded {
                    pinned_manual: true
                },
                ActiveTab::Stash,
                Some(&expanded),
                None,
                None,
                None,
                0.0,
                stride,
            ),
            HitTarget::StashRowCopy(1)
        );
    }
}

#[test]
fn adaptive_expanded_layout_fits_all_presets_and_keeps_single_row_compact() {
    use crate::state_machine::{
        compute_expanded_dimensions, get_top_pill_size_metrics, ExpandedContentContext,
    };

    for preset in [
        ShellSizePreset::Compact,
        ShellSizePreset::Default,
        ShellSizePreset::Large,
    ] {
        let m = get_top_pill_size_metrics(preset, 100);
        for pos in [BarPosition::Top, BarPosition::Bottom] {
            for ctx in [
                ExpandedContentContext {
                    active_tab: ActiveTab::Media,
                    has_media: false,
                    ..Default::default()
                },
                ExpandedContentContext {
                    active_tab: ActiveTab::Media,
                    has_media: true,
                    ..Default::default()
                },
                ExpandedContentContext {
                    active_tab: ActiveTab::Pomodoro,
                    ..Default::default()
                },
                ExpandedContentContext {
                    active_tab: ActiveTab::Stash,
                    stash_count: 1,
                    ..Default::default()
                },
                ExpandedContentContext {
                    active_tab: ActiveTab::Battery,
                    battery_count: 1,
                    ..Default::default()
                },
                ExpandedContentContext {
                    active_tab: ActiveTab::Notifications,
                    notif_count: 1,
                    ..Default::default()
                },
                ExpandedContentContext {
                    active_tab: ActiveTab::Notifications,
                    notif_count: 3,
                    ..Default::default()
                },
            ] {
                let (w, h) = compute_expanded_dimensions(m, ctx);
                let stash_flags = vec![(false, false); ctx.stash_count];
                let lay = compute_expanded_layout(
                    TOP_PILL_CANVAS_WIDTH,
                    w,
                    h,
                    pos,
                    ctx.active_tab,
                    ctx.battery_count,
                    ctx.notif_count,
                    &stash_flags,
                )
                .unwrap();
                assert!(lay.pill.y >= 2.0);
                assert!(lay.pill.bottom() <= TOP_PILL_CANVAS_HEIGHT - 2.0);
                match ctx.active_tab {
                    ActiveTab::Media => {
                        assert!(lay.media.play_pause_btn.bottom() <= lay.pill.bottom() - 4.0);
                        assert!(lay.media.art.bottom() <= lay.media.controls_divider.y + 0.5);
                    }
                    ActiveTab::Pomodoro => {
                        assert!(lay.pomodoro.toggle_btn.bottom() <= lay.pill.bottom() - 4.0);
                    }
                    ActiveTab::Stash if ctx.stash_count == 1 => {
                        assert!(lay.stash.row_height <= 48.0);
                        assert!(lay.stash.rows[0].row.bottom() <= lay.pill.bottom() - 4.0);
                    }
                    ActiveTab::Battery if ctx.battery_count == 1 => {
                        assert!(lay.battery.rows[0].row.height <= 46.0);
                        assert!(lay.battery.rows[0].row.bottom() <= lay.pill.bottom() - 4.0);
                    }
                    ActiveTab::Notifications if ctx.notif_count >= 1 => {
                        assert!(lay.notifications.row_height <= 48.0);
                        let last = lay.notifications.rows.last().unwrap();
                        assert!(last.row.bottom() <= lay.pill.bottom() - 4.0);
                    }
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn hit_test_tab_scroll_edge_zone_detects_left_right_center_and_outside() {
    for pill_w in [356.0_f32, 396.0, 432.0, 454.0, 466.0] {
        let pill = RectF {
            x: (TOP_PILL_CANVAS_WIDTH - pill_w) * 0.5,
            y: 8.0,
            width: pill_w,
            height: 200.0,
        };
        let edge_w = (pill.width * 0.18).clamp(48.0, 74.0);
        let mid_y = pill.y + pill.height * 0.5;

        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.x + 1.0, mid_y),
            Some(TabScrollEdgeZone::Left)
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.x + edge_w, mid_y),
            Some(TabScrollEdgeZone::Left)
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.x + edge_w + 1.0, mid_y),
            None
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.x + pill.width * 0.5, mid_y),
            None
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.right() - edge_w - 1.0, mid_y),
            None
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.right() - edge_w, mid_y),
            Some(TabScrollEdgeZone::Right)
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.right() - 1.0, mid_y),
            Some(TabScrollEdgeZone::Right)
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.x - 1.0, mid_y),
            None
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.right() + 1.0, mid_y),
            None
        );
        assert_eq!(
            hit_test_tab_scroll_edge_zone(pill, pill.x + 10.0, pill.y - 1.0),
            None
        );
    }
}

#[test]
fn idle_battery_icon_is_square_and_proportionally_spaced() {
    for preset in [
        ShellSizePreset::Compact,
        ShellSizePreset::Default,
        ShellSizePreset::Large,
    ] {
        for scale in [75_u16, 100, 115] {
            let m = get_top_pill_size_metrics(preset, scale);
            let w = compute_idle_width(false, false, true, false, preset, scale);
            let lay = compute_idle_layout(
                TOP_PILL_CANVAS_WIDTH,
                w,
                m.idle_height,
                false,
                false,
                true,
                false,
                BarPosition::Top,
            )
            .unwrap();
            let icon = lay.battery_icon.expect("battery icon");
            let label = lay.battery_label.expect("battery label");
            assert!(
                (icon.width - icon.height).abs() < 0.01,
                "battery_icon must be square, got {}x{}",
                icon.width,
                icon.height
            );
            assert!(
                (14.0..=16.0).contains(&icon.width),
                "battery_icon size out of range: {}",
                icon.width
            );
            let gap = label.x - icon.right();
            assert!(
                (4.0..=6.0).contains(&gap),
                "battery icon-to-label gap out of range: {gap}"
            );
        }
    }
}
