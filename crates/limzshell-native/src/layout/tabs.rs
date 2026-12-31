use super::types::{
    BatteryRowLayout, BatteryTabLayout, MediaTabLayout, NotificationRowLayout,
    NotificationsTabLayout, PomodoroTabLayout, RectF, StashRowLayout, StashTabLayout,
    VISIBLE_LIST_ROWS,
};

pub(super) fn layout_media_body(body: RectF) -> Result<MediaTabLayout, String> {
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

pub(super) fn layout_pomodoro_body(body: RectF) -> Result<PomodoroTabLayout, String> {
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

pub(super) fn layout_battery_body(
    body: RectF,
    device_count: usize,
) -> Result<BatteryTabLayout, String> {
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

pub(super) fn layout_notifications_body(
    body: RectF,
    visible_count: usize,
) -> NotificationsTabLayout {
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

pub(super) fn layout_stash_body(body: RectF, row_flags: &[(bool, bool)]) -> StashTabLayout {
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
