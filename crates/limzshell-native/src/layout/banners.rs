use crate::dock_state::BarPosition;
use crate::state_machine::{ActiveTab, TopPillMode};

use super::idle::compute_morph_pill_rect;
use super::types::{
    AlertLayout, DragOverLayout, ExpandedLayout, HardwareHudLayout, HitTarget, IncomingNotifLayout,
    RectF, ToastLayout,
};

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
