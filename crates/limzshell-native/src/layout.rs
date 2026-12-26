use limzshell_core::models::{ShellSizePreset, TopPillLayoutMode};
use taffy::prelude::*;

use crate::state_machine::{
    get_top_pill_size_metrics, ActiveTab, TopPillMode, TOP_PILL_CANVAS_WIDTH,
    TOP_PILL_NOTCH_WING_WIDTH,
};
use crate::theme::PILL_TOP_INSET_FLOATING;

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
        self.width > 0.0
            && self.height > 0.0
            && x >= self.x
            && x <= self.x + self.width
            && y >= self.y
            && y <= self.y + self.height
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn inflated(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x - dx,
            y: self.y - dy,
            width: self.width + dx * 2.0,
            height: self.height + dy * 2.0,
        }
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
    HeaderBar,
    TabMedia,
    TabPomodoro,
    TabBattery,
    Close,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaSeekTrack,
    PomoPresetFocus,
    PomoPresetShort,
    PomoPresetLong,
    PomoToggleRun,
    PomoReset,
    PomoSkip,
    BatteryScan,
    AlertPrimary,
    AlertDismiss,
    ToastDismiss,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IdleLayout {
    pub pill: RectF,
    pub clock: RectF,
    pub sep_media: Option<RectF>,
    pub media_art: Option<RectF>,
    pub media_status_icon: Option<RectF>,
    pub sep_pomo: Option<RectF>,
    pub sep_pomo_is_dot: bool,
    pub pomo_dot: Option<RectF>,
    pub pomo_label: Option<RectF>,
    pub sep_battery: Option<RectF>,
    pub battery_icon: Option<RectF>,
    pub battery_label: Option<RectF>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MediaTabLayout {
    pub art: RectF,
    pub title: RectF,
    pub source_badge: RectF,
    pub artist: RectF,
    pub seek_track: RectF,
    pub seek_hit: RectF,
    pub time_pos: RectF,
    pub time_dur: RectF,
    pub controls_divider: RectF,
    pub prev_btn: RectF,
    pub play_pause_btn: RectF,
    pub next_btn: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PomodoroTabLayout {
    pub ring_box: RectF,
    pub cycle_dots_box: RectF,
    pub countdown: RectF,
    pub phase_badge: RectF,
    pub status_label: RectF,
    pub preset_track: RectF,
    pub preset_focus: RectF,
    pub preset_short: RectF,
    pub preset_long: RectF,
    pub toggle_btn: RectF,
    pub reset_btn: RectF,
    pub skip_btn: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BatteryRowLayout {
    pub row: RectF,
    pub icon: RectF,
    pub name: RectF,
    pub subtitle: RectF,
    pub pct_label: RectF,
    pub bar_track: RectF,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BatteryTabLayout {
    pub header_label: RectF,
    pub scan_btn: RectF,
    pub divider: RectF,
    pub rows: Vec<BatteryRowLayout>,
    pub empty_box: RectF,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExpandedLayout {
    pub pill: RectF,
    pub header_row: RectF,
    pub header_date_time: RectF,
    pub tab_media: RectF,
    pub tab_pomodoro: RectF,
    pub tab_battery: RectF,
    pub close_btn: RectF,
    pub header_divider: RectF,
    pub media: MediaTabLayout,
    pub pomodoro: PomodoroTabLayout,
    pub battery: BatteryTabLayout,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AlertLayout {
    pub pill: RectF,
    pub icon_badge: RectF,
    pub title: RectF,
    pub subtitle: RectF,
    pub primary_btn: RectF,
    pub dismiss_btn: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ToastLayout {
    pub pill: RectF,
    pub icon_badge: RectF,
    pub title: RectF,
    pub subtitle: RectF,
    pub dismiss_btn: RectF,
}

pub fn compute_idle_width(
    has_media: bool,
    show_pomodoro: bool,
    show_battery: bool,
    size_preset: ShellSizePreset,
    scale_percent: u16,
    layout_mode: TopPillLayoutMode,
) -> f32 {
    let metrics = get_top_pill_size_metrics(size_preset, scale_percent);
    let is_notch = layout_mode == TopPillLayoutMode::Notch;
    let max_w = if is_notch {
        metrics
            .max_idle_width
            .min(TOP_PILL_CANVAS_WIDTH - TOP_PILL_NOTCH_WING_WIDTH * 2.0)
    } else {
        metrics.max_idle_width
    };

    let pad_x = if is_notch { 16.0 } else { 13.0 };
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
        7.0 + 1.0 + 7.0 + 13.0 + 5.0 + 32.0
    } else {
        0.0
    };

    let total = pad_x * 2.0 + clock_w + media_w + pomo_w + battery_w;
    total.clamp(72.0, max_w).round()
}

pub fn compute_morph_pill_rect(
    canvas_width: f32,
    width: f32,
    height: f32,
    layout_mode: TopPillLayoutMode,
) -> RectF {
    let max_w = if layout_mode == TopPillLayoutMode::Notch {
        canvas_width - TOP_PILL_NOTCH_WING_WIDTH * 2.0
    } else {
        canvas_width
    };
    let clamped_w = width.clamp(72.0, max_w);
    let x = ((canvas_width - clamped_w) * 0.5).max(0.0);
    let y = if layout_mode == TopPillLayoutMode::Notch {
        0.0
    } else {
        PILL_TOP_INSET_FLOATING
    };
    RectF {
        x,
        y,
        width: clamped_w,
        height,
    }
}

pub fn compute_idle_layout(
    canvas_width: f32,
    pill_width: f32,
    pill_height: f32,
    has_media: bool,
    show_pomodoro: bool,
    show_battery: bool,
    layout_mode: TopPillLayoutMode,
) -> Result<IdleLayout, String> {
    let pill = compute_morph_pill_rect(canvas_width, pill_width, pill_height, layout_mode);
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
        let icon = leaf(13.0, 12.0, 7.0)?;
        let label = leaf(32.0, 16.0, 5.0)?;
        children.extend_from_slice(&[sep, icon, label]);
        Some((sep, icon, label))
    } else {
        None
    };

    let pad_x = if layout_mode == TopPillLayoutMode::Notch {
        16.0
    } else {
        13.0
    };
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
    })
}

pub fn compute_expanded_layout(
    canvas_width: f32,
    pill_width: f32,
    pill_height: f32,
    layout_mode: TopPillLayoutMode,
    battery_count: usize,
) -> Result<ExpandedLayout, String> {
    let pill = compute_morph_pill_rect(canvas_width, pill_width, pill_height, layout_mode);
    let mut tree: TaffyTree<()> = TaffyTree::new();

    // Header bar: Date/Time + 3 active tabs (Media, Pomodoro, Battery) + collapse chevron.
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

    let tab_m = tree
        .new_leaf(Style {
            size: Size {
                width: px(52.0),
                height: px(24.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy tab_m: {e}"))?;

    let tab_p = tree
        .new_leaf(Style {
            size: Size {
                width: px(70.0),
                height: px(24.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy tab_p: {e}"))?;

    let tab_b = tree
        .new_leaf(Style {
            size: Size {
                width: px(56.0),
                height: px(24.0),
            },
            flex_shrink: 0.0,
            ..Default::default()
        })
        .map_err(|e| format!("taffy tab_b: {e}"))?;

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
                    width: px(4.0),
                    height: px(0.0),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            &[dt_node, tab_m, tab_p, tab_b, close_btn],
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
    let battery = layout_battery_body(body, battery_count)?;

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
        tab_battery: RectF::from_taffy(
            tree.layout(tab_b)
                .map_err(|e| format!("tab_b layout: {e}"))?,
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
        battery,
    })
}

fn layout_media_body(body: RectF) -> Result<MediaTabLayout, String> {
    let art_size = 58.0;
    let art = RectF {
        x: body.x,
        y: body.y + 4.0,
        width: art_size,
        height: art_size,
    };

    let info_x = art.right() + 12.0;
    let info_w = (body.right() - info_x).max(60.0);
    let badge_w = 88.0_f32.min(info_w * 0.35);
    let title = RectF {
        x: info_x,
        y: body.y + 4.0,
        width: (info_w - badge_w - 6.0).max(40.0),
        height: 20.0,
    };
    let source_badge = RectF {
        x: body.right() - badge_w,
        y: body.y + 5.0,
        width: badge_w,
        height: 18.0,
    };
    let artist = RectF {
        x: info_x,
        y: title.bottom() + 2.0,
        width: info_w,
        height: 17.0,
    };

    let seek_track = RectF {
        x: info_x,
        y: artist.bottom() + 10.0,
        width: info_w,
        height: 5.0,
    };
    let seek_hit = seek_track.inflated(2.0, 6.0);
    let time_pos = RectF {
        x: info_x,
        y: seek_track.bottom() + 4.0,
        width: 56.0,
        height: 14.0,
    };
    let time_dur = RectF {
        x: body.right() - 56.0,
        y: seek_track.bottom() + 4.0,
        width: 56.0,
        height: 14.0,
    };

    let controls_divider = RectF {
        x: body.x,
        y: (body.bottom() - 44.0).max(time_pos.bottom() + 8.0),
        width: body.width,
        height: 1.0,
    };
    let btn_y = controls_divider.bottom() + 8.0;
    let cx = body.x + body.width * 0.5;
    let play_w = 58.0;
    let side_w = 34.0;
    let btn_h = 34.0;
    let gap = 10.0;

    let play_pause_btn = RectF {
        x: cx - play_w * 0.5,
        y: btn_y,
        width: play_w,
        height: btn_h,
    };
    let prev_btn = RectF {
        x: play_pause_btn.x - gap - side_w,
        y: btn_y,
        width: side_w,
        height: btn_h,
    };
    let next_btn = RectF {
        x: play_pause_btn.right() + gap,
        y: btn_y,
        width: side_w,
        height: btn_h,
    };

    Ok(MediaTabLayout {
        art,
        title,
        source_badge,
        artist,
        seek_track,
        seek_hit,
        time_pos,
        time_dur,
        controls_divider,
        prev_btn,
        play_pause_btn,
        next_btn,
    })
}

fn layout_pomodoro_body(body: RectF) -> Result<PomodoroTabLayout, String> {
    let ring_size = 74.0;
    let dots_h = 8.0;
    let dots_gap = 8.0;
    let left_total_h = ring_size + dots_gap + dots_h;
    let ring_y = body.y + (body.height - left_total_h) * 0.5;
    let ring_box = RectF {
        x: body.x + 6.0,
        y: ring_y,
        width: ring_size,
        height: ring_size,
    };
    let cycle_dots_box = RectF {
        x: ring_box.x,
        y: ring_box.bottom() + dots_gap,
        width: ring_size,
        height: dots_h,
    };

    let right_x = ring_box.right() + 18.0;
    let right_w = (body.right() - right_x).max(160.0);

    let countdown = RectF {
        x: right_x,
        y: body.y + 8.0,
        width: 96.0,
        height: 34.0,
    };
    let phase_badge = RectF {
        x: countdown.right() + 8.0,
        y: countdown.y + 6.0,
        width: 82.0,
        height: 22.0,
    };
    let status_x = phase_badge.right() + 8.0;
    let status_label = RectF {
        x: status_x,
        y: countdown.y + 6.0,
        width: (right_x + right_w - status_x).max(40.0),
        height: 22.0,
    };

    let track_y = countdown.bottom() + 14.0;
    let track_h = 30.0;
    let track_pad = 2.0;
    let preset_track = RectF {
        x: right_x,
        y: track_y,
        width: right_w,
        height: track_h,
    };
    let inner_x = preset_track.x + track_pad;
    let inner_w = (preset_track.width - track_pad * 2.0).max(120.0);
    let preset_gap = 2.0;
    let preset_w = ((inner_w - preset_gap * 2.0) / 3.0).floor();
    let preset_h = track_h - track_pad * 2.0;
    let preset_y = preset_track.y + track_pad;
    let preset_focus = RectF {
        x: inner_x,
        y: preset_y,
        width: preset_w,
        height: preset_h,
    };
    let preset_short = RectF {
        x: preset_focus.right() + preset_gap,
        y: preset_y,
        width: preset_w,
        height: preset_h,
    };
    let preset_long = RectF {
        x: preset_short.right() + preset_gap,
        y: preset_y,
        width: (inner_x + inner_w - (preset_short.right() + preset_gap)).max(preset_w),
        height: preset_h,
    };

    let ctrl_y = (body.bottom() - 34.0).max(preset_track.bottom() + 12.0);
    let ctrl_h = 32.0;
    let small_w = 56.0;
    let toggle_w = (right_w - small_w * 2.0 - 12.0).max(88.0);
    let toggle_btn = RectF {
        x: right_x,
        y: ctrl_y,
        width: toggle_w,
        height: ctrl_h,
    };
    let reset_btn = RectF {
        x: toggle_btn.right() + 6.0,
        y: ctrl_y,
        width: small_w,
        height: ctrl_h,
    };
    let skip_btn = RectF {
        x: reset_btn.right() + 6.0,
        y: ctrl_y,
        width: (right_x + right_w - (reset_btn.right() + 6.0)).max(small_w),
        height: ctrl_h,
    };

    Ok(PomodoroTabLayout {
        ring_box,
        cycle_dots_box,
        countdown,
        phase_badge,
        status_label,
        preset_track,
        preset_focus,
        preset_short,
        preset_long,
        toggle_btn,
        reset_btn,
        skip_btn,
    })
}

fn layout_battery_body(body: RectF, device_count: usize) -> Result<BatteryTabLayout, String> {
    let header_label = RectF {
        x: body.x,
        y: body.y,
        width: body.width - 66.0,
        height: 22.0,
    };
    let scan_btn = RectF {
        x: body.right() - 58.0,
        y: body.y,
        width: 58.0,
        height: 22.0,
    };
    let divider = RectF {
        x: body.x,
        y: header_label.bottom() + 6.0,
        width: body.width,
        height: 1.0,
    };

    let list_top = divider.bottom() + 4.0;
    let list_h = (body.bottom() - list_top).max(40.0);
    let empty_box = RectF {
        x: body.x,
        y: list_top,
        width: body.width,
        height: list_h,
    };

    let visible = device_count.min(3);
    let row_h = if visible == 0 {
        0.0
    } else {
        ((list_h - (visible.saturating_sub(1) as f32) * 4.0) / visible as f32).clamp(36.0, 44.0)
    };

    let mut rows = Vec::with_capacity(visible);
    for idx in 0..visible {
        let ry = list_top + (idx as f32) * (row_h + 4.0);
        let row = RectF {
            x: body.x,
            y: ry,
            width: body.width,
            height: row_h,
        };
        let icon = RectF {
            x: row.x + 6.0,
            y: row.y + 6.0,
            width: 18.0,
            height: 18.0,
        };
        let pct_label = RectF {
            x: row.right() - 46.0,
            y: row.y + 4.0,
            width: 40.0,
            height: 20.0,
        };
        let text_x = icon.right() + 8.0;
        let text_w = (pct_label.x - text_x - 6.0).max(60.0);
        let name = RectF {
            x: text_x,
            y: row.y + 2.0,
            width: text_w,
            height: 16.0,
        };
        let subtitle = RectF {
            x: text_x,
            y: name.bottom(),
            width: text_w,
            height: 13.0,
        };
        let bar_track = RectF {
            x: row.x + 6.0,
            y: row.bottom() - 6.0,
            width: row.width - 12.0,
            height: 3.0,
        };
        rows.push(BatteryRowLayout {
            row,
            icon,
            name,
            subtitle,
            pct_label,
            bar_track,
        });
    }

    Ok(BatteryTabLayout {
        header_label,
        scan_btn,
        divider,
        rows,
        empty_box,
    })
}

pub fn compute_alert_layout(
    canvas_width: f32,
    width: f32,
    height: f32,
    layout_mode: TopPillLayoutMode,
) -> AlertLayout {
    let pill = compute_morph_pill_rect(canvas_width, width, height, layout_mode);
    let pad_x = 14.0;
    let icon_badge = RectF {
        x: pill.x + pad_x,
        y: pill.y + (pill.height - 32.0) * 0.5,
        width: 32.0,
        height: 32.0,
    };
    let dismiss_w = 62.0;
    let primary_w = 88.0;
    let btn_h = 30.0;
    let btn_y = pill.y + (pill.height - btn_h) * 0.5;
    let dismiss_btn = RectF {
        x: pill.right() - pad_x - dismiss_w,
        y: btn_y,
        width: dismiss_w,
        height: btn_h,
    };
    let primary_btn = RectF {
        x: dismiss_btn.x - 6.0 - primary_w,
        y: btn_y,
        width: primary_w,
        height: btn_h,
    };
    let text_x = icon_badge.right() + 10.0;
    let text_w = (primary_btn.x - text_x - 8.0).max(60.0);
    let title = RectF {
        x: text_x,
        y: pill.y + (pill.height - 36.0) * 0.5,
        width: text_w,
        height: 19.0,
    };
    let subtitle = RectF {
        x: text_x,
        y: title.bottom() + 1.0,
        width: text_w,
        height: 16.0,
    };
    AlertLayout {
        pill,
        icon_badge,
        title,
        subtitle,
        primary_btn,
        dismiss_btn,
    }
}

pub fn compute_toast_layout(
    canvas_width: f32,
    width: f32,
    height: f32,
    layout_mode: TopPillLayoutMode,
) -> ToastLayout {
    let pill = compute_morph_pill_rect(canvas_width, width, height, layout_mode);
    let pad_x = 14.0;
    let icon_badge = RectF {
        x: pill.x + pad_x,
        y: pill.y + (pill.height - 34.0) * 0.5,
        width: 34.0,
        height: 34.0,
    };
    let dismiss_btn = RectF {
        x: pill.right() - pad_x - 24.0,
        y: pill.y + (pill.height - 24.0) * 0.5,
        width: 24.0,
        height: 24.0,
    };
    let text_x = icon_badge.right() + 10.0;
    let text_w = (dismiss_btn.x - text_x - 8.0).max(80.0);
    let title = RectF {
        x: text_x,
        y: pill.y + (pill.height - 36.0) * 0.5,
        width: text_w,
        height: 19.0,
    };
    let subtitle = RectF {
        x: text_x,
        y: title.bottom() + 1.0,
        width: text_w,
        height: 16.0,
    };
    ToastLayout {
        pill,
        icon_badge,
        title,
        subtitle,
        dismiss_btn,
    }
}

pub fn seek_ratio_from_x(x: f32, track: RectF) -> f32 {
    if track.width <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    ((x - track.x) / track.width).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
pub fn hit_test_point(
    x: f32,
    y: f32,
    pill_rect: RectF,
    mode: TopPillMode,
    active_tab: ActiveTab,
    expanded: Option<&ExpandedLayout>,
    alert: Option<&AlertLayout>,
    toast: Option<&ToastLayout>,
) -> HitTarget {
    if !pill_rect.contains(x, y) {
        return HitTarget::Outside;
    }
    match mode {
        TopPillMode::ManualExpanded { .. } => {
            if let Some(layout) = expanded {
                if layout.close_btn.contains(x, y) {
                    return HitTarget::Close;
                }
                if layout.tab_media.contains(x, y) {
                    return HitTarget::TabMedia;
                }
                if layout.tab_pomodoro.contains(x, y) {
                    return HitTarget::TabPomodoro;
                }
                if layout.tab_battery.contains(x, y) {
                    return HitTarget::TabBattery;
                }
                if layout.header_row.contains(x, y) {
                    return HitTarget::HeaderBar;
                }
                match active_tab {
                    ActiveTab::Media => {
                        if layout.media.seek_hit.contains(x, y) {
                            return HitTarget::MediaSeekTrack;
                        }
                        if layout.media.prev_btn.contains(x, y) {
                            return HitTarget::MediaPrev;
                        }
                        if layout.media.play_pause_btn.contains(x, y) {
                            return HitTarget::MediaPlayPause;
                        }
                        if layout.media.next_btn.contains(x, y) {
                            return HitTarget::MediaNext;
                        }
                    }
                    ActiveTab::Pomodoro => {
                        if layout.pomodoro.preset_focus.contains(x, y) {
                            return HitTarget::PomoPresetFocus;
                        }
                        if layout.pomodoro.preset_short.contains(x, y) {
                            return HitTarget::PomoPresetShort;
                        }
                        if layout.pomodoro.preset_long.contains(x, y) {
                            return HitTarget::PomoPresetLong;
                        }
                        if layout.pomodoro.toggle_btn.contains(x, y) {
                            return HitTarget::PomoToggleRun;
                        }
                        if layout.pomodoro.reset_btn.contains(x, y) {
                            return HitTarget::PomoReset;
                        }
                        if layout.pomodoro.skip_btn.contains(x, y) {
                            return HitTarget::PomoSkip;
                        }
                    }
                    ActiveTab::Battery => {
                        if layout.battery.scan_btn.contains(x, y) {
                            return HitTarget::BatteryScan;
                        }
                    }
                }
            }
            HitTarget::PillBody
        }
        TopPillMode::PomodoroAlert => {
            if let Some(a) = alert {
                if a.primary_btn.contains(x, y) {
                    return HitTarget::AlertPrimary;
                }
                if a.dismiss_btn.contains(x, y) {
                    return HitTarget::AlertDismiss;
                }
            }
            HitTarget::PillBody
        }
        TopPillMode::SystemToast => {
            if let Some(t) = toast {
                if t.dismiss_btn.contains(x, y) {
                    return HitTarget::ToastDismiss;
                }
            }
            HitTarget::PillBody
        }
        _ => HitTarget::PillBody,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_layout_supports_compact_media_pomodoro_and_coexist_without_overlap() {
        // 1. Bare idle (no media, no pomodoro, no battery)
        let bare_w = compute_idle_width(
            false,
            false,
            false,
            ShellSizePreset::Default,
            100,
            TopPillLayoutMode::Floating,
        );
        let bare = compute_idle_layout(
            TOP_PILL_CANVAS_WIDTH,
            bare_w,
            34.0,
            false,
            false,
            false,
            TopPillLayoutMode::Floating,
        )
        .unwrap();
        assert_eq!(bare.pill.y, PILL_TOP_INSET_FLOATING);
        assert!(bare_w <= 80.0, "bare idle pill should stay sleek: {bare_w}");
        assert!(bare.media_art.is_none());
        assert!(bare.pomo_label.is_none());
        assert!(bare.battery_label.is_none());

        // 2. Media only (playing or paused) -> cover + status icon, zero text rect, compact width
        let media_w = compute_idle_width(
            true,
            false,
            true,
            ShellSizePreset::Default,
            100,
            TopPillLayoutMode::Floating,
        );
        let media = compute_idle_layout(
            TOP_PILL_CANVAS_WIDTH,
            media_w,
            34.0,
            true,
            false,
            true,
            TopPillLayoutMode::Floating,
        )
        .unwrap();
        assert!(
            media_w < 200.0,
            "media idle width should stay compact: {media_w}"
        );
        let art = media.media_art.expect("media art rect");
        let status = media.media_status_icon.expect("media status icon rect");
        assert!((16.0..=20.0).contains(&art.width));
        assert_eq!(art.width, art.height);
        assert!(art.right() < status.x);
        assert!(media.pomo_label.is_none());

        // 3. Pomodoro active without media
        let pomo_w = compute_idle_width(
            false,
            true,
            true,
            ShellSizePreset::Default,
            100,
            TopPillLayoutMode::Notch,
        );
        let pomo = compute_idle_layout(
            TOP_PILL_CANVAS_WIDTH,
            pomo_w,
            34.0,
            false,
            true,
            true,
            TopPillLayoutMode::Notch,
        )
        .unwrap();
        assert_eq!(pomo.pill.y, 0.0);
        assert!(pomo.media_art.is_none());
        assert!(!pomo.sep_pomo_is_dot);
        let pdot = pomo.pomo_dot.expect("pomo dot");
        let plabel = pomo.pomo_label.expect("pomo label");
        assert!(pdot.right() < plabel.x);
        assert!(pomo.battery_label.unwrap().right() <= pomo.pill.right() + 0.5);

        // 4. Co-exist: Media + Pomodoro + Battery (strict left-to-right, zero overlap)
        let coexist_w = compute_idle_width(
            true,
            true,
            true,
            ShellSizePreset::Default,
            100,
            TopPillLayoutMode::Floating,
        );
        let co = compute_idle_layout(
            TOP_PILL_CANVAS_WIDTH,
            coexist_w,
            34.0,
            true,
            true,
            true,
            TopPillLayoutMode::Floating,
        )
        .unwrap();
        assert!(co.sep_pomo_is_dot);
        let seq = [
            co.clock,
            co.sep_media.unwrap(),
            co.media_art.unwrap(),
            co.media_status_icon.unwrap(),
            co.sep_pomo.unwrap(),
            co.pomo_dot.unwrap(),
            co.pomo_label.unwrap(),
            co.sep_battery.unwrap(),
            co.battery_icon.unwrap(),
            co.battery_label.unwrap(),
        ];
        for rect in seq {
            assert!(rect.x >= co.pill.x - 0.5);
            assert!(rect.right() <= co.pill.right() + 0.5);
        }
        for pair in seq.windows(2) {
            assert!(
                pair[0].right() <= pair[1].x + 0.01,
                "overlap between {:?} and {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn expanded_layout_fits_all_three_phase2a_tabs_inside_capsule_bounds() {
        let layout = compute_expanded_layout(
            TOP_PILL_CANVAS_WIDTH,
            454.0,
            224.0,
            TopPillLayoutMode::Floating,
            3,
        )
        .unwrap();

        for rect in [
            layout.tab_media,
            layout.tab_pomodoro,
            layout.tab_battery,
            layout.close_btn,
            layout.media.art,
            layout.media.seek_track,
            layout.media.prev_btn,
            layout.media.play_pause_btn,
            layout.media.next_btn,
            layout.pomodoro.ring_box,
            layout.pomodoro.preset_focus,
            layout.pomodoro.preset_short,
            layout.pomodoro.preset_long,
            layout.pomodoro.toggle_btn,
            layout.pomodoro.reset_btn,
            layout.pomodoro.skip_btn,
            layout.battery.scan_btn,
        ] {
            assert!(rect.width > 0.0 && rect.height > 0.0);
            assert!(rect.x >= layout.pill.x - 0.5);
            assert!(rect.right() <= layout.pill.right() + 0.5);
            assert!(rect.y >= layout.pill.y - 0.5);
            assert!(rect.bottom() <= layout.pill.bottom() + 0.5);
        }
        assert_eq!(layout.battery.rows.len(), 3);
    }

    #[test]
    fn hit_test_and_seek_ratio_resolve_tabs_seek_and_alert_buttons() {
        let expanded = compute_expanded_layout(
            TOP_PILL_CANVAS_WIDTH,
            454.0,
            224.0,
            TopPillLayoutMode::Floating,
            2,
        )
        .unwrap();
        let center = |r: RectF| (r.x + r.width * 0.5, r.y + r.height * 0.5);

        let (tx, ty) = center(expanded.tab_pomodoro);
        assert_eq!(
            hit_test_point(
                tx,
                ty,
                expanded.pill,
                TopPillMode::ManualExpanded {
                    pinned_manual: true
                },
                ActiveTab::Media,
                Some(&expanded),
                None,
                None,
            ),
            HitTarget::TabPomodoro
        );

        let (sx, sy) = center(expanded.media.seek_track);
        assert_eq!(
            hit_test_point(
                sx,
                sy,
                expanded.pill,
                TopPillMode::ManualExpanded {
                    pinned_manual: true
                },
                ActiveTab::Media,
                Some(&expanded),
                None,
                None,
            ),
            HitTarget::MediaSeekTrack
        );
        assert!((seek_ratio_from_x(sx, expanded.media.seek_track) - 0.5).abs() < 0.01);
        assert_eq!(seek_ratio_from_x(-50.0, expanded.media.seek_track), 0.0);
        assert_eq!(seek_ratio_from_x(999.0, expanded.media.seek_track), 1.0);

        let alert = compute_alert_layout(
            TOP_PILL_CANVAS_WIDTH,
            382.0,
            92.0,
            TopPillLayoutMode::Floating,
        );
        let (ax, ay) = center(alert.primary_btn);
        assert_eq!(
            hit_test_point(
                ax,
                ay,
                alert.pill,
                TopPillMode::PomodoroAlert,
                ActiveTab::Pomodoro,
                None,
                Some(&alert),
                None,
            ),
            HitTarget::AlertPrimary
        );
    }
}
