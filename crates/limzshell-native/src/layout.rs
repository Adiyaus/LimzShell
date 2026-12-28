use limzshell_core::models::ShellSizePreset;
use taffy::prelude::*;

use crate::dock_state::{BarPosition, BOTTOM_DOCK_FLOATING_MARGIN_Y};
use crate::state_machine::{
    get_top_pill_size_metrics, ActiveTab, TopPillMode, TOP_PILL_CANVAS_HEIGHT,
};

#[inline]
fn px<T: FromLength>(v: f32) -> T {
    length(v)
}

#[inline]
fn pct<T: FromPercent>(v: f32) -> T {
    percent(v)
}

pub const VISIBLE_LIST_ROWS: usize = 3;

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
    TabStash,
    TabBattery,
    TabNotifications,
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
    NotifToggleDnd,
    NotifClearAll,
    NotifDismissRow(usize),
    StashFilterAll,
    StashFilterClipboard,
    StashFilterFiles,
    StashClearUnpinned,
    StashRowCopy(usize),
    StashRowPin(usize),
    StashRowZip(usize),
    StashRowConvertPng(usize),
    StashRowReveal(usize),
    StashRowDelete(usize),
    AlertPrimary,
    AlertDismiss,
    IncomingNotifOpen,
    IncomingNotifDismiss,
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
    pub notif_indicator: Option<RectF>,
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

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NotificationRowLayout {
    pub row: RectF,
    pub unread_dot: RectF,
    pub app_time: RectF,
    pub title: RectF,
    pub body: RectF,
    pub dismiss_btn: RectF,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotificationsTabLayout {
    pub status_label: RectF,
    pub dnd_btn: RectF,
    pub clear_btn: RectF,
    pub divider: RectF,
    pub list_rect: RectF,
    pub scrollbar_track: RectF,
    pub row_height: f32,
    pub row_gap: f32,
    pub rows: Vec<NotificationRowLayout>,
    pub empty_box: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StashRowLayout {
    pub row: RectF,
    pub icon: RectF,
    pub title: RectF,
    pub subtitle: RectF,
    pub pin_btn: RectF,
    pub zip_btn: RectF,
    pub convert_btn: RectF,
    pub reveal_btn: RectF,
    pub delete_btn: RectF,
    pub is_file: bool,
    pub is_image_file: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StashTabLayout {
    pub filter_track: RectF,
    pub filter_all: RectF,
    pub filter_clipboard: RectF,
    pub filter_files: RectF,
    pub clear_btn: RectF,
    pub divider: RectF,
    pub list_rect: RectF,
    pub scrollbar_track: RectF,
    pub row_height: f32,
    pub row_gap: f32,
    pub rows: Vec<StashRowLayout>,
    pub empty_box: RectF,
}

pub fn max_list_scroll_y(
    item_count: usize,
    row_height: f32,
    row_gap: f32,
    list_height: f32,
) -> f32 {
    if item_count == 0 || row_height <= 0.0 {
        return 0.0;
    }
    let total_h =
        (item_count as f32) * row_height + (item_count.saturating_sub(1) as f32) * row_gap;
    (total_h - list_height).max(0.0)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExpandedLayout {
    pub pill: RectF,
    pub header_row: RectF,
    pub header_date_time: RectF,
    pub tab_media: RectF,
    pub tab_pomodoro: RectF,
    pub tab_stash: RectF,
    pub tab_battery: RectF,
    pub tab_notifications: RectF,
    pub close_btn: RectF,
    pub header_divider: RectF,
    pub media: MediaTabLayout,
    pub pomodoro: PomodoroTabLayout,
    pub stash: StashTabLayout,
    pub battery: BatteryTabLayout,
    pub notifications: NotificationsTabLayout,
}

impl ExpandedLayout {
    pub fn tab_rect(&self, tab: ActiveTab) -> RectF {
        match tab {
            ActiveTab::Media => self.tab_media,
            ActiveTab::Pomodoro => self.tab_pomodoro,
            ActiveTab::Stash => self.tab_stash,
            ActiveTab::Battery => self.tab_battery,
            ActiveTab::Notifications => self.tab_notifications,
        }
    }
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
pub struct IncomingNotifLayout {
    pub pill: RectF,
    pub icon_badge: RectF,
    pub app_label: RectF,
    pub title: RectF,
    pub body: RectF,
    pub dismiss_btn: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HardwareHudLayout {
    pub pill: RectF,
    pub icon: RectF,
    pub bar_track: RectF,
    pub value_label: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DragOverLayout {
    pub pill: RectF,
    pub dashed_box: RectF,
    pub icon: RectF,
    pub title: RectF,
    pub subtitle: RectF,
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
        7.0 + 1.0 + 7.0 + 15.0 + 5.0 + 32.0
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
        let label = leaf(32.0, 16.0, 5.0)?;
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

fn layout_media_body(body: RectF) -> Result<MediaTabLayout, String> {
    let compact = body.height < 118.0;
    let art_size = if compact { 44.0 } else { 58.0 };
    let art = RectF {
        x: body.x,
        y: body.y + if compact { 2.0 } else { 4.0 },
        width: art_size,
        height: art_size,
    };

    let info_x = art.right() + 12.0;
    let info_w = (body.right() - info_x).max(60.0);
    let badge_w = 88.0_f32.min(info_w * 0.35);
    let title = RectF {
        x: info_x,
        y: art.y,
        width: (info_w - badge_w - 6.0).max(40.0),
        height: 19.0,
    };
    let source_badge = RectF {
        x: body.right() - badge_w,
        y: art.y + 1.0,
        width: badge_w,
        height: 18.0,
    };
    let artist = RectF {
        x: info_x,
        y: title.bottom() + 2.0,
        width: info_w,
        height: 16.0,
    };

    let btn_h = if compact { 28.0 } else { 34.0 };
    let controls_divider = RectF {
        x: body.x,
        y: (body.bottom() - (btn_h + 8.0)).max(art.bottom() + 4.0),
        width: body.width,
        height: 1.0,
    };
    let seek_y = (artist.bottom() + if compact { 5.0 } else { 10.0 })
        .min((controls_divider.y - 18.0).max(artist.bottom() + 2.0));
    let seek_track = RectF {
        x: info_x,
        y: seek_y,
        width: info_w,
        height: 5.0,
    };
    let seek_hit = seek_track.inflated(2.0, 6.0);
    let time_pos = RectF {
        x: info_x,
        y: seek_track.bottom() + 3.0,
        width: 56.0,
        height: 13.0,
    };
    let time_dur = RectF {
        x: body.right() - 56.0,
        y: seek_track.bottom() + 3.0,
        width: 56.0,
        height: 13.0,
    };

    let btn_y = controls_divider.bottom() + 6.0;
    let cx = body.x + body.width * 0.5;
    let play_w = 58.0;
    let side_w = 34.0;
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

    let visible = device_count.min(VISIBLE_LIST_ROWS);
    let row_h = if visible == 0 {
        0.0
    } else {
        ((list_h - (visible.saturating_sub(1) as f32) * 4.0) / visible as f32).clamp(36.0, 42.0)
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

fn layout_notifications_body(body: RectF, visible_count: usize) -> NotificationsTabLayout {
    let clear_w = 58.0;
    let dnd_w = 48.0;
    let clear_btn = RectF {
        x: body.right() - clear_w,
        y: body.y,
        width: clear_w,
        height: 22.0,
    };
    let dnd_btn = RectF {
        x: clear_btn.x - 6.0 - dnd_w,
        y: body.y,
        width: dnd_w,
        height: 22.0,
    };
    let status_label = RectF {
        x: body.x,
        y: body.y,
        width: (dnd_btn.x - body.x - 8.0).max(60.0),
        height: 22.0,
    };
    let divider = RectF {
        x: body.x,
        y: status_label.bottom() + 6.0,
        width: body.width,
        height: 1.0,
    };

    let list_top = divider.bottom() + 5.0;
    let list_h = (body.bottom() - list_top).max(40.0);
    let scrollbar_track = RectF {
        x: body.right() - 3.0,
        y: list_top + 2.0,
        width: 3.0,
        height: (list_h - 4.0).max(16.0),
    };
    let list_rect = RectF {
        x: body.x,
        y: list_top,
        width: body.width - 6.0,
        height: list_h,
    };
    let empty_box = RectF {
        x: body.x,
        y: list_top,
        width: body.width,
        height: list_h,
    };

    let count = visible_count;
    let gap = 4.0;
    let visible_slots = count.clamp(1, VISIBLE_LIST_ROWS);
    let row_h = ((list_h - gap * (visible_slots.saturating_sub(1) as f32)) / visible_slots as f32)
        .clamp(40.0, 46.0);
    let mut rows = Vec::with_capacity(count);
    for idx in 0..count {
        let ry = list_top + (idx as f32) * (row_h + gap);
        let row = RectF {
            x: list_rect.x,
            y: ry,
            width: list_rect.width,
            height: row_h,
        };
        let unread_dot = RectF {
            x: row.x + 6.0,
            y: row.y + 11.0,
            width: 5.0,
            height: 5.0,
        };
        let dismiss_btn = RectF {
            x: row.right() - 24.0,
            y: row.y + (row.height - 20.0) * 0.5,
            width: 20.0,
            height: 20.0,
        };
        let text_x = row.x + 16.0;
        let text_w = (dismiss_btn.x - text_x - 6.0).max(60.0);
        let app_time = RectF {
            x: text_x,
            y: row.y + 2.0,
            width: text_w,
            height: 12.0,
        };
        let title = RectF {
            x: text_x,
            y: app_time.bottom(),
            width: text_w,
            height: 15.0,
        };
        let body_rect = RectF {
            x: text_x,
            y: title.bottom(),
            width: text_w,
            height: (row.bottom() - title.bottom() - 2.0).max(12.0),
        };
        rows.push(NotificationRowLayout {
            row,
            unread_dot,
            app_time,
            title,
            body: body_rect,
            dismiss_btn,
        });
    }

    NotificationsTabLayout {
        status_label,
        dnd_btn,
        clear_btn,
        divider,
        list_rect,
        scrollbar_track,
        row_height: row_h,
        row_gap: gap,
        rows,
        empty_box,
    }
}

fn layout_stash_body(body: RectF, row_flags: &[(bool, bool)]) -> StashTabLayout {
    let clear_w = 54.0;
    let clear_btn = RectF {
        x: body.right() - clear_w,
        y: body.y,
        width: clear_w,
        height: 22.0,
    };
    let track_w = (clear_btn.x - body.x - 10.0).clamp(150.0, 196.0);
    let filter_track = RectF {
        x: body.x,
        y: body.y,
        width: track_w,
        height: 22.0,
    };
    let pad = 2.0;
    let inner_w = (track_w - pad * 2.0 - 4.0).max(90.0);
    let seg_w = (inner_w / 3.0).floor();
    let seg_h = filter_track.height - pad * 2.0;
    let seg_y = filter_track.y + pad;
    let filter_all = RectF {
        x: filter_track.x + pad,
        y: seg_y,
        width: seg_w,
        height: seg_h,
    };
    let filter_clipboard = RectF {
        x: filter_all.right() + 2.0,
        y: seg_y,
        width: seg_w,
        height: seg_h,
    };
    let filter_files = RectF {
        x: filter_clipboard.right() + 2.0,
        y: seg_y,
        width: (filter_track.right() - pad - (filter_clipboard.right() + 2.0)).max(seg_w),
        height: seg_h,
    };

    let divider = RectF {
        x: body.x,
        y: filter_track.bottom() + 6.0,
        width: body.width,
        height: 1.0,
    };
    let list_top = divider.bottom() + 5.0;
    let list_h = (body.bottom() - list_top).max(40.0);
    let scrollbar_track = RectF {
        x: body.right() - 3.0,
        y: list_top + 2.0,
        width: 3.0,
        height: (list_h - 4.0).max(16.0),
    };
    let list_rect = RectF {
        x: body.x,
        y: list_top,
        width: body.width - 6.0,
        height: list_h,
    };
    let empty_box = RectF {
        x: body.x,
        y: list_top,
        width: body.width,
        height: list_h,
    };

    let count = row_flags.len();
    let gap = 4.0;
    let visible_slots = count.clamp(1, VISIBLE_LIST_ROWS);
    let row_h = ((list_h - gap * (visible_slots.saturating_sub(1) as f32)) / visible_slots as f32)
        .clamp(40.0, 44.0);

    let mut rows = Vec::with_capacity(count);
    for (idx, &(is_file, is_image_file)) in row_flags.iter().enumerate() {
        let ry = list_top + (idx as f32) * (row_h + gap);
        let row = RectF {
            x: list_rect.x,
            y: ry,
            width: list_rect.width,
            height: row_h,
        };
        let icon = RectF {
            x: row.x + 7.0,
            y: row.y + (row.height - 16.0) * 0.5,
            width: 16.0,
            height: 16.0,
        };
        let btn_h = 20.0;
        let btn_y = row.y + (row.height - btn_h) * 0.5;
        let delete_btn = RectF {
            x: row.right() - 22.0,
            y: btn_y,
            width: 20.0,
            height: btn_h,
        };

        let (pin_btn, zip_btn, convert_btn, reveal_btn, actions_left) = if is_file {
            let reveal = RectF {
                x: delete_btn.x - 4.0 - 42.0,
                y: btn_y,
                width: 42.0,
                height: btn_h,
            };
            let zip = RectF {
                x: reveal.x - 4.0 - 30.0,
                y: btn_y,
                width: 30.0,
                height: btn_h,
            };
            let convert = if is_image_file {
                RectF {
                    x: zip.x - 4.0 - 34.0,
                    y: btn_y,
                    width: 34.0,
                    height: btn_h,
                }
            } else {
                RectF::default()
            };
            let left = if is_image_file { convert.x } else { zip.x };
            (RectF::default(), zip, convert, reveal, left)
        } else {
            let pin = RectF {
                x: delete_btn.x - 4.0 - 22.0,
                y: btn_y,
                width: 22.0,
                height: btn_h,
            };
            (
                pin,
                RectF::default(),
                RectF::default(),
                RectF::default(),
                pin.x,
            )
        };

        let text_x = icon.right() + 8.0;
        let text_w = (actions_left - text_x - 6.0).max(40.0);
        let title = RectF {
            x: text_x,
            y: row.y + 5.0,
            width: text_w,
            height: 16.0,
        };
        let subtitle = RectF {
            x: text_x,
            y: title.bottom() + 1.0,
            width: text_w,
            height: 14.0,
        };

        rows.push(StashRowLayout {
            row,
            icon,
            title,
            subtitle,
            pin_btn,
            zip_btn,
            convert_btn,
            reveal_btn,
            delete_btn,
            is_file,
            is_image_file,
        });
    }

    StashTabLayout {
        filter_track,
        filter_all,
        filter_clipboard,
        filter_files,
        clear_btn,
        divider,
        list_rect,
        scrollbar_track,
        row_height: row_h,
        row_gap: gap,
        rows,
        empty_box,
    }
}

pub fn compute_alert_layout(
    canvas_width: f32,
    width: f32,
    height: f32,
    bar_position: BarPosition,
) -> AlertLayout {
    let pill = compute_morph_pill_rect(canvas_width, width, height, bar_position);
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

pub fn compute_incoming_notif_layout(
    canvas_width: f32,
    width: f32,
    height: f32,
    bar_position: BarPosition,
) -> IncomingNotifLayout {
    let pill = compute_morph_pill_rect(canvas_width, width, height, bar_position);
    let pad_x = 14.0;
    let icon_badge = RectF {
        x: pill.x + pad_x,
        y: pill.y + (pill.height - 32.0) * 0.5,
        width: 32.0,
        height: 32.0,
    };
    let dismiss_btn = RectF {
        x: pill.right() - pad_x - 24.0,
        y: pill.y + (pill.height - 24.0) * 0.5,
        width: 24.0,
        height: 24.0,
    };
    let text_x = icon_badge.right() + 10.0;
    let text_w = (dismiss_btn.x - text_x - 8.0).max(80.0);
    let top_y = pill.y + (pill.height - 46.0) * 0.5;
    let app_label = RectF {
        x: text_x,
        y: top_y,
        width: text_w,
        height: 13.0,
    };
    let title = RectF {
        x: text_x,
        y: app_label.bottom() + 1.0,
        width: text_w,
        height: 16.0,
    };
    let body = RectF {
        x: text_x,
        y: title.bottom() + 1.0,
        width: text_w,
        height: 15.0,
    };
    IncomingNotifLayout {
        pill,
        icon_badge,
        app_label,
        title,
        body,
        dismiss_btn,
    }
}

pub fn compute_hardware_hud_layout(
    canvas_width: f32,
    width: f32,
    height: f32,
    bar_position: BarPosition,
) -> HardwareHudLayout {
    let pill = compute_morph_pill_rect(canvas_width, width, height, bar_position);
    let pad_x = 16.0;
    let icon = RectF {
        x: pill.x + pad_x,
        y: pill.y + (pill.height - 18.0) * 0.5,
        width: 18.0,
        height: 18.0,
    };
    let value_w = 46.0;
    let value_label = RectF {
        x: pill.right() - pad_x - value_w,
        y: pill.y + (pill.height - 20.0) * 0.5,
        width: value_w,
        height: 20.0,
    };
    let bar_x = icon.right() + 12.0;
    let bar_w = (value_label.x - bar_x - 12.0).max(40.0);
    let bar_track = RectF {
        x: bar_x,
        y: pill.y + (pill.height - 6.0) * 0.5,
        width: bar_w,
        height: 6.0,
    };
    HardwareHudLayout {
        pill,
        icon,
        bar_track,
        value_label,
    }
}

pub fn compute_drag_over_layout(
    canvas_width: f32,
    width: f32,
    height: f32,
    bar_position: BarPosition,
) -> DragOverLayout {
    let pill = compute_morph_pill_rect(canvas_width, width, height, bar_position);
    let dashed_box = RectF {
        x: pill.x + 10.0,
        y: pill.y + 10.0,
        width: (pill.width - 20.0).max(60.0),
        height: (pill.height - 20.0).max(40.0),
    };
    let icon = RectF {
        x: dashed_box.x + (dashed_box.width - 22.0) * 0.5,
        y: dashed_box.y + 10.0,
        width: 22.0,
        height: 22.0,
    };
    let title = RectF {
        x: dashed_box.x + 12.0,
        y: icon.bottom() + 6.0,
        width: (dashed_box.width - 24.0).max(40.0),
        height: 18.0,
    };
    let subtitle = RectF {
        x: dashed_box.x + 12.0,
        y: title.bottom() + 2.0,
        width: (dashed_box.width - 24.0).max(40.0),
        height: 15.0,
    };
    DragOverLayout {
        pill,
        dashed_box,
        icon,
        title,
        subtitle,
    }
}

pub fn compute_toast_layout(
    canvas_width: f32,
    width: f32,
    height: f32,
    bar_position: BarPosition,
) -> ToastLayout {
    let pill = compute_morph_pill_rect(canvas_width, width, height, bar_position);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabScrollEdgeZone {
    Left,
    Right,
}

pub fn hit_test_tab_scroll_edge_zone(pill: RectF, lx: f32, ly: f32) -> Option<TabScrollEdgeZone> {
    if !pill.contains(lx, ly) {
        return None;
    }
    let edge_w = (pill.width * 0.18).clamp(48.0, 74.0);
    if lx <= pill.x + edge_w {
        Some(TabScrollEdgeZone::Left)
    } else if lx >= pill.right() - edge_w {
        Some(TabScrollEdgeZone::Right)
    } else {
        None
    }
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
    incoming: Option<&IncomingNotifLayout>,
    toast: Option<&ToastLayout>,
    notif_scroll_y: f32,
    stash_scroll_y: f32,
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
                if layout.tab_stash.contains(x, y) {
                    return HitTarget::TabStash;
                }
                if layout.tab_battery.contains(x, y) {
                    return HitTarget::TabBattery;
                }
                if layout.tab_notifications.contains(x, y) {
                    return HitTarget::TabNotifications;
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
                    ActiveTab::Stash => {
                        if layout.stash.filter_all.contains(x, y) {
                            return HitTarget::StashFilterAll;
                        }
                        if layout.stash.filter_clipboard.contains(x, y) {
                            return HitTarget::StashFilterClipboard;
                        }
                        if layout.stash.filter_files.contains(x, y) {
                            return HitTarget::StashFilterFiles;
                        }
                        if layout.stash.clear_btn.contains(x, y) {
                            return HitTarget::StashClearUnpinned;
                        }
                        if layout.stash.list_rect.contains(x, y) {
                            let sy = y + stash_scroll_y;
                            for (idx, row) in layout.stash.rows.iter().enumerate() {
                                if row.delete_btn.contains(x, sy) {
                                    return HitTarget::StashRowDelete(idx);
                                }
                                if row.is_file {
                                    if row.reveal_btn.contains(x, sy) {
                                        return HitTarget::StashRowReveal(idx);
                                    }
                                    if row.zip_btn.contains(x, sy) {
                                        return HitTarget::StashRowZip(idx);
                                    }
                                    if row.is_image_file && row.convert_btn.contains(x, sy) {
                                        return HitTarget::StashRowConvertPng(idx);
                                    }
                                } else if row.pin_btn.contains(x, sy) {
                                    return HitTarget::StashRowPin(idx);
                                }
                                if row.row.contains(x, sy) {
                                    return HitTarget::StashRowCopy(idx);
                                }
                            }
                        }
                    }
                    ActiveTab::Battery => {
                        if layout.battery.scan_btn.contains(x, y) {
                            return HitTarget::BatteryScan;
                        }
                    }
                    ActiveTab::Notifications => {
                        if layout.notifications.dnd_btn.contains(x, y) {
                            return HitTarget::NotifToggleDnd;
                        }
                        if layout.notifications.clear_btn.contains(x, y) {
                            return HitTarget::NotifClearAll;
                        }
                        if layout.notifications.list_rect.contains(x, y) {
                            let ny = y + notif_scroll_y;
                            for (idx, row) in layout.notifications.rows.iter().enumerate() {
                                if row.dismiss_btn.contains(x, ny) {
                                    return HitTarget::NotifDismissRow(idx);
                                }
                            }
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
        TopPillMode::IncomingNotification => {
            if let Some(inc) = incoming {
                if inc.dismiss_btn.contains(x, y) {
                    return HitTarget::IncomingNotifDismiss;
                }
                return HitTarget::IncomingNotifOpen;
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
        TopPillMode::HardwareHud | TopPillMode::DragOverActive | TopPillMode::Idle => {
            HitTarget::PillBody
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state_machine::TOP_PILL_CANVAS_WIDTH;

    #[test]
    fn morph_pill_rect_locks_top_at_top_bar_and_locks_bottom_at_bottom_bar() {
        let top_idle =
            compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 188.0, 38.0, BarPosition::Top);
        let top_exp =
            compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 454.0, 244.0, BarPosition::Top);
        assert_eq!(top_idle.y, BOTTOM_DOCK_FLOATING_MARGIN_Y);
        assert_eq!(top_exp.y, BOTTOM_DOCK_FLOATING_MARGIN_Y);
        assert!(top_exp.bottom() > top_idle.bottom());
        assert!(top_exp.bottom() + 6.0 <= TOP_PILL_CANVAS_HEIGHT);

        let bot_idle =
            compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 188.0, 38.0, BarPosition::Bottom);
        let bot_exp =
            compute_morph_pill_rect(TOP_PILL_CANVAS_WIDTH, 454.0, 256.0, BarPosition::Bottom);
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
            let visual_row0_center_y =
                expanded.stash.rows[0].row.y + expanded.stash.row_height * 0.5;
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
}
