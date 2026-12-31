use limzshell_core::models::{ShellShapeProfile, ShellSizePreset};

use crate::dock_state::{
    dock_app_slot_and_icon_size, dock_island_gap, dock_island_radius, dock_resting_height,
    BarPosition, CenterDockExpandMode, ControlCenterSubView, DockExpandMode, PendingPowerConfirm,
    BOTTOM_DOCK_FLOATING_MARGIN_Y, FLYOUT_GAP_Y, HOVER_PREVIEW_CARD_HEIGHT,
    HOVER_PREVIEW_CARD_WIDTH, IDLE_INDICATOR_HEIGHT_DIP, IDLE_INDICATOR_WIDTH_DIP,
    IDLE_REVEAL_STRIP_HEIGHT_DIP, MORPH_CONTENT_SETTLE_DIP, RIGHT_CONTROLS_MIXER_ROW_HEIGHT,
};
use crate::layout::RectF;

use super::metrics::{
    center_dock_resting_width, dock_resting_island_widths, RESTING_BRIGHTNESS_WIDTH,
    RESTING_CPU_METRIC_WIDTH, RESTING_RAM_METRIC_WIDTH, RESTING_VOLUME_WIDTH,
};
use super::types::{
    DockLayout, IslandMorphState, LeftSystemPanelLayout, LeftWeatherPanelLayout, MixerRowLayout,
    PreviewCardLayout, RightControlsPanelLayout,
};

