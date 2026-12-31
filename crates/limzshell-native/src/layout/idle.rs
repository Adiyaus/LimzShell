use limzshell_core::models::ShellSizePreset;
use taffy::prelude::*;

use crate::dock_state::{BarPosition, BOTTOM_DOCK_FLOATING_MARGIN_Y};
use crate::state_machine::{get_top_pill_size_metrics, ActiveTab, TOP_PILL_CANVAS_HEIGHT};

use super::tabs::{
    layout_battery_body, layout_media_body, layout_notifications_body, layout_pomodoro_body,
    layout_stash_body,
};
use super::types::{pct, px, ExpandedLayout, IdleLayout, RectF};

pub fn compute_idle_width(
    has_media: bool,
    show_pomodoro: bool,
    show_battery: bool,
    show_notif_indicator: bool,
    size_preset: ShellSizePreset,
    scale_percent: u16,
) -> f32 {
    let metrics = get_top_pill_size_metrics(size_preset, scale_percent);
    let max_w = metrics.max_idle_width;

    let pad_x = 13.0;
    let clock_w = 38.0;
    let art_dim = (metrics.idle_height - 14.0).clamp(16.0, 20.0);
    let media_w = if has_media {
        7.0 + 1.0 + 7.0 + art_dim + 5.0 + 12.0
    } else {
        0.0
    };
    let pomo_w = if show_pomodoro {
        15.0 + 6.0 + 5.0 + 38.0
    } else {
        0.0
    };
    let battery_w = if show_battery {
        7.0 + 1.0 + 7.0 + 15.0 + 5.0 + 35.0
    } else {
        0.0
    };
    let notif_w = if show_notif_indicator {
        6.0 + 10.0
    } else {
        0.0
    };

    let total = pad_x * 2.0 + clock_w + media_w + pomo_w + battery_w + notif_w;
    total.clamp(72.0, max_w).round()
}

