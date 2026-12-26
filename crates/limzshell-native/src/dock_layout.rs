use limzshell_core::models::{BottomDockLayoutMode, ShellShapeProfile, ShellSizePreset};

use crate::dock_state::{
    dock_app_slot_and_icon_size, dock_island_gap, dock_island_radius, dock_resting_height,
    DockFlyoutMode, ATTACHED_WING_WIDTH, BOTTOM_DOCK_FLOATING_MARGIN_Y, CONTROLS_FLYOUT_HEIGHT,
    CONTROLS_FLYOUT_WIDTH, FLYOUT_GAP_Y, FLYOUT_SETTLE_DIP, HOVER_PREVIEW_CARD_HEIGHT,
    HOVER_PREVIEW_CARD_WIDTH, SYSTEM_FLYOUT_HEIGHT, SYSTEM_FLYOUT_WIDTH,
};
use crate::layout::RectF;
use crate::window::{RegionRect, WINDOW_REGION_MARGIN_PX};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockHitTarget {
    #[default]
    Outside,
    LeftIslandBody,
    CaffeineButton,
    CenterIslandBody,
    AppSlot(usize),
    RightIslandBody,
    VolumeButton,
    PreviewCardBody,
    PreviewCloseButton,
    FlyoutBody,
    FlyoutWeatherRefreshButton,
    FlyoutCaffeineButton,
    FlyoutVolumeMuteButton,
    FlyoutVolumeSlider,
    FlyoutBrightnessSlider,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewCardLayout {
    pub card: RectF,
    pub title: RectF,
    pub close_btn: RectF,
    pub thumb_frame: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct SystemWeatherFlyoutLayout {
    pub card: RectF,
    pub cpu_label: RectF,
    pub cpu_bar: RectF,
    pub ram_label: RectF,
    pub ram_bar: RectF,
    pub proc_header: RectF,
    pub proc_rows: Vec<RectF>,
    pub privacy_row: RectF,
    pub weather_section: RectF,
    pub weather_refresh_btn: RectF,
    pub caffeine_btn: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct QuickControlsFlyoutLayout {
    pub card: RectF,
    pub vol_mute_btn: RectF,
    pub vol_label: RectF,
    pub vol_value: RectF,
    pub vol_slider_track: RectF,
    pub vol_slider_hit: RectF,
    pub bright_label: RectF,
    pub bright_value: RectF,
    pub bright_slider_track: RectF,
    pub bright_slider_hit: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct DockLayout {
    pub layout_mode: BottomDockLayoutMode,
    pub canvas_width: f32,
    pub row_y: f32,
    pub row_height: f32,
    pub left_island: RectF,
    pub cpu_rect: RectF,
    pub ram_rect: RectF,
    pub weather_rect: RectF,
    pub privacy_dot: RectF,
    pub caffeine_btn: RectF,
    pub center_island: RectF,
    pub app_slots: Vec<RectF>,
    pub icon_size: f32,
    pub separator_x: Option<f32>,
    pub right_island: RectF,
    pub volume_btn: RectF,
    pub fullwidth_status_rect: Option<RectF>,
    /// Transparent slot reserved for real `TopPillHost` in `TopFloatingSplit` (excluded from Dock HRGN).
    pub top_split_pill_slot: Option<RectF>,
    pub preview_card: Option<PreviewCardLayout>,
    pub system_flyout: Option<SystemWeatherFlyoutLayout>,
    pub controls_flyout: Option<QuickControlsFlyoutLayout>,
}

impl DockLayout {
    pub fn active_flyout_card(&self) -> Option<RectF> {
        self.system_flyout
            .as_ref()
            .map(|f| f.card)
            .or_else(|| self.controls_flyout.as_ref().map(|f| f.card))
    }

    pub fn top_split_pill_center_x(&self) -> Option<f32> {
        self.top_split_pill_slot.map(|r| r.x + r.width * 0.5)
    }
}

pub fn slider_ratio_from_x(lx: f32, track: RectF) -> f32 {
    if track.width <= 1.0 {
        return 0.0;
    }
    ((lx - track.x) / track.width).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_dock_layout(
    canvas_width: f32,
    canvas_height: f32,
    size: ShellSizePreset,
    scale_percent: u16,
    layout_mode: BottomDockLayoutMode,
    app_count: usize,
    separator_idx: Option<usize>,
    has_privacy_active: bool,
    live_pill_width_dip: f32,
    preview_anchor_x: Option<f32>,
    active_flyout: DockFlyoutMode,
    flyout_progress: f32,
    hide_offset_y: f32,
) -> DockLayout {
    let row_height = dock_resting_height(size, scale_percent, layout_mode);
    let gap = dock_island_gap(size, layout_mode);
    let (slot_size, icon_size) = dock_app_slot_and_icon_size(size, scale_percent, layout_mode);

    let base_y = match layout_mode {
        BottomDockLayoutMode::Floating => {
            (canvas_height - row_height - BOTTOM_DOCK_FLOATING_MARGIN_Y).max(0.0)
        }
        BottomDockLayoutMode::AttachedIsland | BottomDockLayoutMode::FullWidthBar => {
            (canvas_height - row_height).max(0.0)
        }
        BottomDockLayoutMode::TopFloatingSplit => BOTTOM_DOCK_FLOATING_MARGIN_Y,
    };

    let row_y = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        base_y - hide_offset_y
    } else {
        base_y + hide_offset_y
    };

    let pad_x = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        10.0
    } else {
        12.0
    };
    let slot_gap = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        4.0
    } else {
        6.0
    };
    let sep_w = if separator_idx.is_some() { 11.0 } else { 0.0 };

    // Left Island internal widths: CPU + RAM + Weather + optional Privacy dot + Caffeine button.
    let cpu_w = 56.0;
    let ram_w = 56.0;
    let weather_w = 58.0;
    let privacy_w = if has_privacy_active { 16.0 } else { 0.0 };
    let caff_w = 26.0;
    let left_w = pad_x * 2.0 + cpu_w + ram_w + weather_w + privacy_w + caff_w + 18.0;

    // Right Island: Volume icon + % (plus compact Battery/Clock summary only in FullWidthBar).
    let vol_w = 66.0;
    let extra_status_w = if layout_mode == BottomDockLayoutMode::FullWidthBar {
        98.0
    } else {
        0.0
    };
    let right_w = pad_x * 2.0 + vol_w + extra_status_w;

    // Center Apps Dock natural width.
    let visible_slots = app_count.min(18);
    let apps_inner_w = if visible_slots == 0 {
        48.0
    } else {
        (visible_slots as f32) * slot_size
            + ((visible_slots.saturating_sub(1)) as f32) * slot_gap
            + sep_w
    };
    let center_natural_w = pad_x * 2.0 + apps_inner_w;

    let (left_island, center_island, right_island, top_split_pill_slot) = match layout_mode {
        BottomDockLayoutMode::FullWidthBar => {
            let left = RectF {
                x: 0.0,
                y: row_y,
                width: left_w,
                height: row_height,
            };
            let right = RectF {
                x: (canvas_width - right_w).max(left.right()),
                y: row_y,
                width: right_w,
                height: row_height,
            };
            let max_center_w = (right.x - left.right() - gap * 2.0).max(80.0);
            let cw = center_natural_w.min(max_center_w);
            let cx = ((canvas_width - cw) * 0.5)
                .max(left.right() + gap)
                .min(right.x - cw - gap);
            let center = RectF {
                x: cx,
                y: row_y,
                width: cw,
                height: row_height,
            };
            (left, center, right, None)
        }
        BottomDockLayoutMode::TopFloatingSplit => {
            // Exact parity with BottomDockApp.tsx top-floating-split flex justify-center row:
            // [Left Island] [Real TopPillHost Slot] [Center Apps Dock] [Right Island]
            let edge_pad = 8.0;
            let pill_w = if live_pill_width_dip.is_finite() && live_pill_width_dip > 72.0 {
                live_pill_width_dip.clamp(120.0, 466.0)
            } else {
                188.0
            };
            let avail = (canvas_width - edge_pad * 2.0).max(320.0);
            let max_apps_w = (avail - left_w - pill_w - right_w - gap * 3.0).max(72.0);
            let cw = center_natural_w.min(max_apps_w);
            let total_w = left_w + gap + pill_w + gap + cw + gap + right_w;
            let start_x = ((canvas_width - total_w) * 0.5).max(edge_pad);

            let left = RectF {
                x: start_x,
                y: row_y,
                width: left_w,
                height: row_height,
            };
            let pill_slot = RectF {
                x: left.right() + gap,
                y: row_y,
                width: pill_w,
                height: row_height,
            };
            let center = RectF {
                x: pill_slot.right() + gap,
                y: row_y,
                width: cw,
                height: row_height,
            };
            let right = RectF {
                x: center.right() + gap,
                y: row_y,
                width: right_w,
                height: row_height,
            };
            (left, center, right, Some(pill_slot))
        }
        BottomDockLayoutMode::Floating | BottomDockLayoutMode::AttachedIsland => {
            let side_margin = if layout_mode == BottomDockLayoutMode::AttachedIsland {
                ATTACHED_WING_WIDTH + 6.0
            } else {
                12.0
            };
            let max_total = (canvas_width - side_margin * 2.0).max(320.0);
            let max_center_w = (max_total - left_w - right_w - gap * 2.0).max(84.0);
            let cw = center_natural_w.min(max_center_w);
            let total_w = left_w + gap + cw + gap + right_w;
            let start_x = ((canvas_width - total_w) * 0.5).max(side_margin);

            let left = RectF {
                x: start_x,
                y: row_y,
                width: left_w,
                height: row_height,
            };
            let center = RectF {
                x: left.right() + gap,
                y: row_y,
                width: cw,
                height: row_height,
            };
            let right = RectF {
                x: center.right() + gap,
                y: row_y,
                width: right_w,
                height: row_height,
            };
            (left, center, right, None)
        }
    };

    // Sub-rects inside Left Island.
    let mut lx = left_island.x + pad_x;
    let cpu_rect = RectF {
        x: lx,
        y: row_y,
        width: cpu_w,
        height: row_height,
    };
    lx += cpu_w + 4.0;
    let ram_rect = RectF {
        x: lx,
        y: row_y,
        width: ram_w,
        height: row_height,
    };
    lx += ram_w + 6.0;
    let weather_rect = RectF {
        x: lx,
        y: row_y,
        width: weather_w,
        height: row_height,
    };
    lx += weather_w + 4.0;
    let privacy_dot = if has_privacy_active {
        let r = RectF {
            x: lx + 3.0,
            y: row_y + (row_height - 8.0) * 0.5,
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
        x: (left_island.right() - pad_x - caff_w).max(lx),
        y: row_y + (row_height - caff_btn_h) * 0.5,
        width: caff_w,
        height: caff_btn_h,
    };

    // Sub-rects inside Center Apps Dock.
    let mut app_slots = Vec::with_capacity(visible_slots);
    let mut separator_x = None;
    let slot_y = row_y + (row_height - slot_size) * 0.5;
    let max_slot_right = center_island.right() - pad_x;
    let mut sx = center_island.x + pad_x;

    for idx in 0..visible_slots {
        if separator_idx == Some(idx) {
            if sx + sep_w + slot_size > max_slot_right + 0.5 {
                break;
            }
            separator_x = Some(sx + 5.0);
            sx += sep_w;
        }
        if sx + slot_size > max_slot_right + 0.5 {
            break;
        }
        app_slots.push(RectF {
            x: sx,
            y: slot_y,
            width: slot_size,
            height: slot_size,
        });
        sx += slot_size + slot_gap;
    }

    // Sub-rects inside Right Island (real controls only: Volume + FullWidthBar Battery/Clock).
    let vol_h = (row_height - 10.0).clamp(22.0, 30.0);
    let volume_btn = RectF {
        x: right_island.x + pad_x,
        y: row_y + (row_height - vol_h) * 0.5,
        width: vol_w,
        height: vol_h,
    };
    let fullwidth_status_rect = if layout_mode == BottomDockLayoutMode::FullWidthBar {
        Some(RectF {
            x: volume_btn.right() + 8.0,
            y: row_y,
            width: (right_island.right() - pad_x - (volume_btn.right() + 8.0)).max(60.0),
            height: row_height,
        })
    } else {
        None
    };

    let unfold_down = layout_mode == BottomDockLayoutMode::TopFloatingSplit;

    // Hover Preview Card (mutually exclusive with flyouts).
    let preview_card = if active_flyout == DockFlyoutMode::None {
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

    let settle = (1.0 - flyout_progress.clamp(0.0, 1.0)) * FLYOUT_SETTLE_DIP;

    // Expandable Left Island Flyout (System + Weather).
    let system_flyout = if active_flyout == DockFlyoutMode::SystemWeather && flyout_progress > 0.01
    {
        let fw = SYSTEM_FLYOUT_WIDTH.min((canvas_width - 16.0).max(240.0));
        let fh = SYSTEM_FLYOUT_HEIGHT.min((canvas_height - row_height - 20.0).max(180.0));
        let fx = left_island.x.clamp(8.0, (canvas_width - fw - 8.0).max(8.0));
        let fy = if unfold_down {
            (row_y + row_height + FLYOUT_GAP_Y - settle).min((canvas_height - fh - 4.0).max(4.0))
        } else {
            (row_y - fh - FLYOUT_GAP_Y + settle).max(4.0)
        };
        let card = RectF {
            x: fx,
            y: fy,
            width: fw,
            height: fh,
        };
        let ix = card.x + 14.0;
        let iw = card.width - 28.0;
        let mut cy = card.y + 12.0;

        let cpu_label = RectF {
            x: ix,
            y: cy,
            width: iw,
            height: 16.0,
        };
        cy += 18.0;
        let cpu_bar = RectF {
            x: ix,
            y: cy,
            width: iw,
            height: 6.0,
        };
        cy += 12.0;

        let ram_label = RectF {
            x: ix,
            y: cy,
            width: iw,
            height: 16.0,
        };
        cy += 18.0;
        let ram_bar = RectF {
            x: ix,
            y: cy,
            width: iw,
            height: 6.0,
        };
        cy += 14.0;

        let proc_header = RectF {
            x: ix,
            y: cy,
            width: iw,
            height: 16.0,
        };
        cy += 18.0;
        let mut proc_rows = Vec::with_capacity(5);
        for _ in 0..5 {
            proc_rows.push(RectF {
                x: ix,
                y: cy,
                width: iw,
                height: 17.0,
            });
            cy += 18.0;
        }
        cy += 6.0;

        let privacy_row = RectF {
            x: ix,
            y: cy,
            width: iw,
            height: 18.0,
        };
        cy += 24.0;

        let weather_section = RectF {
            x: ix,
            y: cy,
            width: iw - 122.0,
            height: 36.0,
        };
        let weather_refresh_btn = RectF {
            x: card.right() - 14.0 - 58.0 - 6.0 - 56.0,
            y: cy + 5.0,
            width: 56.0,
            height: 26.0,
        };
        let caffeine_btn = RectF {
            x: card.right() - 14.0 - 58.0,
            y: cy + 5.0,
            width: 58.0,
            height: 26.0,
        };

        Some(SystemWeatherFlyoutLayout {
            card,
            cpu_label,
            cpu_bar,
            ram_label,
            ram_bar,
            proc_header,
            proc_rows,
            privacy_row,
            weather_section,
            weather_refresh_btn,
            caffeine_btn,
        })
    } else {
        None
    };

    // Expandable Right Island Flyout (Quick Volume + Brightness).
    let controls_flyout = if active_flyout == DockFlyoutMode::QuickControls
        && flyout_progress > 0.01
    {
        let fw = CONTROLS_FLYOUT_WIDTH.min((canvas_width - 16.0).max(200.0));
        let fh = CONTROLS_FLYOUT_HEIGHT;
        let fx = (right_island.right() - fw).clamp(8.0, (canvas_width - fw - 8.0).max(8.0));
        let fy = if unfold_down {
            (row_y + row_height + FLYOUT_GAP_Y - settle).min((canvas_height - fh - 4.0).max(4.0))
        } else {
            (row_y - fh - FLYOUT_GAP_Y + settle).max(4.0)
        };
        let card = RectF {
            x: fx,
            y: fy,
            width: fw,
            height: fh,
        };
        let ix = card.x + 14.0;
        let iw = card.width - 28.0;

        let vol_y = card.y + 16.0;
        let vol_mute_btn = RectF {
            x: ix,
            y: vol_y + 6.0,
            width: 28.0,
            height: 28.0,
        };
        let slider_x = vol_mute_btn.right() + 10.0;
        let slider_w = (ix + iw - slider_x).max(80.0);
        let vol_label = RectF {
            x: slider_x,
            y: vol_y,
            width: slider_w - 44.0,
            height: 16.0,
        };
        let vol_value = RectF {
            x: slider_x + slider_w - 44.0,
            y: vol_y,
            width: 44.0,
            height: 16.0,
        };
        let vol_slider_track = RectF {
            x: slider_x,
            y: vol_y + 22.0,
            width: slider_w,
            height: 8.0,
        };
        let vol_slider_hit = vol_slider_track.inflated(6.0, 10.0);

        let bright_y = card.y + 72.0;
        let bright_label = RectF {
            x: ix,
            y: bright_y,
            width: iw - 56.0,
            height: 16.0,
        };
        let bright_value = RectF {
            x: ix + iw - 56.0,
            y: bright_y,
            width: 56.0,
            height: 16.0,
        };
        let bright_slider_track = RectF {
            x: ix,
            y: bright_y + 22.0,
            width: iw,
            height: 8.0,
        };
        let bright_slider_hit = bright_slider_track.inflated(6.0, 10.0);

        Some(QuickControlsFlyoutLayout {
            card,
            vol_mute_btn,
            vol_label,
            vol_value,
            vol_slider_track,
            vol_slider_hit,
            bright_label,
            bright_value,
            bright_slider_track,
            bright_slider_hit,
        })
    } else {
        None
    };

    DockLayout {
        layout_mode,
        canvas_width,
        row_y,
        row_height,
        left_island,
        cpu_rect,
        ram_rect,
        weather_rect,
        privacy_dot,
        caffeine_btn,
        center_island,
        app_slots,
        icon_size,
        separator_x,
        right_island,
        volume_btn,
        fullwidth_status_rect,
        top_split_pill_slot,
        preview_card,
        system_flyout,
        controls_flyout,
    }
}

fn rect_with_attached_wings(r: RectF, layout_mode: BottomDockLayoutMode) -> RectF {
    if layout_mode == BottomDockLayoutMode::AttachedIsland {
        RectF {
            x: r.x - ATTACHED_WING_WIDTH,
            y: r.y,
            width: r.width + ATTACHED_WING_WIDTH * 2.0,
            height: r.height,
        }
    } else {
        r
    }
}

/// Computes physical-pixel HRGN rects for `BottomDockHost`'s `SetWindowRgn`.
/// Explicitly excludes screen edges, inter-island gaps, and the `TopPillHost` slot.
pub fn compute_dock_region_rects(
    layout: &DockLayout,
    shape: ShellShapeProfile,
    fullscreen_hidden: bool,
    flyout_open: bool,
    preview_open: bool,
    scale: f32,
) -> Vec<RegionRect> {
    if fullscreen_hidden {
        return Vec::new();
    }
    let mut rects = Vec::with_capacity(6);

    if layout.layout_mode == BottomDockLayoutMode::FullWidthBar {
        let bar = RectF {
            x: 0.0,
            y: layout.row_y,
            width: layout.canvas_width,
            height: layout.row_height,
        };
        if let Some(r) = RegionRect::from_logical(bar, WINDOW_REGION_MARGIN_PX, 0.0, scale) {
            rects.push(r);
        }
    } else {
        let (top_r, bot_r) = dock_island_radius(layout.row_height, shape, layout.layout_mode);
        let corner_r = if layout.layout_mode == BottomDockLayoutMode::AttachedIsland {
            0.0
        } else {
            top_r.min(bot_r)
        };
        for island in [
            layout.left_island,
            layout.center_island,
            layout.right_island,
        ] {
            let expanded = rect_with_attached_wings(island, layout.layout_mode);
            if let Some(r) =
                RegionRect::from_logical(expanded, WINDOW_REGION_MARGIN_PX, corner_r, scale)
            {
                rects.push(r);
            }
        }
    }

    if flyout_open {
        if let Some(card) = layout.active_flyout_card() {
            if let Some(r) = RegionRect::from_logical(card, WINDOW_REGION_MARGIN_PX, 14.0, scale) {
                rects.push(r);
            }
        }
    }

    if preview_open {
        if let Some(ref preview) = layout.preview_card {
            if let Some(r) =
                RegionRect::from_logical(preview.card, WINDOW_REGION_MARGIN_PX, 12.0, scale)
            {
                rects.push(r);
            }
            // Bridge the 10 DIP vertical gap between center_island and preview card so cursor
            // travel into the preview card stays inside HRGN and never triggers WM_MOUSELEAVE.
            let bridge_y0 = preview
                .card
                .bottom()
                .min(layout.center_island.bottom())
                .min(preview.card.y.min(layout.center_island.y));
            let bridge_y1 = if preview.card.y > layout.center_island.bottom() {
                preview.card.y
            } else {
                layout.center_island.y
            };
            let bridge_top = if preview.card.y > layout.center_island.bottom() {
                layout.center_island.bottom()
            } else {
                preview.card.bottom()
            };
            let bridge_h = (bridge_y1 - bridge_top).max(0.0);
            if bridge_h > 0.5 {
                let bx0 = preview.card.x.max(layout.center_island.x);
                let bx1 = preview.card.right().min(layout.center_island.right());
                let bridge = RectF {
                    x: bx0,
                    y: bridge_top.max(bridge_y0),
                    width: (bx1 - bx0).max(24.0),
                    height: bridge_h,
                };
                if let Some(r) = RegionRect::from_logical(bridge, 1, 0.0, scale) {
                    rects.push(r);
                }
            }
        }
    }

    rects
}

/// Precision `WM_NCHITTEST` target resolution: returns `Outside` (`HTTRANSPARENT`) in all gaps
/// between islands, in the `TopPillHost` slot, and outside active flyouts / preview cards.
pub fn hit_test_dock_point(layout: &DockLayout, lx: f32, ly: f32) -> DockHitTarget {
    if let Some(ref sys) = layout.system_flyout {
        if sys.weather_refresh_btn.contains(lx, ly) {
            return DockHitTarget::FlyoutWeatherRefreshButton;
        }
        if sys.caffeine_btn.contains(lx, ly) {
            return DockHitTarget::FlyoutCaffeineButton;
        }
        if sys.card.contains(lx, ly) {
            return DockHitTarget::FlyoutBody;
        }
    }

    if let Some(ref ctrl) = layout.controls_flyout {
        if ctrl.vol_mute_btn.contains(lx, ly) {
            return DockHitTarget::FlyoutVolumeMuteButton;
        }
        if ctrl.vol_slider_hit.contains(lx, ly) {
            return DockHitTarget::FlyoutVolumeSlider;
        }
        if ctrl.bright_slider_hit.contains(lx, ly) {
            return DockHitTarget::FlyoutBrightnessSlider;
        }
        if ctrl.card.contains(lx, ly) {
            return DockHitTarget::FlyoutBody;
        }
    }

    if let Some(ref preview) = layout.preview_card {
        if preview.close_btn.contains(lx, ly) {
            return DockHitTarget::PreviewCloseButton;
        }
        if preview.card.contains(lx, ly) {
            return DockHitTarget::PreviewCardBody;
        }
    }

    if layout.layout_mode == BottomDockLayoutMode::FullWidthBar {
        if ly >= layout.row_y && ly <= layout.row_y + layout.row_height {
            if layout.caffeine_btn.contains(lx, ly) {
                return DockHitTarget::CaffeineButton;
            }
            if layout.volume_btn.contains(lx, ly) {
                return DockHitTarget::VolumeButton;
            }
            for (idx, slot) in layout.app_slots.iter().enumerate() {
                if slot.contains(lx, ly) {
                    return DockHitTarget::AppSlot(idx);
                }
            }
            if layout.left_island.contains(lx, ly) {
                return DockHitTarget::LeftIslandBody;
            }
            if layout.right_island.contains(lx, ly) {
                return DockHitTarget::RightIslandBody;
            }
            return DockHitTarget::CenterIslandBody;
        }
        return DockHitTarget::Outside;
    }

    if layout.caffeine_btn.contains(lx, ly) {
        return DockHitTarget::CaffeineButton;
    }
    if rect_with_attached_wings(layout.left_island, layout.layout_mode).contains(lx, ly) {
        return DockHitTarget::LeftIslandBody;
    }

    for (idx, slot) in layout.app_slots.iter().enumerate() {
        if slot.contains(lx, ly) {
            return DockHitTarget::AppSlot(idx);
        }
    }
    if rect_with_attached_wings(layout.center_island, layout.layout_mode).contains(lx, ly) {
        return DockHitTarget::CenterIslandBody;
    }

    if layout.volume_btn.contains(lx, ly) {
        return DockHitTarget::VolumeButton;
    }
    if rect_with_attached_wings(layout.right_island, layout.layout_mode).contains(lx, ly) {
        return DockHitTarget::RightIslandBody;
    }

    DockHitTarget::Outside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_and_attached_gaps_hit_test_as_transparent_outside() {
        let layout = compute_dock_layout(
            1380.0,
            360.0,
            ShellSizePreset::Default,
            100,
            BottomDockLayoutMode::Floating,
            4,
            Some(2),
            true,
            188.0,
            None,
            DockFlyoutMode::None,
            0.0,
            0.0,
        );
        let mid_y = layout.row_y + layout.row_height * 0.5;
        let gap_x = (layout.left_island.right() + layout.center_island.x) * 0.5;
        assert_eq!(
            hit_test_dock_point(&layout, gap_x, mid_y),
            DockHitTarget::Outside
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.caffeine_btn.x + 5.0,
                layout.caffeine_btn.y + 5.0
            ),
            DockHitTarget::CaffeineButton
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.volume_btn.x + 5.0,
                layout.volume_btn.y + 5.0
            ),
            DockHitTarget::VolumeButton
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.app_slots[0].x + 5.0,
                layout.app_slots[0].y + 5.0
            ),
            DockHitTarget::AppSlot(0)
        );
    }

    #[test]
    fn top_floating_split_centers_combined_row_and_displaces_siblings_without_overlap() {
        for pill_w in [180.0_f32, 304.0, 440.0] {
            let layout = compute_dock_layout(
                1920.0,
                360.0,
                ShellSizePreset::Default,
                100,
                BottomDockLayoutMode::TopFloatingSplit,
                8,
                Some(4),
                false,
                pill_w,
                None,
                DockFlyoutMode::None,
                0.0,
                0.0,
            );
            let pill = layout.top_split_pill_slot.expect("pill slot");
            assert!(layout.left_island.x >= 8.0);
            assert!(layout.right_island.right() <= 1912.0);
            assert!(layout.left_island.right() < pill.x);
            assert!(pill.right() < layout.center_island.x);
            assert!(layout.center_island.right() < layout.right_island.x);

            // Combined row must be visually centered on screen.
            let row_center = (layout.left_island.x + layout.right_island.right()) * 0.5;
            assert!((row_center - 960.0).abs() <= 1.0);
        }
    }

    #[test]
    fn dock_region_rects_exclude_outer_edges_gaps_and_pill_slot_but_include_flyouts() {
        let layout = compute_dock_layout(
            1920.0,
            360.0,
            ShellSizePreset::Default,
            100,
            BottomDockLayoutMode::TopFloatingSplit,
            5,
            None,
            false,
            200.0,
            None,
            DockFlyoutMode::SystemWeather,
            1.0,
            0.0,
        );
        let rects =
            compute_dock_region_rects(&layout, ShellShapeProfile::Pill, false, true, false, 1.0);
        // Far top-left (New Chat) and far top-right (Min/Max/Close) must be OUTSIDE HRGN.
        assert!(!rects.iter().any(|r| r.contains_px(20, 20)));
        assert!(!rects.iter().any(|r| r.contains_px(1890, 20)));
        // TopPillHost slot must be OUTSIDE BottomDockHost HRGN.
        let pill = layout.top_split_pill_slot.expect("pill slot");
        assert!(!rects
            .iter()
            .any(|r| r.contains_px((pill.x + pill.width * 0.5) as i32, 20)));
        // Left island and open SystemWeather flyout must be INSIDE HRGN.
        assert!(rects
            .iter()
            .any(|r| r.contains_px((layout.left_island.x + 20.0) as i32, 20)));
        let fly = layout.system_flyout.as_ref().expect("flyout open");
        assert!(rects
            .iter()
            .any(|r| r.contains_px((fly.card.x + 40.0) as i32, (fly.card.y + 40.0) as i32)));
        // Downward unfold in TopFloatingSplit.
        assert!(fly.card.y > layout.row_y + layout.row_height);
    }

    #[test]
    fn flyout_and_preview_unfold_upward_in_floating_and_downward_in_top_split() {
        let top = compute_dock_layout(
            1920.0,
            360.0,
            ShellSizePreset::Default,
            100,
            BottomDockLayoutMode::TopFloatingSplit,
            3,
            None,
            false,
            188.0,
            Some(1200.0),
            DockFlyoutMode::None,
            0.0,
            0.0,
        );
        let top_prev = top.preview_card.expect("top preview");
        assert!(top_prev.card.y > top.row_y + top.row_height);

        let bot = compute_dock_layout(
            1380.0,
            360.0,
            ShellSizePreset::Default,
            100,
            BottomDockLayoutMode::Floating,
            3,
            None,
            false,
            188.0,
            None,
            DockFlyoutMode::QuickControls,
            1.0,
            0.0,
        );
        let bot_ctrl = bot.controls_flyout.expect("bottom controls flyout");
        assert!(bot_ctrl.card.bottom() < bot.row_y);
    }
}