#[allow(clippy::too_many_arguments)]
pub fn compute_dock_layout(
    canvas_width: f32,
    canvas_height: f32,
    size: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    bar_position: BarPosition,
    app_count: usize,
    separator_idx: Option<usize>,
    has_privacy_active: bool,
    live_pill_width_dip: f32,
    preview_anchor_x: Option<f32>,
    expand_mode: DockExpandMode,
    center_expand_mode: CenterDockExpandMode,
    cc_subview: ControlCenterSubView,
    cc_power_confirm: PendingPowerConfirm,
    mixer_visible_count: usize,
    subview_visible_count: usize,
    calendar_show_today: bool,
    morph: IslandMorphState,
    hide_offset_y: f32,
) -> DockLayout {
    let row_height = dock_resting_height(size, scale_percent);
    let gap = dock_island_gap(size);
    let (slot_size, icon_size) = dock_app_slot_and_icon_size(size, scale_percent);
    let unfold_down = bar_position.unfolds_downward();

    let base_y = if unfold_down {
        BOTTOM_DOCK_FLOATING_MARGIN_Y
    } else {
        (canvas_height - row_height - BOTTOM_DOCK_FLOATING_MARGIN_Y).max(0.0)
    };
    let row_y = if unfold_down {
        base_y - hide_offset_y
    } else {
        base_y + hide_offset_y
    };

    let pad_x = 10.0;
    let slot_gap = 4.0;
    let sep_w = if separator_idx.is_some() { 11.0 } else { 0.0 };

    let rest = dock_resting_island_widths(row_height, has_privacy_active);
    let rest_r = dock_island_radius(row_height, shape);

    let left_stats_expand = morph.left_stats_expand.clamp(0.0, 1.0);
    let left_weather_expand = morph.left_weather_expand.clamp(0.0, 1.0);
    let right_controls_expand = morph.right_controls_expand.clamp(0.0, 1.0);
    let right_settings_expand = morph.right_settings_expand.clamp(0.0, 1.0);

    let cur_stats_w = if morph.left_stats_width > 1.0 {
        morph.left_stats_width
    } else {
        rest.stats_w
    };
    let cur_stats_h = if morph.left_stats_height > 1.0 {
        morph.left_stats_height.max(row_height)
    } else {
        row_height
    };
    let cur_stats_r = if morph.left_stats_radius > 0.0 {
        morph.left_stats_radius
    } else {
        rest_r
    };

    let cur_weather_w = if morph.left_weather_width > 1.0 {
        morph.left_weather_width
    } else {
        rest.weather_w
    };
    let cur_weather_h = if morph.left_weather_height > 1.0 {
        morph.left_weather_height.max(row_height)
    } else {
        row_height
    };
    let cur_weather_r = if morph.left_weather_radius > 0.0 {
        morph.left_weather_radius
    } else {
        rest_r
    };

    let cur_controls_w = if morph.right_controls_width > 1.0 {
        morph.right_controls_width
    } else {
        rest.controls_w
    };
    let cur_controls_h = if morph.right_controls_height > 1.0 {
        morph.right_controls_height.max(row_height)
    } else {
        row_height
    };
    let cur_controls_r = if morph.right_controls_radius > 0.0 {
        morph.right_controls_radius
    } else {
        rest_r
    };

    let cur_settings_w = if morph.right_settings_width > 1.0 {
        morph.right_settings_width
    } else {
        rest.settings_w
    };
    let cur_settings_h = if morph.right_settings_height > 1.0 {
        morph.right_settings_height.max(row_height)
    } else {
        row_height
    };
    let cur_settings_r = if morph.right_settings_radius > 0.0 {
        morph.right_settings_radius
    } else {
        rest_r
    };

    // Anchor Y: Top locks top edge at `row_y` (grows downward); Bottom locks bottom edge (grows upward).
    let stats_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_stats_h).max(4.0)
    };
    let weather_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_weather_h).max(4.0)
    };
    let controls_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_controls_h).max(4.0)
    };
    let settings_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_settings_h).max(4.0)
    };

    let visible_slots = app_count.min(18);
    let center_natural_w = center_dock_resting_width(size, scale_percent, app_count, separator_idx);
    let center_expand = morph.center_expand.clamp(0.0, 1.0);
    let cur_center_w = if morph.center_width > 1.0 {
        morph.center_width
    } else {
        center_natural_w
    };
    let cur_center_h = if morph.center_height > 1.0 {
        morph.center_height.max(row_height)
    } else {
        row_height
    };
    let cur_center_r = if morph.center_radius > 0.0 {
        morph.center_radius
    } else {
        rest_r
    };
    let center_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_center_h).max(4.0)
    };

    let edge_pad = 8.0;
    let pill_w = if live_pill_width_dip.is_finite() && live_pill_width_dip > 72.0 {
        live_pill_width_dip.clamp(120.0, 466.0)
    } else {
        188.0
    };
    let avail = (canvas_width - edge_pad * 2.0).max(320.0);
    let settings_w = cur_settings_w.min(avail);
    let stats_w = cur_stats_w.min((avail - pill_w - 220.0).max(120.0));
    let weather_w = cur_weather_w.min((avail - pill_w - 220.0).max(64.0));
    let controls_w = cur_controls_w.min((avail - pill_w - 220.0).max(140.0));
    let max_apps_w =
        (avail - stats_w - weather_w - pill_w - controls_w - settings_w - gap * 5.0).max(64.0);
    let cw = cur_center_w.min(max_apps_w);
    let total_w = stats_w + weather_w + pill_w + cw + controls_w + settings_w + gap * 5.0;
    let start_x = ((canvas_width - total_w) * 0.5).max(edge_pad);

    let left_stats_island = RectF {
        x: start_x,
        y: stats_y,
        width: stats_w,
        height: cur_stats_h,
    };
    let left_weather_island = RectF {
        x: left_stats_island.right() + gap,
        y: weather_y,
        width: weather_w,
        height: cur_weather_h,
    };
    let pill_slot = RectF {
        x: left_weather_island.right() + gap,
        y: row_y,
        width: pill_w,
        height: row_height,
    };
    let center_island = RectF {
        x: pill_slot.right() + gap,
        y: center_y,
        width: cw,
        height: cur_center_h,
    };
    let right_controls_x = center_island.right() + gap;
    let right_controls_island = RectF {
        x: right_controls_x,
        y: controls_y,
        width: controls_w,
        height: cur_controls_h,
    };
    let max_settings_x = (canvas_width - edge_pad - settings_w).max(edge_pad);
    let right_settings_island = RectF {
        x: (right_controls_island.right() + gap).min(max_settings_x),
        y: settings_y,
        width: settings_w,
        height: cur_settings_h,
    };

    // Resting sub-rects inside Left Stats capsule (`CPU + RAM + Privacy + Caffeine`).
    let cpu_w = RESTING_CPU_METRIC_WIDTH;
    let ram_w = RESTING_RAM_METRIC_WIDTH;
    let privacy_w = if has_privacy_active { 14.0 } else { 0.0 };
    let caff_w = 26.0;
    let rest_stats_y = if unfold_down {
        left_stats_island.y
    } else {
        left_stats_island.bottom() - row_height
    };
    let mut lx = left_stats_island.x + pad_x;
    let cpu_rect = RectF {
        x: lx,
        y: rest_stats_y,
        width: cpu_w,
        height: row_height,
    };
    lx += cpu_w + 4.0;
    let ram_rect = RectF {
        x: lx,
        y: rest_stats_y,
        width: ram_w,
        height: row_height,
    };
    let left_cpu_ram_hit = RectF {
        x: cpu_rect.x - 4.0,
        y: rest_stats_y + 4.0,
        width: (ram_rect.right() - cpu_rect.x) + 8.0,
        height: (row_height - 8.0).max(20.0),
    };
    lx += ram_w + 4.0;
    let privacy_dot = if has_privacy_active {
        let r = RectF {
            x: lx + 3.0,
            y: rest_stats_y + (row_height - 8.0) * 0.5,
            width: 8.0,
            height: 8.0,
        };
        lx += privacy_w;
        r
    } else {
        RectF::default()
    };
    let caff_btn_h = (row_height - 10.0).clamp(22.0, 28.0);
    let caffeine_btn = RectF {
        x: (left_stats_island.right() - pad_x - caff_w).max(lx),
        y: rest_stats_y + (row_height - caff_btn_h) * 0.5,
        width: caff_w,
        height: caff_btn_h,
    };

    // Resting sub-rect inside Left Weather capsule.
    let rest_weather_y = if unfold_down {
        left_weather_island.y
    } else {
        left_weather_island.bottom() - row_height
    };
    let weather_rect = RectF {
        x: left_weather_island.x + 6.0,
        y: rest_weather_y + 4.0,
        width: (left_weather_island.width - 12.0).max(20.0),
        height: (row_height - 8.0).max(20.0),
    };

    // Center [WinSearch Btn | divider | App Slots] symmetrically across resting and expanded widths.
    let available_w = (center_island.width - pad_x * 2.0).max(0.0);
    let mut fitted_slots = 0usize;
    let mut strip_width = slot_size;
    let mut cursor_w = slot_size + 9.0;
    for idx in 0..visible_slots {
        let extra_sep = if separator_idx == Some(idx) {
            sep_w
        } else {
            0.0
        };
        if cursor_w + extra_sep + slot_size > available_w + 0.5 {
            break;
        }
        cursor_w += extra_sep + slot_size;
        strip_width = cursor_w;
        fitted_slots += 1;
        cursor_w += slot_gap;
    }

    let strip_start_x = center_island.x + ((center_island.width - strip_width) * 0.5).max(pad_x);
    let mut app_slots = Vec::with_capacity(fitted_slots);
    let mut separator_x = None;
    let slot_y = row_y + (row_height - slot_size) * 0.5;
    let win_search_btn = RectF {
        x: strip_start_x,
        y: slot_y,
        width: slot_size,
        height: slot_size,
    };
    let win_search_divider_x = win_search_btn.right() + 4.5;
    let mut sx = win_search_btn.right() + 9.0;

    for idx in 0..fitted_slots {
        if separator_idx == Some(idx) {
            separator_x = Some(sx + 5.0);
            sx += sep_w;
        }
        app_slots.push(RectF {
            x: sx,
            y: slot_y,
            width: slot_size,
            height: slot_size,
        });
        sx += slot_size + slot_gap;
    }

    // Zero-gap vertical embedded body & horizontal hairline divider inside `center_island` for WinSearch / Alt+Tab.
    let (center_body_rect, center_divider_line) = if center_expand > 0.02
        && matches!(
            center_expand_mode,
            CenterDockExpandMode::WinSearch | CenterDockExpandMode::AltTab
        ) {
        let div_y = if unfold_down {
            row_y + row_height
        } else {
            row_y - 1.0
        };
        let body = if unfold_down {
            let top = div_y + 1.0;
            let h = (center_island.bottom() - 1.0 - top).max(0.0);
            RectF {
                x: center_island.x + 1.0,
                y: top,
                width: (center_island.width - 2.0).max(0.0),
                height: h,
            }
        } else {
            let top = center_island.y + 1.0;
            let h = (div_y - top).max(0.0);
            RectF {
                x: center_island.x + 1.0,
                y: top,
                width: (center_island.width - 2.0).max(0.0),
                height: h,
            }
        };
        let div_line = (
            center_island.x + 12.0,
            div_y,
            center_island.right() - 12.0,
            div_y,
        );
        (
            (body.width > 8.0 && body.height > 8.0).then_some(body),
            Some(div_line),
        )
    } else {
        (None, None)
    };

    // Resting sub-rects inside Right Controls capsule: Volume + Brightness + Wi-Fi/BT status icons.
    let rest_right_y = if unfold_down {
        right_controls_island.y
    } else {
        right_controls_island.bottom() - row_height
    };
    let ctrl_h = (row_height - 10.0).clamp(22.0, 30.0);
    let ctrl_y = rest_right_y + (row_height - ctrl_h) * 0.5;
    let vol_w = RESTING_VOLUME_WIDTH;
    let bright_w = RESTING_BRIGHTNESS_WIDTH;
    let status_icons_w = 38.0;

    let volume_btn = RectF {
        x: right_controls_island.x + pad_x,
        y: ctrl_y,
        width: vol_w,
        height: ctrl_h,
    };
    let brightness_btn = RectF {
        x: volume_btn.right() + 6.0,
        y: ctrl_y,
        width: bright_w,
        height: ctrl_h,
    };
    let right_status_btn = RectF {
        x: brightness_btn.right() + 6.0,
        y: ctrl_y,
        width: status_icons_w,
        height: ctrl_h,
    };

    // Hover Preview Card (mutually exclusive with expanded islands).
    let preview_card = if expand_mode == DockExpandMode::None {
        preview_anchor_x.map(|anchor_x| {
            let card_x = (anchor_x - HOVER_PREVIEW_CARD_WIDTH * 0.5).clamp(
                8.0,
                (canvas_width - HOVER_PREVIEW_CARD_WIDTH - 8.0).max(8.0),
            );
            let card_y = if unfold_down {
                (row_y + row_height + FLYOUT_GAP_Y)
                    .min((canvas_height - HOVER_PREVIEW_CARD_HEIGHT - 4.0).max(4.0))
            } else {
                (row_y - HOVER_PREVIEW_CARD_HEIGHT - FLYOUT_GAP_Y).max(4.0)
            };
            let card = RectF {
                x: card_x,
                y: card_y,
                width: HOVER_PREVIEW_CARD_WIDTH,
                height: HOVER_PREVIEW_CARD_HEIGHT,
            };
            let header = RectF {
                x: card.x + 10.0,
                y: card.y + 6.0,
                width: card.width - 20.0,
                height: 22.0,
            };
            let close_btn = RectF {
                x: header.right() - 20.0,
                y: header.y + 1.0,
                width: 20.0,
                height: 20.0,
            };
            let title = RectF {
                x: header.x,
                y: header.y,
                width: (header.width - 24.0).max(20.0),
                height: header.height,
            };
            let thumb_frame = RectF {
                x: card.x + 8.0,
                y: header.bottom() + 4.0,
                width: card.width - 16.0,
                height: (card.bottom() - 8.0 - (header.bottom() + 4.0)).max(40.0),
            };
            PreviewCardLayout {
                card,
                title,
                close_btn,
                thumb_frame,
            }
        })
    } else {
        None
    };

    let stats_settle =
        (1.0 - left_stats_expand) * MORPH_CONTENT_SETTLE_DIP * if unfold_down { -1.0 } else { 1.0 };
    let weather_settle = (1.0 - left_weather_expand)
        * MORPH_CONTENT_SETTLE_DIP
        * if unfold_down { -1.0 } else { 1.0 };
    let right_settle = (1.0 - right_controls_expand)
        * MORPH_CONTENT_SETTLE_DIP
        * if unfold_down { -1.0 } else { 1.0 };

    // In-place expanded LeftSystem panel inside `left_stats_island`.
    let left_system_panel = if expand_mode == DockExpandMode::LeftSystem && left_stats_expand > 0.05
    {
        let bounds = left_stats_island;
        let ix = bounds.x + 14.0;
        let iw = (bounds.width - 28.0).max(160.0);
        let mut cy = bounds.y + 14.0 + stats_settle;

        // Unified header bar (height 24): icon + title on left, Weather tab + Collapse on right.
        let collapse_btn = RectF {
            x: ix + iw - 24.0,
            y: cy,
            width: 24.0,
            height: 24.0,
        };
        let tab_weather_btn = RectF {
            x: collapse_btn.x - 6.0 - 62.0,
            y: cy + 1.0,
            width: 62.0,
            height: 22.0,
        };
        let header_title = RectF {
            x: ix + 20.0,
            y: cy,
            width: (tab_weather_btn.x - 8.0 - (ix + 20.0)).max(60.0),
            height: 24.0,
        };
        cy += 34.0;

        // 2 side-by-side recessed stat cards (CPU & Memory), height 62.
        let card_gap = 8.0;
        let card_w = (iw - card_gap) * 0.5;
        let cpu_card = RectF {
            x: ix,
            y: cy,
            width: card_w,
            height: 62.0,
        };
        let cpu_bar = RectF {
            x: cpu_card.x + 10.0,
            y: cpu_card.bottom() - 13.0,
            width: (cpu_card.width - 20.0).max(32.0),
            height: 5.0,
        };
        let ram_card = RectF {
            x: cpu_card.right() + card_gap,
            y: cy,
            width: card_w,
            height: 62.0,
        };
        let ram_bar = RectF {
            x: ram_card.x + 10.0,
            y: ram_card.bottom() - 13.0,
            width: (ram_card.width - 20.0).max(32.0),
            height: 5.0,
        };
        cy += 72.0;

        // Top Processes header + right-aligned Task Manager pill + 5 rows.
        let tm_w = 96.0;
        let task_manager_btn = RectF {
            x: ix + iw - tm_w,
            y: cy - 1.0,
            width: tm_w,
            height: 18.0,
        };
        let proc_header = RectF {
            x: ix,
            y: cy,
            width: (task_manager_btn.x - 8.0 - ix).max(80.0),
            height: 16.0,
        };
        cy += 18.0;
        let mut proc_rows = Vec::with_capacity(5);
        for _ in 0..5 {
            proc_rows.push(RectF {
                x: ix,
                y: cy,
                width: iw,
                height: 19.0,
            });
            cy += 20.0;
        }
        cy += 12.0;

        // Footer: Mic chip + Cam chip on left, Keep Awake button on right (height 26).
        let caffeine_btn = RectF {
            x: ix + iw - 92.0,
            y: cy,
            width: 92.0,
            height: 26.0,
        };
        let mic_chip = RectF {
            x: ix,
            y: cy + 1.0,
            width: 78.0,
            height: 24.0,
        };
        let cam_chip = RectF {
            x: mic_chip.right() + 6.0,
            y: cy + 1.0,
            width: 78.0,
            height: 24.0,
        };

        Some(LeftSystemPanelLayout {
            bounds,
            header_title,
            tab_weather_btn,
            collapse_btn,
            cpu_card,
            cpu_bar,
            ram_card,
            ram_bar,
            proc_header,
            task_manager_btn,
            proc_rows,
            mic_chip,
            cam_chip,
            caffeine_btn,
        })
    } else {
        None
    };

    // In-place expanded LeftWeather panel (Weather Compact Hero + Interactive Mini Calendar).
    let left_weather_panel =
        if expand_mode == DockExpandMode::LeftWeather && left_weather_expand > 0.05 {
            let bounds = left_weather_island;
            let ix = bounds.x + 14.0;
            let iw = (bounds.width - 28.0).max(160.0);
            let mut cy = bounds.y + 14.0 + weather_settle;

            // Header bar: map-pin + city | System pill + Refresh + Collapse.
            let collapse_btn = RectF {
                x: ix + iw - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let refresh_btn = RectF {
                x: collapse_btn.x - 6.0 - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let tab_system_btn = RectF {
                x: refresh_btn.x - 6.0 - 56.0,
                y: cy + 1.0,
                width: 56.0,
                height: 22.0,
            };
            let header_city = RectF {
                x: ix + 18.0,
                y: cy,
                width: (tab_system_btn.x - 6.0 - (ix + 18.0)).max(60.0),
                height: 24.0,
            };
            cy += 32.0;

            // Compact weather hero (temperature + condition + weather icon + compact detail strip).
            let icon_rect = RectF {
                x: ix + iw - 44.0,
                y: cy + 2.0,
                width: 44.0,
                height: 44.0,
            };
            let temp_rect = RectF {
                x: ix,
                y: cy,
                width: (icon_rect.x - 10.0 - ix).max(80.0),
                height: 30.0,
            };
            let condition_rect = RectF {
                x: ix,
                y: cy + 31.0,
                width: (icon_rect.x - 10.0 - ix).max(80.0),
                height: 16.0,
            };
            let detail_rect = RectF {
                x: ix,
                y: cy + 52.0,
                width: iw,
                height: 20.0,
            };
            cy += 78.0;

            let calendar_divider_y = cy + 4.0;
            cy += 12.0;

            // Today full date header (e.g. "Sunday, 27 December 2026").
            let calendar_today_header = RectF {
                x: ix,
                y: cy,
                width: iw,
                height: 18.0,
            };
            cy += 22.0;

            // Month navigation row: "December 2026" on left, [Today] [<] [>] on right.
            let calendar_next_btn = RectF {
                x: ix + iw - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let calendar_prev_btn = RectF {
                x: calendar_next_btn.x - 4.0 - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let calendar_today_btn = if calendar_show_today {
                Some(RectF {
                    x: calendar_prev_btn.x - 6.0 - 46.0,
                    y: cy + 1.0,
                    width: 46.0,
                    height: 22.0,
                })
            } else {
                None
            };
            let nav_left_limit = calendar_today_btn
                .map(|r| r.x - 6.0)
                .unwrap_or(calendar_prev_btn.x - 6.0);
            let calendar_month_label = RectF {
                x: ix,
                y: cy,
                width: (nav_left_limit - ix).max(80.0),
                height: 24.0,
            };
            cy += 28.0;

            // 7 weekday header columns ("Mo Tu We Th Fr Sa Su").
            let col_w = iw / 7.0;
            let mut calendar_weekday_rects = [RectF::default(); 7];
            for (c, slot) in calendar_weekday_rects.iter_mut().enumerate() {
                *slot = RectF {
                    x: ix + (c as f32) * col_w,
                    y: cy,
                    width: col_w,
                    height: 16.0,
                };
            }
            cy += 18.0;

            // 6 x 7 day cells (ends at y + 360 -> 16 DIP bottom padding inside 376 DIP panel).
            let cell_h = 26.0;
            let mut calendar_day_rects = Vec::with_capacity(42);
            for row in 0..6 {
                let ry = cy + (row as f32) * cell_h;
                for col in 0..7 {
                    calendar_day_rects.push(RectF {
                        x: ix + (col as f32) * col_w,
                        y: ry,
                        width: col_w,
                        height: cell_h,
                    });
                }
            }

            Some(LeftWeatherPanelLayout {
                bounds,
                header_city,
                tab_system_btn,
                refresh_btn,
                collapse_btn,
                icon_rect,
                temp_rect,
                condition_rect,
                detail_rect,
                calendar_divider_y,
                calendar_today_header,
                calendar_month_label,
                calendar_prev_btn,
                calendar_today_btn,
                calendar_next_btn,
                calendar_weekday_rects,
                calendar_day_rects,
            })
        } else {
            None
        };

    // In-place expanded RightControls panel inside `right_controls_island`.
    let right_controls_panel =
        if expand_mode == DockExpandMode::RightControls && right_controls_expand > 0.05 {
            let bounds = right_controls_island;
            let ix = bounds.x + 14.0;
            let iw = (bounds.width - 28.0).max(200.0);
            let mut cy = bounds.y + 14.0 + right_settle;

            let collapse_btn = RectF {
                x: ix + iw - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };

            if cc_subview != ControlCenterSubView::Main {
                let subview_back = RectF {
                    x: ix,
                    y: cy,
                    width: 60.0,
                    height: 24.0,
                };
                let subview_scan = RectF {
                    x: collapse_btn.x - 6.0 - 52.0,
                    y: cy,
                    width: 52.0,
                    height: 24.0,
                };
                let subview_title = RectF {
                    x: subview_back.right() + 8.0,
                    y: cy,
                    width: (subview_scan.x - 8.0 - (subview_back.right() + 8.0)).max(60.0),
                    height: 24.0,
                };
                cy += 36.0;
                let row_count = subview_visible_count.min(6);
                let mut subview_rows = Vec::with_capacity(row_count);
                for _ in 0..row_count {
                    subview_rows.push(RectF {
                        x: ix,
                        y: cy,
                        width: iw,
                        height: 36.0,
                    });
                    cy += 40.0;
                }
                Some(RightControlsPanelLayout {
                    bounds,
                    subview: cc_subview,
                    header_title: subview_title,
                    collapse_btn,
                    subview_back,
                    subview_title,
                    subview_scan,
                    subview_rows,
                    ..Default::default()
                })
            } else {
                // Header bar: Control Center | Mic Mute pill + Settings gear + Collapse.
                let settings_btn = RectF {
                    x: collapse_btn.x - 6.0 - 24.0,
                    y: cy,
                    width: 24.0,
                    height: 24.0,
                };
                let mic_toggle = RectF {
                    x: settings_btn.x - 6.0 - 62.0,
                    y: cy,
                    width: 62.0,
                    height: 24.0,
                };
                let header_title = RectF {
                    x: ix + 20.0,
                    y: cy,
                    width: (mic_toggle.x - 8.0 - (ix + 20.0)).max(80.0),
                    height: 24.0,
                };
                cy += 34.0;

                // Row 1: Two spacious Quick Setting Tiles (Wi-Fi split + Bluetooth split), height 44.
                let tile_h = 44.0;
                let tile_gap = 8.0;
                let tile_w = (iw - tile_gap) * 0.5;
                let chev_w = 24.0;

                let wifi_toggle = RectF {
                    x: ix,
                    y: cy,
                    width: (tile_w - chev_w).max(60.0),
                    height: tile_h,
                };
                let wifi_expand = RectF {
                    x: wifi_toggle.right(),
                    y: cy,
                    width: chev_w,
                    height: tile_h,
                };
                let bt_toggle = RectF {
                    x: wifi_expand.right() + tile_gap,
                    y: cy,
                    width: (tile_w - chev_w).max(60.0),
                    height: tile_h,
                };
                let bt_expand = RectF {
                    x: bt_toggle.right(),
                    y: cy,
                    width: chev_w,
                    height: tile_h,
                };
                cy += tile_h + 12.0;

                // Row 2: Master Volume slider (height 32, aligned icon column + clickable output chip).
                let vol_mute_btn = RectF {
                    x: ix,
                    y: cy + 3.0,
                    width: 26.0,
                    height: 26.0,
                };
                let slider_x = vol_mute_btn.right() + 10.0;
                let slider_w = (ix + iw - slider_x).max(100.0);
                let vol_label_w = 48.0;
                let vol_val_w = 42.0;
                let vol_label = RectF {
                    x: slider_x,
                    y: cy,
                    width: vol_label_w,
                    height: 15.0,
                };
                let vol_value = RectF {
                    x: slider_x + slider_w - vol_val_w,
                    y: cy,
                    width: vol_val_w,
                    height: 15.0,
                };
                let chip_x = vol_label.right() + 6.0;
                let chip_w = (vol_value.x - 6.0 - chip_x).max(60.0);
                let vol_output_chip = RectF {
                    x: chip_x,
                    y: cy - 1.5,
                    width: chip_w,
                    height: 18.0,
                };
                let vol_slider_track = RectF {
                    x: slider_x,
                    y: cy + 20.5,
                    width: slider_w,
                    height: 5.0,
                };
                let vol_slider_hit = vol_slider_track.inflated(6.0, 9.0);
                cy += 40.0;

                // Row 3: Brightness slider (aligned with Volume icon and slider_x).
                let bright_icon_rect = RectF {
                    x: ix,
                    y: cy + 3.0,
                    width: 26.0,
                    height: 26.0,
                };
                let bright_label = RectF {
                    x: slider_x,
                    y: cy,
                    width: slider_w - 46.0,
                    height: 15.0,
                };
                let bright_value = RectF {
                    x: slider_x + slider_w - 46.0,
                    y: cy,
                    width: 46.0,
                    height: 15.0,
                };
                let bright_slider_track = RectF {
                    x: slider_x,
                    y: cy + 20.5,
                    width: slider_w,
                    height: 5.0,
                };
                let bright_slider_hit = bright_slider_track.inflated(6.0, 9.0);
                cy += 44.0;

                // Row 4: Per-App Audio Mixer (strictly locked 4-column grid).
                let mixer_header = RectF {
                    x: ix,
                    y: cy,
                    width: iw,
                    height: 16.0,
                };
                cy += 20.0;
                let vis_mixer = mixer_visible_count.clamp(1, 3);
                let mut mixer_rows = Vec::with_capacity(mixer_visible_count.min(3));
                let col_icon_w = 24.0;
                let col_name_x = ix + col_icon_w + 6.0;
                let col_name_w = 102.0;
                let col_pct_w = 36.0;
                let col_pct_x = ix + iw - col_pct_w;
                let col_slider_x = col_name_x + col_name_w + 6.0;
                let col_slider_w = (col_pct_x - 6.0 - col_slider_x).max(60.0);

                for i in 0..mixer_visible_count.min(3) {
                    let ry = cy + (i as f32) * RIGHT_CONTROLS_MIXER_ROW_HEIGHT;
                    let mute_btn = RectF {
                        x: ix,
                        y: ry + 3.0,
                        width: col_icon_w,
                        height: 24.0,
                    };
                    let name_rect = RectF {
                        x: col_name_x,
                        y: ry + 2.0,
                        width: col_name_w,
                        height: 26.0,
                    };
                    let pct_rect = RectF {
                        x: col_pct_x,
                        y: ry + 2.0,
                        width: col_pct_w,
                        height: 26.0,
                    };
                    let slider_track = RectF {
                        x: col_slider_x,
                        y: ry + 12.5,
                        width: col_slider_w,
                        height: 5.0,
                    };
                    let slider_hit = slider_track.inflated(5.0, 9.0);
                    mixer_rows.push(MixerRowLayout {
                        mute_btn,
                        name_rect,
                        slider_track,
                        slider_hit,
                        pct_rect,
                    });
                }
                cy += (vis_mixer as f32) * RIGHT_CONTROLS_MIXER_ROW_HEIGHT + 12.0;

                // Row 5: Semantic Power Menu (or inline two-step confirm), height 30.
                let p_h = 30.0;
                let (
                    power_lock,
                    power_sleep,
                    power_restart,
                    power_shutdown,
                    power_confirm_label,
                    power_confirm_yes,
                    power_confirm_cancel,
                ) = if cc_power_confirm == PendingPowerConfirm::None {
                    // Proportional widths prevent truncation on "Shut down" and "Restart".
                    let gap = 6.0;
                    let avail = (iw - gap * 3.0).max(260.0);
                    let w_lock = (avail * 0.205).round();
                    let w_sleep = (avail * 0.215).round();
                    let w_restart = (avail * 0.255).round();
                    let w_shutdown = (avail - w_lock - w_sleep - w_restart).max(86.0);
                    let r0 = RectF {
                        x: ix,
                        y: cy,
                        width: w_lock,
                        height: p_h,
                    };
                    let r1 = RectF {
                        x: r0.right() + gap,
                        y: cy,
                        width: w_sleep,
                        height: p_h,
                    };
                    let r2 = RectF {
                        x: r1.right() + gap,
                        y: cy,
                        width: w_restart,
                        height: p_h,
                    };
                    let r3 = RectF {
                        x: r2.right() + gap,
                        y: cy,
                        width: w_shutdown,
                        height: p_h,
                    };
                    (
                        r0,
                        r1,
                        r2,
                        r3,
                        RectF::default(),
                        RectF::default(),
                        RectF::default(),
                    )
                } else {
                    let cancel_w = 60.0;
                    let yes_w = 68.0;
                    let cancel = RectF {
                        x: ix + iw - cancel_w,
                        y: cy,
                        width: cancel_w,
                        height: p_h,
                    };
                    let yes = RectF {
                        x: cancel.x - 6.0 - yes_w,
                        y: cy,
                        width: yes_w,
                        height: p_h,
                    };
                    let lbl = RectF {
                        x: ix,
                        y: cy,
                        width: (yes.x - 6.0 - ix).max(80.0),
                        height: p_h,
                    };
                    (
                        RectF::default(),
                        RectF::default(),
                        RectF::default(),
                        RectF::default(),
                        lbl,
                        yes,
                        cancel,
                    )
                };

                Some(RightControlsPanelLayout {
                    bounds,
                    subview: ControlCenterSubView::Main,
                    header_title,
                    collapse_btn,
                    wifi_toggle,
                    wifi_expand,
                    bt_toggle,
                    bt_expand,
                    mic_toggle,
                    settings_btn,
                    vol_mute_btn,
                    vol_label,
                    vol_output_chip,
                    vol_value,
                    vol_slider_track,
                    vol_slider_hit,
                    bright_icon_rect,
                    bright_label,
                    bright_value,
                    bright_slider_track,
                    bright_slider_hit,
                    mixer_header,
                    mixer_rows,
                    power_lock,
                    power_sleep,
                    power_restart,
                    power_shutdown,
                    power_confirm_label,
                    power_confirm_yes,
                    power_confirm_cancel,
                    ..Default::default()
                })
            }
        } else {
            None
        };

    let idle_indicator_rect = RectF {
        x: ((canvas_width - IDLE_INDICATOR_WIDTH_DIP) * 0.5).max(8.0),
        y: if unfold_down {
            3.0
        } else {
            (canvas_height - 3.0 - IDLE_INDICATOR_HEIGHT_DIP).max(0.0)
        },
        width: IDLE_INDICATOR_WIDTH_DIP,
        height: IDLE_INDICATOR_HEIGHT_DIP,
    };
    let idle_reveal_strip = RectF {
        x: 0.0,
        y: if unfold_down {
            0.0
        } else {
            (canvas_height - IDLE_REVEAL_STRIP_HEIGHT_DIP).max(0.0)
        },
        width: canvas_width,
        height: IDLE_REVEAL_STRIP_HEIGHT_DIP,
    };

    DockLayout {
        bar_position,
        row_y,
        row_height,
        left_stats_island,
        left_stats_radius: cur_stats_r,
        left_stats_expand_progress: left_stats_expand,
        left_weather_island,
        left_weather_radius: cur_weather_r,
        left_weather_expand_progress: left_weather_expand,
        left_cpu_ram_hit,
        cpu_rect,
        ram_rect,
        weather_rect,
        privacy_dot,
        caffeine_btn,
        center_island,
        center_radius: cur_center_r,
        center_expand_progress: center_expand,
        center_body_rect,
        center_divider_line,
        win_search_btn,
        win_search_divider_x,
        app_slots,
        icon_size,
        separator_x,
        right_controls_island,
        right_controls_radius: cur_controls_r,
        right_controls_expand_progress: right_controls_expand,
        right_settings_island,
        right_settings_radius: cur_settings_r,
        right_settings_expand_progress: right_settings_expand,
        volume_btn,
        brightness_btn,
        right_status_btn,
        pill_slot,
        idle_indicator_rect,
        idle_reveal_strip,
        preview_card,
        left_system_panel,
        left_weather_panel,
        right_controls_panel,
    }
}
