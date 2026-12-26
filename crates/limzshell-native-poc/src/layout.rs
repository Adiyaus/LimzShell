use taffy::prelude::*;

use crate::theme::{
    EXPANDED_HEIGHT, EXPANDED_WIDTH, IDLE_HEIGHT, IDLE_MAX_WIDTH, IDLE_MIN_WIDTH, PILL_TOP_INSET,
};

#[inline]
fn px<T: FromLength>(v: f32) -> T {
    length(v)
}

#[inline]
fn pct<T: FromPercent>(v: f32) -> T {
    percent(v)
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectF {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    fn from_taffy(layout: &Layout, offset_x: f32, offset_y: f32) -> Self {
        Self {
            x: offset_x + layout.location.x,
            y: offset_y + layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HitTarget {
    #[default]
    Outside,
    PillBody,
    Prev,
    PlayPause,
    Next,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IdleLayout {
    pub pill: RectF,
    pub clock: RectF,
    pub separator: RectF,
    pub media_dot: RectF,
    pub media_label: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ExpandedLayout {
    pub pill: RectF,
    pub header_time: RectF,
    pub source_badge: RectF,
    pub close_btn: RectF,
    pub divider: RectF,
    pub title: RectF,
    pub artist: RectF,
    pub progress_track: RectF,
    pub time_label: RectF,
    pub prev_btn: RectF,
    pub play_pause_btn: RectF,
    pub next_btn: RectF,
}

pub fn compute_idle_width(media_label: Option<&str>) -> f32 {
    let trimmed = media_label.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        return IDLE_MIN_WIDTH;
    }
    let char_count = trimmed.chars().count().min(48) as f32;
    let estimated = 112.0 + char_count * 6.8;
    estimated.clamp(IDLE_MIN_WIDTH, IDLE_MAX_WIDTH).round()
}

pub fn compute_morph_pill_rect(canvas_width: f32, width: f32, height: f32) -> RectF {
    let clamped_w = width.clamp(IDLE_MIN_WIDTH, canvas_width);
    let x = ((canvas_width - clamped_w) * 0.5).max(0.0);
    RectF {
        x,
        y: PILL_TOP_INSET,
        width: clamped_w,
        height,
    }
}

pub fn compute_idle_layout(canvas_width: f32, pill_width: f32) -> Result<IdleLayout, String> {
    let pill = compute_morph_pill_rect(canvas_width, pill_width, IDLE_HEIGHT);
    let mut tree: TaffyTree<()> = TaffyTree::new();

    let clock_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(42.0),
                height: px(18.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy clock leaf error: {e}"))?;

    let sep_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(1.0),
                height: px(14.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy separator leaf error: {e}"))?;

    let dot_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(6.0),
                height: px(6.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy dot leaf error: {e}"))?;

    let label_node = tree
        .new_leaf(Style {
            flex_grow: 1.0,
            min_size: Size {
                width: px(0.0),
                height: px(18.0),
            },
            size: Size {
                width: auto(),
                height: px(18.0),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy label leaf error: {e}"))?;

    let root = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: Some(AlignItems::Center),
                size: Size {
                    width: px(pill.width),
                    height: px(pill.height),
                },
                padding: Rect {
                    left: px(14.0),
                    right: px(14.0),
                    top: px(0.0),
                    bottom: px(0.0),
                },
                gap: Size {
                    width: px(8.0),
                    height: px(0.0),
                },
                ..Default::default()
            },
            &[clock_node, sep_node, dot_node, label_node],
        )
        .map_err(|e| format!("taffy idle root error: {e}"))?;

    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(pill.width),
            height: AvailableSpace::Definite(pill.height),
        },
    )
    .map_err(|e| format!("taffy idle compute error: {e}"))?;

    let clock = RectF::from_taffy(
        tree.layout(clock_node)
            .map_err(|e| format!("taffy clock layout error: {e}"))?,
        pill.x,
        pill.y,
    );
    let separator = RectF::from_taffy(
        tree.layout(sep_node)
            .map_err(|e| format!("taffy separator layout error: {e}"))?,
        pill.x,
        pill.y,
    );
    let media_dot = RectF::from_taffy(
        tree.layout(dot_node)
            .map_err(|e| format!("taffy dot layout error: {e}"))?,
        pill.x,
        pill.y,
    );
    let media_label = RectF::from_taffy(
        tree.layout(label_node)
            .map_err(|e| format!("taffy label layout error: {e}"))?,
        pill.x,
        pill.y,
    );

    Ok(IdleLayout {
        pill,
        clock,
        separator,
        media_dot,
        media_label,
    })
}

pub fn compute_expanded_layout(canvas_width: f32) -> Result<ExpandedLayout, String> {
    let pill = compute_morph_pill_rect(canvas_width, EXPANDED_WIDTH, EXPANDED_HEIGHT);
    let mut tree: TaffyTree<()> = TaffyTree::new();

    let header_time_node = tree
        .new_leaf(Style {
            flex_grow: 1.0,
            min_size: Size {
                width: px(0.0),
                height: px(18.0),
            },
            size: Size {
                width: auto(),
                height: px(18.0),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy header_time error: {e}"))?;

    let source_badge_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(90.0),
                height: px(18.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy source_badge error: {e}"))?;

    let close_btn_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(22.0),
                height: px(22.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy close_btn error: {e}"))?;

    let header_row = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: Some(AlignItems::Center),
                size: Size {
                    width: pct(1.0),
                    height: px(22.0),
                },
                gap: Size {
                    width: px(8.0),
                    height: px(0.0),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            &[header_time_node, source_badge_node, close_btn_node],
        )
        .map_err(|e| format!("taffy header_row error: {e}"))?;

    let divider_node = tree
        .new_leaf(Style {
            size: Size {
                width: pct(1.0),
                height: px(1.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy divider error: {e}"))?;

    let title_node = tree
        .new_leaf(Style {
            size: Size {
                width: pct(1.0),
                height: px(20.0),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy title error: {e}"))?;

    let artist_node = tree
        .new_leaf(Style {
            size: Size {
                width: pct(1.0),
                height: px(16.0),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy artist error: {e}"))?;

    let info_col = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                justify_content: Some(JustifyContent::Center),
                flex_grow: 1.0,
                size: Size {
                    width: pct(1.0),
                    height: auto(),
                },
                gap: Size {
                    width: px(0.0),
                    height: px(2.0),
                },
                ..Default::default()
            },
            &[title_node, artist_node],
        )
        .map_err(|e| format!("taffy info_col error: {e}"))?;

    let progress_track_node = tree
        .new_leaf(Style {
            size: Size {
                width: pct(1.0),
                height: px(4.0),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy progress_track error: {e}"))?;

    let time_label_node = tree
        .new_leaf(Style {
            size: Size {
                width: pct(1.0),
                height: px(14.0),
            },
            ..Default::default()
        })
        .map_err(|e| format!("taffy time_label error: {e}"))?;

    let progress_col = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                justify_content: Some(JustifyContent::Center),
                flex_grow: 1.0,
                min_size: Size {
                    width: px(0.0),
                    height: auto(),
                },
                gap: Size {
                    width: px(0.0),
                    height: px(5.0),
                },
                ..Default::default()
            },
            &[progress_track_node, time_label_node],
        )
        .map_err(|e| format!("taffy progress_col error: {e}"))?;

    let prev_btn_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(30.0),
                height: px(30.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy prev_btn error: {e}"))?;

    let play_pause_btn_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(34.0),
                height: px(34.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy play_pause_btn error: {e}"))?;

    let next_btn_node = tree
        .new_leaf(Style {
            size: Size {
                width: px(30.0),
                height: px(30.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy next_btn error: {e}"))?;

    let controls_row = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: Some(AlignItems::Center),
                gap: Size {
                    width: px(6.0),
                    height: px(0.0),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            &[prev_btn_node, play_pause_btn_node, next_btn_node],
        )
        .map_err(|e| format!("taffy controls_row error: {e}"))?;

    let footer_row = tree
        .new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: Some(AlignItems::Center),
                size: Size {
                    width: pct(1.0),
                    height: px(36.0),
                },
                gap: Size {
                    width: px(12.0),
                    height: px(0.0),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            &[progress_col, controls_row],
        )
        .map_err(|e| format!("taffy footer_row error: {e}"))?;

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
            &[header_row, divider_node, info_col, footer_row],
        )
        .map_err(|e| format!("taffy expanded root error: {e}"))?;

    tree.compute_layout(
        root,
        Size {
            width: AvailableSpace::Definite(pill.width),
            height: AvailableSpace::Definite(pill.height),
        },
    )
    .map_err(|e| format!("taffy expanded compute error: {e}"))?;

    let header_rect = RectF::from_taffy(
        tree.layout(header_row)
            .map_err(|e| format!("taffy header_row layout error: {e}"))?,
        pill.x,
        pill.y,
    );
    let info_rect = RectF::from_taffy(
        tree.layout(info_col)
            .map_err(|e| format!("taffy info_col layout error: {e}"))?,
        pill.x,
        pill.y,
    );
    let footer_rect = RectF::from_taffy(
        tree.layout(footer_row)
            .map_err(|e| format!("taffy footer_row layout error: {e}"))?,
        pill.x,
        pill.y,
    );
    let progress_rect = RectF::from_taffy(
        tree.layout(progress_col)
            .map_err(|e| format!("taffy progress_col layout error: {e}"))?,
        footer_rect.x,
        footer_rect.y,
    );
    let controls_rect = RectF::from_taffy(
        tree.layout(controls_row)
            .map_err(|e| format!("taffy controls_row layout error: {e}"))?,
        footer_rect.x,
        footer_rect.y,
    );

    Ok(ExpandedLayout {
        pill,
        header_time: RectF::from_taffy(
            tree.layout(header_time_node)
                .map_err(|e| format!("taffy header_time layout error: {e}"))?,
            header_rect.x,
            header_rect.y,
        ),
        source_badge: RectF::from_taffy(
            tree.layout(source_badge_node)
                .map_err(|e| format!("taffy source_badge layout error: {e}"))?,
            header_rect.x,
            header_rect.y,
        ),
        close_btn: RectF::from_taffy(
            tree.layout(close_btn_node)
                .map_err(|e| format!("taffy close_btn layout error: {e}"))?,
            header_rect.x,
            header_rect.y,
        ),
        divider: RectF::from_taffy(
            tree.layout(divider_node)
                .map_err(|e| format!("taffy divider layout error: {e}"))?,
            pill.x,
            pill.y,
        ),
        title: RectF::from_taffy(
            tree.layout(title_node)
                .map_err(|e| format!("taffy title layout error: {e}"))?,
            info_rect.x,
            info_rect.y,
        ),
        artist: RectF::from_taffy(
            tree.layout(artist_node)
                .map_err(|e| format!("taffy artist layout error: {e}"))?,
            info_rect.x,
            info_rect.y,
        ),
        progress_track: RectF::from_taffy(
            tree.layout(progress_track_node)
                .map_err(|e| format!("taffy progress_track layout error: {e}"))?,
            progress_rect.x,
            progress_rect.y,
        ),
        time_label: RectF::from_taffy(
            tree.layout(time_label_node)
                .map_err(|e| format!("taffy time_label layout error: {e}"))?,
            progress_rect.x,
            progress_rect.y,
        ),
        prev_btn: RectF::from_taffy(
            tree.layout(prev_btn_node)
                .map_err(|e| format!("taffy prev_btn layout error: {e}"))?,
            controls_rect.x,
            controls_rect.y,
        ),
        play_pause_btn: RectF::from_taffy(
            tree.layout(play_pause_btn_node)
                .map_err(|e| format!("taffy play_pause_btn layout error: {e}"))?,
            controls_rect.x,
            controls_rect.y,
        ),
        next_btn: RectF::from_taffy(
            tree.layout(next_btn_node)
                .map_err(|e| format!("taffy next_btn layout error: {e}"))?,
            controls_rect.x,
            controls_rect.y,
        ),
    })
}

pub fn hit_test_point(
    x: f32,
    y: f32,
    pill_rect: RectF,
    expanded: bool,
    expanded_layout: Option<&ExpandedLayout>,
) -> HitTarget {
    if !pill_rect.contains(x, y) {
        return HitTarget::Outside;
    }
    if expanded {
        if let Some(layout) = expanded_layout {
            if layout.close_btn.contains(x, y) {
                return HitTarget::Close;
            }
            if layout.prev_btn.contains(x, y) {
                return HitTarget::Prev;
            }
            if layout.play_pause_btn.contains(x, y) {
                return HitTarget::PlayPause;
            }
            if layout.next_btn.contains(x, y) {
                return HitTarget::Next;
            }
        }
    }
    HitTarget::PillBody
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{
        CANVAS_WIDTH, EXPANDED_HEIGHT, EXPANDED_WIDTH, IDLE_HEIGHT, IDLE_MAX_WIDTH, IDLE_MIN_WIDTH,
        PILL_TOP_INSET,
    };

    #[test]
    fn idle_width_clamps_between_min_and_max_for_empty_and_long_titles() {
        assert_eq!(compute_idle_width(None), IDLE_MIN_WIDTH);
        assert_eq!(compute_idle_width(Some("")), IDLE_MIN_WIDTH);

        let mid = compute_idle_width(Some("Midnight City"));
        assert!((IDLE_MIN_WIDTH..=IDLE_MAX_WIDTH).contains(&mid));

        let long = compute_idle_width(Some(
            "An Extremely Long Track Title With Many Unicode Characters - Symphony No. 9",
        ));
        assert_eq!(long, IDLE_MAX_WIDTH);
    }

    #[test]
    fn taffy_idle_layout_centers_pill_and_orders_children_left_to_right() {
        let layout = compute_idle_layout(CANVAS_WIDTH, 240.0).unwrap();
        assert_eq!(layout.pill.width, 240.0);
        assert_eq!(layout.pill.height, IDLE_HEIGHT);
        assert_eq!(layout.pill.x, (CANVAS_WIDTH - 240.0) * 0.5);
        assert_eq!(layout.pill.y, PILL_TOP_INSET);

        assert!(layout.clock.x >= layout.pill.x);
        assert!(layout.separator.x > layout.clock.right() - 0.5);
        assert!(layout.media_dot.x > layout.separator.x);
        assert!(layout.media_label.x > layout.media_dot.x);
        assert!(layout.media_label.right() <= layout.pill.right());
    }

    #[test]
    fn taffy_expanded_layout_places_controls_inside_420x148_pill() {
        let layout = compute_expanded_layout(CANVAS_WIDTH).unwrap();
        assert_eq!(layout.pill.width, EXPANDED_WIDTH);
        assert_eq!(layout.pill.height, EXPANDED_HEIGHT);
        assert_eq!(layout.pill.x, (CANVAS_WIDTH - EXPANDED_WIDTH) * 0.5);

        for rect in [
            layout.header_time,
            layout.close_btn,
            layout.title,
            layout.artist,
            layout.progress_track,
            layout.prev_btn,
            layout.play_pause_btn,
            layout.next_btn,
        ] {
            assert!(rect.width > 0.0 && rect.height > 0.0);
            assert!(rect.x >= layout.pill.x);
            assert!(rect.right() <= layout.pill.right() + 0.5);
            assert!(rect.y >= layout.pill.y);
            assert!(rect.bottom() <= layout.pill.bottom() + 0.5);
        }

        assert!(layout.prev_btn.x < layout.play_pause_btn.x);
        assert!(layout.play_pause_btn.x < layout.next_btn.x);
    }

    #[test]
    fn hit_test_distinguishes_outside_body_and_all_expanded_buttons() {
        let idle_rect = compute_morph_pill_rect(CANVAS_WIDTH, 220.0, IDLE_HEIGHT);
        assert_eq!(
            hit_test_point(2.0, 2.0, idle_rect, false, None),
            HitTarget::Outside
        );
        assert_eq!(
            hit_test_point(
                idle_rect.x + 10.0,
                idle_rect.y + 10.0,
                idle_rect,
                false,
                None
            ),
            HitTarget::PillBody
        );

        let expanded = compute_expanded_layout(CANVAS_WIDTH).unwrap();
        let center_of = |r: RectF| (r.x + r.width * 0.5, r.y + r.height * 0.5);

        let (px, py) = center_of(expanded.prev_btn);
        assert_eq!(
            hit_test_point(px, py, expanded.pill, true, Some(&expanded)),
            HitTarget::Prev
        );

        let (mx, my) = center_of(expanded.play_pause_btn);
        assert_eq!(
            hit_test_point(mx, my, expanded.pill, true, Some(&expanded)),
            HitTarget::PlayPause
        );

        let (nx, ny) = center_of(expanded.next_btn);
        assert_eq!(
            hit_test_point(nx, ny, expanded.pill, true, Some(&expanded)),
            HitTarget::Next
        );

        let (cx, cy) = center_of(expanded.close_btn);
        assert_eq!(
            hit_test_point(cx, cy, expanded.pill, true, Some(&expanded)),
            HitTarget::Close
        );

        assert_eq!(
            hit_test_point(
                expanded.pill.x + 8.0,
                expanded.pill.y + 8.0,
                expanded.pill,
                true,
                Some(&expanded)
            ),
            HitTarget::PillBody
        );
        assert_eq!(
            hit_test_point(
                expanded.pill.x - 1.0,
                expanded.pill.y + 10.0,
                expanded.pill,
                true,
                Some(&expanded)
            ),
            HitTarget::Outside
        );
    }
}
