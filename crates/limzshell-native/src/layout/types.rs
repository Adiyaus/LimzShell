use taffy::prelude::*;

use crate::state_machine::ActiveTab;

#[inline]
pub(super) fn px<T: FromLength>(v: f32) -> T {
    length(v)
}

#[inline]
pub(super) fn pct<T: FromPercent>(v: f32) -> T {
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

    pub(super) fn from_taffy(layout: &Layout, offset_x: f32, offset_y: f32) -> Self {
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