pub fn compute_morph_pill_rect(
    canvas_width: f32,
    width: f32,
    height: f32,
    bar_position: BarPosition,
) -> RectF {
    let clamped_w = width.clamp(72.0, canvas_width);
    let x = ((canvas_width - clamped_w) * 0.5).max(0.0);
    let y = match bar_position {
        BarPosition::Top => BOTTOM_DOCK_FLOATING_MARGIN_Y,
        BarPosition::Bottom => {
            (TOP_PILL_CANVAS_HEIGHT - BOTTOM_DOCK_FLOATING_MARGIN_Y - height).max(2.0)
        }
    };
    RectF {
        x,
        y,
        width: clamped_w,
        height,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_idle_layout(
    canvas_width: f32,
    pill_width: f32,
    pill_height: f32,
    has_media: bool,
    show_pomodoro: bool,
    show_battery: bool,
    show_notif_indicator: bool,
    bar_position: BarPosition,
) -> Result<IdleLayout, String> {
    let pill = compute_morph_pill_rect(canvas_width, pill_width, pill_height, bar_position);
    let mut tree: TaffyTree<()> = TaffyTree::new();

    let mut leaf = |w: f32, h: f32, ml: f32| -> Result<NodeId, String> {
        tree.new_leaf(Style {
            size: Size {
                width: px(w),
                height: px(h),
            },
            margin: Rect {
                left: px(ml),
                right: px(0.0),
                top: px(0.0),
                bottom: px(0.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy idle leaf: {e}"))
    };

    let clock_node = leaf(38.0, 18.0, 0.0)?;
    let mut children = vec![clock_node];

    let media_nodes = if has_media {
        let sep = leaf(1.0, 13.0, 7.0)?;
        let art_dim = (pill_height - 14.0).clamp(16.0, 20.0);
        let art = leaf(art_dim, art_dim, 7.0)?;
        let status = leaf(12.0, 12.0, 5.0)?;
        children.extend_from_slice(&[sep, art, status]);
        Some((sep, art, status))
    } else {
        None
    };

    let sep_pomo_is_dot = has_media && show_pomodoro;
    let pomo_nodes = if show_pomodoro {
        let sep = if sep_pomo_is_dot {
            leaf(3.0, 3.0, 6.0)?
        } else {
            leaf(1.0, 13.0, 7.0)?
        };
        let dot_ml = if sep_pomo_is_dot { 6.0 } else { 7.0 };
        let dot = leaf(6.0, 6.0, dot_ml)?;
        let label = leaf(38.0, 18.0, 5.0)?;
        children.extend_from_slice(&[sep, dot, label]);
        Some((sep, dot, label))
    } else {
        None
    };

    let battery_nodes = if show_battery {
        let sep = leaf(1.0, 13.0, 7.0)?;
        let icon = leaf(15.0, 15.0, 7.0)?;
        let label = leaf(35.0, 16.0, 5.0)?;
        children.extend_from_slice(&[sep, icon, label]);
        Some((sep, icon, label))
    } else {
        None
    };

    let notif_node = if show_notif_indicator {
        let ind = leaf(10.0, 10.0, 6.0)?;
        children.push(ind);
        Some(ind)
    } else {
        None
    };

    let pad_x = 13.0;
    let root = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: Some(AlignItems::Center),
                justify_content: Some(JustifyContent::Center),
                size: Size {
                    width: px(pill.width),
                    height: px(pill.height),
                },
                padding: Rect {
                    left: px(pad_x),
                    right: px(pad_x),
                    top: px(0.0),
                    bottom: px(0.0),
                },
                ..Default::default()
            },
            &children,
        )
        .map_err(|e| format!("taffy idle root: {e}"))?;

    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(pill.width),
            height: AvailableSpace::Definite(pill.height),
        },
    )
    .map_err(|e| format!("taffy idle compute: {e}"))?;

    let rect_of = |node: NodeId| -> Result<RectF, String> {
        Ok(RectF::from_taffy(
            tree.layout(node)
                .map_err(|e| format!("taffy layout: {e}"))?,
            pill.x,
            pill.y,
        ))
    };

    let (sep_media, media_art, media_status_icon) = match media_nodes {
        Some((s, a, st)) => (Some(rect_of(s)?), Some(rect_of(a)?), Some(rect_of(st)?)),
        None => (None, None, None),
    };
    let (sep_pomo, pomo_dot, pomo_label) = match pomo_nodes {
        Some((s, d, l)) => (Some(rect_of(s)?), Some(rect_of(d)?), Some(rect_of(l)?)),
        None => (None, None, None),
    };
    let (sep_battery, battery_icon, battery_label) = match battery_nodes {
        Some((s, i, l)) => (Some(rect_of(s)?), Some(rect_of(i)?), Some(rect_of(l)?)),
        None => (None, None, None),
    };
    let notif_indicator = match notif_node {
        Some(n) => Some(rect_of(n)?),
        None => None,
    };

    Ok(IdleLayout {
        pill,
        clock: rect_of(clock_node)?,
        sep_media,
        media_art,
        media_status_icon,
        sep_pomo,
        sep_pomo_is_dot,
        pomo_dot,
        pomo_label,
        sep_battery,
        battery_icon,
        battery_label,
        notif_indicator,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn compute_expanded_layout(
    canvas_width: f32,
    pill_width: f32,
    pill_height: f32,
    bar_position: BarPosition,
    active_tab: ActiveTab,
    battery_count: usize,
    notif_visible_count: usize,
    stash_row_flags: &[(bool, bool)],
) -> Result<ExpandedLayout, String> {
    let pill = compute_morph_pill_rect(canvas_width, pill_width, pill_height, bar_position);
    let mut tree: TaffyTree<()> = TaffyTree::new();

    let dt_node = tree
        .new_leaf(Style {
            flex_grow: 1.0,
            min_size: Size {
                width: px(0.0),
                height: px(20.0),
            },
            size: Size {
                width: auto(),
                height: px(20.0),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy dt: {e}"))?;

    let tab_w = |tab: ActiveTab| -> f32 {
        if tab == active_tab {
            70.0
        } else {
            28.0
        }
    };

    let mut mk_tab = |w: f32| -> Result<NodeId, String> {
        tree.new_leaf(Style {
            size: Size {
                width: px(w),
                height: px(24.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy tab: {e}"))
    };

    let tab_m = mk_tab(tab_w(ActiveTab::Media))?;
    let tab_p = mk_tab(tab_w(ActiveTab::Pomodoro))?;
    let tab_s = mk_tab(tab_w(ActiveTab::Stash))?;
    let tab_b = mk_tab(tab_w(ActiveTab::Battery))?;
    let tab_n = mk_tab(tab_w(ActiveTab::Notifications))?;

    let close_btn = tree
        .new_leaf(Style {
            size: Size {
                width: px(24.0),
                height: px(24.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy close: {e}"))?;

    let header_row_node = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: Some(AlignItems::Center),
                size: Size {
                    width: pct(1.0),
                    height: px(24.0),
                },
                gap: Size {
                    width: px(3.0),
                    height: px(0.0),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            &[dt_node, tab_m, tab_p, tab_s, tab_b, tab_n, close_btn],
        )
        .map_err(|e| format!("taffy header: {e}"))?;

    let divider_node = tree
        .new_leaf(Style {
            size: Size {
                width: pct(1.0),
                height: px(1.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy div: {e}"))?;

    let body_node = tree
        .new_leaf(Style {
            flex_grow: 1.0,
            size: Size {
                width: pct(1.0),
                height: auto(),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy body: {e}"))?;

    let root = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                size: Size {
                    width: px(pill.width),
                    height: px(pill.height),
                },
                padding: Rect {
                    left: px(14.0),
                    right: px(14.0),
                    top: px(12.0),
                    bottom: px(12.0),
                },
                gap: Size {
                    width: px(0.0),
                    height: px(8.0),
                },
                ..Default::default()
            },
            &[header_row_node, divider_node, body_node],
        )
        .map_err(|e| format!("taffy root: {e}"))?;

    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(pill.width),
            height: AvailableSpace::Definite(pill.height),
        },
    )
    .map_err(|e| format!("taffy compute: {e}"))?;

    let header_row = RectF::from_taffy(
        tree.layout(header_row_node)
            .map_err(|e| format!("header layout: {e}"))?,
        pill.x,
        pill.y,
    );
    let header_divider = RectF::from_taffy(
        tree.layout(divider_node)
            .map_err(|e| format!("div layout: {e}"))?,
        pill.x,
        pill.y,
    );
    let body = RectF::from_taffy(
        tree.layout(body_node)
            .map_err(|e| format!("body layout: {e}"))?,
        pill.x,
        pill.y,
    );

    let media = layout_media_body(body)?;
    let pomodoro = layout_pomodoro_body(body)?;
    let stash = layout_stash_body(body, stash_row_flags);
    let battery = layout_battery_body(body, battery_count)?;
    let notifications = layout_notifications_body(body, notif_visible_count);

    Ok(ExpandedLayout {
        pill,
        header_row,
        header_date_time: RectF::from_taffy(
            tree.layout(dt_node)
                .map_err(|e| format!("dt layout: {e}"))?,
            header_row.x,
            header_row.y,
        ),
        tab_media: RectF::from_taffy(
            tree.layout(tab_m)
                .map_err(|e| format!("tab_m layout: {e}"))?,
            header_row.x,
            header_row.y,
        ),
        tab_pomodoro: RectF::from_taffy(
            tree.layout(tab_p)
                .map_err(|e| format!("tab_p layout: {e}"))?,
            header_row.x,
            header_row.y,
        ),
        tab_stash: RectF::from_taffy(
            tree.layout(tab_s)
                .map_err(|e| format!("tab_s layout: {e}"))?,
            header_row.x,
            header_row.y,
        ),
        tab_battery: RectF::from_taffy(
            tree.layout(tab_b)
                .map_err(|e| format!("tab_b layout: {e}"))?,
            header_row.x,
            header_row.y,
        ),
        tab_notifications: RectF::from_taffy(
            tree.layout(tab_n)
                .map_err(|e| format!("tab_n layout: {e}"))?,
            header_row.x,
            header_row.y,
        ),
        close_btn: RectF::from_taffy(
            tree.layout(close_btn)
                .map_err(|e| format!("close layout: {e}"))?,
            header_row.x,
            header_row.y,
        ),
        header_divider,
        media,
        pomodoro,
        stash,
        battery,
        notifications,
    })
}
