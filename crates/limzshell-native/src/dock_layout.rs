use limzshell_core::models::{BottomDockLayoutMode, ShellShapeProfile, ShellSizePreset};

use crate::dock_state::{
    dock_app_slot_and_icon_size, dock_island_gap, dock_island_radius, dock_resting_height,
    right_controls_target_height, ControlCenterSubView, DockExpandMode, PendingPowerConfirm,
    ATTACHED_WING_WIDTH, BOTTOM_DOCK_FLOATING_MARGIN_Y, FLYOUT_GAP_Y, HOVER_PREVIEW_CARD_HEIGHT,
    HOVER_PREVIEW_CARD_WIDTH, LEFT_SYSTEM_EXPAND_HEIGHT, LEFT_SYSTEM_EXPAND_WIDTH,
    LEFT_WEATHER_EXPAND_HEIGHT, LEFT_WEATHER_EXPAND_WIDTH, MORPH_CONTENT_SETTLE_DIP,
    RIGHT_CONTROLS_EXPAND_WIDTH, RIGHT_CONTROLS_MIXER_ROW_HEIGHT,
};
use crate::layout::RectF;
use crate::window::{RegionRect, WINDOW_REGION_MARGIN_PX};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockHitTarget {
    #[default]
    Outside,
    LeftIslandBody,
    LeftCpuRamHit,
    LeftWeatherHit,
    LeftCaffeineHit,
    CenterIslandBody,
    AppSlot(usize),
    RightIslandBody,
    RightVolumeHit,
    RightBrightnessHit,
    RightStatusHit,
    PreviewCardBody,
    PreviewCloseButton,
    PanelCollapseButton,
    LeftTabSystem,
    LeftTabWeather,
    LeftSystemCaffeineButton,
    LeftWeatherRefreshButton,
    RightControlsMuteButton,
    RightControlsVolumeSlider,
    RightControlsBrightnessSlider,
    CcWifiToggle,
    CcWifiExpand,
    CcBtToggle,
    CcBtExpand,
    CcMicToggle,
    CcSettingsButton,
    CcAppMute(usize),
    CcAppSlider(usize),
    CcPowerLock,
    CcPowerSleep,
    CcPowerRestart,
    CcPowerShutdown,
    CcPowerConfirmYes,
    CcPowerConfirmCancel,
    CcSubViewBack,
    CcSubViewScan,
    CcSubViewRow(usize),
}

#[derive(Debug, Clone, Default)]
pub struct PreviewCardLayout {
    pub card: RectF,
    pub title: RectF,
    pub close_btn: RectF,
    pub thumb_frame: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct LeftSystemPanelLayout {
    pub bounds: RectF,
    pub header_title: RectF,
    pub tab_weather_btn: RectF,
    pub collapse_btn: RectF,
    pub cpu_card: RectF,
    pub cpu_bar: RectF,
    pub ram_card: RectF,
    pub ram_bar: RectF,
    pub proc_header: RectF,
    pub proc_rows: Vec<RectF>,
    pub mic_chip: RectF,
    pub cam_chip: RectF,
    pub caffeine_btn: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct LeftWeatherPanelLayout {
    pub bounds: RectF,
    pub header_city: RectF,
    pub tab_system_btn: RectF,
    pub refresh_btn: RectF,
    pub collapse_btn: RectF,
    pub icon_rect: RectF,
    pub temp_rect: RectF,
    pub condition_rect: RectF,
    pub detail_rect: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct MixerRowLayout {
    pub mute_btn: RectF,
    pub name_rect: RectF,
    pub slider_track: RectF,
    pub slider_hit: RectF,
    pub pct_rect: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct RightControlsPanelLayout {
    pub bounds: RectF,
    pub subview: ControlCenterSubView,
    pub header_title: RectF,
    pub collapse_btn: RectF,
    // Main view controls:
    pub wifi_toggle: RectF,
    pub wifi_expand: RectF,
    pub bt_toggle: RectF,
    pub bt_expand: RectF,
    pub mic_toggle: RectF,
    pub settings_btn: RectF,
    pub vol_mute_btn: RectF,
    pub vol_label: RectF,
    pub vol_value: RectF,
    pub vol_slider_track: RectF,
    pub vol_slider_hit: RectF,
    pub bright_icon_rect: RectF,
    pub bright_label: RectF,
    pub bright_value: RectF,
    pub bright_slider_track: RectF,
    pub bright_slider_hit: RectF,
    pub mixer_header: RectF,
    pub mixer_rows: Vec<MixerRowLayout>,
    pub power_lock: RectF,
    pub power_sleep: RectF,
    pub power_restart: RectF,
    pub power_shutdown: RectF,
    pub power_confirm_label: RectF,
    pub power_confirm_yes: RectF,
    pub power_confirm_cancel: RectF,
    // Subview (Wi-Fi / Bluetooth list):
    pub subview_back: RectF,
    pub subview_title: RectF,
    pub subview_scan: RectF,
    pub subview_rows: Vec<RectF>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct IslandMorphState {
    pub left_expand: f32,
    pub left_width: f32,
    pub left_height: f32,
    pub left_radius: f32,
    pub right_expand: f32,
    pub right_width: f32,
    pub right_height: f32,
    pub right_radius: f32,
}

#[derive(Debug, Clone, Default)]
pub struct DockLayout {
    pub layout_mode: BottomDockLayoutMode,
    pub canvas_width: f32,
    pub row_y: f32,
    pub row_height: f32,
    pub left_island: RectF,
    pub left_radius: f32,
    pub left_expand_progress: f32,
    pub left_cpu_ram_hit: RectF,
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
    pub right_radius: f32,
    pub right_expand_progress: f32,
    pub volume_btn: RectF,
    pub brightness_btn: RectF,
    pub right_status_btn: RectF,
    pub fullwidth_status_rect: Option<RectF>,
    /// Transparent slot reserved for real `TopPillHost` in `TopFloatingSplit` (excluded from Dock HRGN).
    pub top_split_pill_slot: Option<RectF>,
    pub preview_card: Option<PreviewCardLayout>,
    pub left_system_panel: Option<LeftSystemPanelLayout>,
    pub left_weather_panel: Option<LeftWeatherPanelLayout>,
    pub right_controls_panel: Option<RightControlsPanelLayout>,
}

impl DockLayout {
    pub fn active_expanded_rect(&self, mode: DockExpandMode) -> Option<RectF> {
        match mode {
            DockExpandMode::LeftSystem | DockExpandMode::LeftWeather => Some(self.left_island),
            DockExpandMode::RightControls => Some(self.right_island),
            DockExpandMode::None => None,
        }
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

pub fn dock_expanded_capsule_radius(shape: ShellShapeProfile) -> f32 {
    match shape {
        ShellShapeProfile::Pill => 20.0,
        ShellShapeProfile::Squircle => 16.0,
        ShellShapeProfile::Sharp => 8.0,
    }
}

/// Returns resting `(left_width, right_width)` in DIPs for the given layout mode and privacy state.
pub fn dock_resting_island_widths(
    layout_mode: BottomDockLayoutMode,
    has_privacy_active: bool,
) -> (f32, f32) {
    let pad_x = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        10.0
    } else {
        12.0
    };
    let cpu_w = 54.0;
    let ram_w = 54.0;
    let weather_w = 58.0;
    let privacy_w = if has_privacy_active { 14.0 } else { 0.0 };
    let caff_w = 26.0;
    let left_w = pad_x * 2.0 + cpu_w + ram_w + weather_w + privacy_w + caff_w + 18.0;

    // Right Island: Volume + Brightness + compact Wi-Fi/BT indicators (+ Battery/Clock in FullWidthBar).
    let vol_w = 58.0;
    let bright_w = 56.0;
    let status_icons_w = 38.0;
    let extra_status_w = if layout_mode == BottomDockLayoutMode::FullWidthBar {
        94.0
    } else {
        0.0
    };
    let right_w = pad_x * 2.0 + vol_w + bright_w + status_icons_w + 12.0 + extra_status_w;
    (left_w, right_w)
}

#[allow(clippy::too_many_arguments)]
pub fn dock_target_island_metrics(
    expand_mode: DockExpandMode,
    cc_subview: ControlCenterSubView,
    mixer_count: usize,
    size: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    layout_mode: BottomDockLayoutMode,
    has_privacy_active: bool,
    canvas_width: f32,
    canvas_height: f32,
) -> ((f32, f32, f32), (f32, f32, f32)) {
    let row_h = dock_resting_height(size, scale_percent, layout_mode);
    let (rest_left_w, rest_right_w) = dock_resting_island_widths(layout_mode, has_privacy_active);
    let (top_r, bot_r) = dock_island_radius(row_h, shape, layout_mode);
    let rest_r = if layout_mode == BottomDockLayoutMode::FullWidthBar {
        0.0
    } else if layout_mode == BottomDockLayoutMode::AttachedIsland {
        top_r
    } else {
        top_r.min(bot_r)
    };
    let exp_r = dock_expanded_capsule_radius(shape);
    let max_w = (canvas_width - 16.0).max(220.0);
    let max_h = (canvas_height - BOTTOM_DOCK_FLOATING_MARGIN_Y - 8.0).max(row_h);

    let left_target = match expand_mode {
        DockExpandMode::LeftSystem => (
            LEFT_SYSTEM_EXPAND_WIDTH.min(max_w),
            LEFT_SYSTEM_EXPAND_HEIGHT.min(max_h),
            exp_r,
        ),
        DockExpandMode::LeftWeather => (
            LEFT_WEATHER_EXPAND_WIDTH.min(max_w),
            LEFT_WEATHER_EXPAND_HEIGHT.min(max_h),
            exp_r,
        ),
        _ => (rest_left_w, row_h, rest_r),
    };

    let right_target = match expand_mode {
        DockExpandMode::RightControls => (
            RIGHT_CONTROLS_EXPAND_WIDTH.min(max_w),
            right_controls_target_height(cc_subview, mixer_count).min(max_h),
            exp_r,
        ),
        _ => (rest_right_w, row_h, rest_r),
    };

    (left_target, right_target)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_dock_layout(
    canvas_width: f32,
    canvas_height: f32,
    size: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    layout_mode: BottomDockLayoutMode,
    app_count: usize,
    separator_idx: Option<usize>,
    has_privacy_active: bool,
    live_pill_width_dip: f32,
    preview_anchor_x: Option<f32>,
    expand_mode: DockExpandMode,
    cc_subview: ControlCenterSubView,
    cc_power_confirm: PendingPowerConfirm,
    mixer_visible_count: usize,
    subview_visible_count: usize,
    morph: IslandMorphState,
    hide_offset_y: f32,
    center_overlay_live_width_dip: Option<f32>,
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

    let unfold_down = layout_mode == BottomDockLayoutMode::TopFloatingSplit;
    let row_y = if unfold_down {
        base_y - hide_offset_y
    } else {
        base_y + hide_offset_y
    };

    let pad_x = if unfold_down { 10.0 } else { 12.0 };
    let slot_gap = if unfold_down { 4.0 } else { 6.0 };
    let sep_w = if separator_idx.is_some() { 11.0 } else { 0.0 };

    let (rest_left_w, rest_right_w) = dock_resting_island_widths(layout_mode, has_privacy_active);
    let (top_r, bot_r) = dock_island_radius(row_height, shape, layout_mode);
    let rest_r = if layout_mode == BottomDockLayoutMode::FullWidthBar {
        0.0
    } else if layout_mode == BottomDockLayoutMode::AttachedIsland {
        top_r
    } else {
        top_r.min(bot_r)
    };

    let left_expand = morph.left_expand.clamp(0.0, 1.0);
    let right_expand = morph.right_expand.clamp(0.0, 1.0);

    let cur_left_w = if morph.left_width > 1.0 {
        morph.left_width.max(rest_left_w.min(morph.left_width))
    } else {
        rest_left_w
    };
    let cur_left_h = if morph.left_height > 1.0 {
        morph.left_height.max(row_height)
    } else {
        row_height
    };
    let cur_left_r = if morph.left_radius > 0.0 {
        morph.left_radius
    } else {
        rest_r
    };

    let cur_right_w = if morph.right_width > 1.0 {
        morph.right_width.max(rest_right_w.min(morph.right_width))
    } else {
        rest_right_w
    };
    let cur_right_h = if morph.right_height > 1.0 {
        morph.right_height.max(row_height)
    } else {
        row_height
    };
    let cur_right_r = if morph.right_radius > 0.0 {
        morph.right_radius
    } else {
        rest_r
    };

    // Anchor Y: TopFloatingSplit locks top edge at `row_y` (grows downward);
    // bottom modes lock bottom edge at `row_y + row_height` (grows upward).
    let left_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_left_h).max(4.0)
    };
    let right_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_right_h).max(4.0)
    };

    let visible_slots = app_count.min(18);
    let apps_inner_w = if visible_slots == 0 {
        48.0
    } else {
        (visible_slots as f32) * slot_size
            + ((visible_slots.saturating_sub(1)) as f32) * slot_gap
            + sep_w
    };
    let center_natural_w = pad_x * 2.0 + apps_inner_w;
    let overlay_center_w = center_overlay_live_width_dip.filter(|w| w.is_finite() && *w > 1.0);

    let (left_island, center_island, right_island, top_split_pill_slot) = match layout_mode {
        BottomDockLayoutMode::FullWidthBar => {
            let lw = cur_left_w.min((canvas_width - 16.0).max(180.0));
            let rw = cur_right_w.min((canvas_width - 16.0).max(180.0));
            let left = RectF {
                x: if left_expand > 0.01 {
                    8.0 * left_expand
                } else {
                    0.0
                },
                y: left_y,
                width: lw,
                height: cur_left_h,
            };
            let right_x = if right_expand > 0.01 {
                (canvas_width - rw - 8.0 * right_expand).max(left.right() + gap)
            } else {
                (canvas_width - rw).max(left.right())
            };
            let right = RectF {
                x: right_x,
                y: right_y,
                width: rw,
                height: cur_right_h,
            };
            let (cx, cw) = if let Some(ov_w) = overlay_center_w {
                let cw = ov_w.clamp(64.0, (canvas_width - 16.0).max(64.0));
                let cx = ((canvas_width - cw) * 0.5).clamp(8.0, (canvas_width - 8.0 - cw).max(8.0));
                (cx, cw)
            } else {
                let max_center_w = (right.x - left.right() - gap * 2.0).max(72.0);
                let cw = center_natural_w.min(max_center_w);
                let cx = ((canvas_width - cw) * 0.5)
                    .max(left.right() + gap)
                    .min((right.x - cw - gap).max(left.right() + gap));
                (cx, cw)
            };
            let center = RectF {
                x: cx,
                y: row_y,
                width: cw,
                height: row_height,
            };
            (left, center, right, None)
        }
        BottomDockLayoutMode::TopFloatingSplit => {
            let edge_pad = 8.0;
            let pill_w = if live_pill_width_dip.is_finite() && live_pill_width_dip > 72.0 {
                live_pill_width_dip.clamp(120.0, 466.0)
            } else {
                188.0
            };
            let avail = (canvas_width - edge_pad * 2.0).max(320.0);
            let lw = cur_left_w.min((avail - pill_w - 160.0).max(160.0));
            let rw = cur_right_w.min((avail - pill_w - 160.0).max(160.0));
            let max_apps_w = (avail - lw - pill_w - rw - gap * 3.0).max(64.0);
            let cw = if let Some(ov_w) = overlay_center_w {
                ov_w.clamp(64.0, (canvas_width - edge_pad * 2.0).max(64.0))
            } else {
                center_natural_w.min(max_apps_w)
            };
            let total_w = lw + gap + pill_w + gap + cw + gap + rw;
            let start_x = ((canvas_width - total_w) * 0.5).max(edge_pad);

            let left = RectF {
                x: start_x,
                y: left_y,
                width: lw,
                height: cur_left_h,
            };
            let pill_slot = RectF {
                x: left.right() + gap,
                y: row_y,
                width: pill_w,
                height: row_height,
            };
            let center_x = if overlay_center_w.is_some() {
                (pill_slot.right() + gap).min((canvas_width - edge_pad - cw).max(edge_pad))
            } else {
                pill_slot.right() + gap
            };
            let center = RectF {
                x: center_x,
                y: row_y,
                width: cw,
                height: row_height,
            };
            let right_x = if overlay_center_w.is_some() {
                (center.right() + gap).min((canvas_width - edge_pad - rw).max(edge_pad))
            } else {
                (center.right() + gap).min((canvas_width - edge_pad - rw).max(center.right() + gap))
            };
            let right = RectF {
                x: right_x,
                y: right_y,
                width: rw,
                height: cur_right_h,
            };
            (left, center, right, Some(pill_slot))
        }
        BottomDockLayoutMode::Floating | BottomDockLayoutMode::AttachedIsland => {
            let side_margin = if layout_mode == BottomDockLayoutMode::AttachedIsland {
                ATTACHED_WING_WIDTH + 6.0
            } else {
                8.0
            };
            let max_total = (canvas_width - side_margin * 2.0).max(320.0);
            let lw = cur_left_w.min((max_total - 180.0).max(160.0));
            let rw = cur_right_w.min((max_total - 180.0).max(160.0));
            if let Some(ov_w) = overlay_center_w {
                let cw = ov_w.clamp(64.0, (canvas_width - 16.0).max(64.0));
                let total_w = lw + gap + cw + gap + rw;
                let ideal_start = (canvas_width - total_w) * 0.5;
                let center_x =
                    (ideal_start + lw + gap).clamp(8.0, (canvas_width - 8.0 - cw).max(8.0));
                let left_x = (center_x - gap - lw).max(side_margin);
                let right_x =
                    (center_x + cw + gap).min((canvas_width - side_margin - rw).max(side_margin));
                let left = RectF {
                    x: left_x,
                    y: left_y,
                    width: lw,
                    height: cur_left_h,
                };
                let center = RectF {
                    x: center_x,
                    y: row_y,
                    width: cw,
                    height: row_height,
                };
                let right = RectF {
                    x: right_x,
                    y: right_y,
                    width: rw,
                    height: cur_right_h,
                };
                (left, center, right, None)
            } else {
                let max_center_w = (max_total - lw - rw - gap * 2.0).max(72.0);
                let cw = center_natural_w.min(max_center_w);
                let total_w = lw + gap + cw + gap + rw;
                let start_x = ((canvas_width - total_w) * 0.5).max(side_margin);

                let left = RectF {
                    x: start_x,
                    y: left_y,
                    width: lw,
                    height: cur_left_h,
                };
                let center = RectF {
                    x: left.right() + gap,
                    y: row_y,
                    width: cw,
                    height: row_height,
                };
                let right = RectF {
                    x: center.right() + gap,
                    y: right_y,
                    width: rw,
                    height: cur_right_h,
                };
                (left, center, right, None)
            }
        }
    };

    // Resting sub-rects inside Left Island (valid when resting or cross-fading).
    let cpu_w = 54.0;
    let ram_w = 54.0;
    let weather_w = 58.0;
    let privacy_w = if has_privacy_active { 14.0 } else { 0.0 };
    let caff_w = 26.0;
    let rest_left_y = if unfold_down {
        left_island.y
    } else {
        left_island.bottom() - row_height
    };
    let mut lx = left_island.x + pad_x;
    let cpu_rect = RectF {
        x: lx,
        y: rest_left_y,
        width: cpu_w,
        height: row_height,
    };
    lx += cpu_w + 4.0;
    let ram_rect = RectF {
        x: lx,
        y: rest_left_y,
        width: ram_w,
        height: row_height,
    };
    let left_cpu_ram_hit = RectF {
        x: cpu_rect.x - 4.0,
        y: rest_left_y + 4.0,
        width: (ram_rect.right() - cpu_rect.x) + 8.0,
        height: (row_height - 8.0).max(20.0),
    };
    lx += ram_w + 6.0;
    let weather_rect = RectF {
        x: lx,
        y: rest_left_y + 4.0,
        width: weather_w,
        height: (row_height - 8.0).max(20.0),
    };
    lx += weather_w + 4.0;
    let privacy_dot = if has_privacy_active {
        let r = RectF {
            x: lx + 3.0,
            y: rest_left_y + (row_height - 8.0) * 0.5,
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
        y: rest_left_y + (row_height - caff_btn_h) * 0.5,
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

    // Resting sub-rects inside Right Island: Volume + Brightness + Wi-Fi/BT status icons.
    let rest_right_y = if unfold_down {
        right_island.y
    } else {
        right_island.bottom() - row_height
    };
    let ctrl_h = (row_height - 10.0).clamp(22.0, 30.0);
    let ctrl_y = rest_right_y + (row_height - ctrl_h) * 0.5;
    let vol_w = 58.0;
    let bright_w = 56.0;
    let status_icons_w = 38.0;

    let volume_btn = RectF {
        x: right_island.x + pad_x,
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
    let fullwidth_status_rect = if layout_mode == BottomDockLayoutMode::FullWidthBar {
        Some(RectF {
            x: right_status_btn.right() + 8.0,
            y: rest_right_y,
            width: (right_island.right() - pad_x - (right_status_btn.right() + 8.0)).max(60.0),
            height: row_height,
        })
    } else {
        None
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

    let left_settle =
        (1.0 - left_expand) * MORPH_CONTENT_SETTLE_DIP * if unfold_down { -1.0 } else { 1.0 };
    let right_settle =
        (1.0 - right_expand) * MORPH_CONTENT_SETTLE_DIP * if unfold_down { -1.0 } else { 1.0 };

    // In-place expanded LeftSystem panel inside `left_island`.
    let left_system_panel = if expand_mode == DockExpandMode::LeftSystem && left_expand > 0.05 {
        let bounds = left_island;
        let ix = bounds.x + 14.0;
        let iw = (bounds.width - 28.0).max(160.0);
        let mut cy = bounds.y + 14.0 + left_settle;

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

        // Top Processes header + 5 rows.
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
            proc_rows,
            mic_chip,
            cam_chip,
            caffeine_btn,
        })
    } else {
        None
    };

    // In-place expanded LeftWeather panel inside `left_island`.
    let left_weather_panel = if expand_mode == DockExpandMode::LeftWeather && left_expand > 0.05 {
        let bounds = left_island;
        let ix = bounds.x + 14.0;
        let iw = (bounds.width - 28.0).max(160.0);
        let mut cy = bounds.y + 14.0 + left_settle;

        // Unified header bar: map-pin + city | System pill + Refresh + Collapse.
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
        cy += 36.0;

        // Hero temperature + condition on left, recessed weather vector icon on right (height 64).
        let icon_rect = RectF {
            x: ix + iw - 52.0,
            y: cy + 6.0,
            width: 52.0,
            height: 52.0,
        };
        let temp_rect = RectF {
            x: ix,
            y: cy + 2.0,
            width: (icon_rect.x - 10.0 - ix).max(80.0),
            height: 36.0,
        };
        let condition_rect = RectF {
            x: ix,
            y: cy + 40.0,
            width: (icon_rect.x - 10.0 - ix).max(80.0),
            height: 18.0,
        };
        cy += 76.0;

        // Footer detail row (height 26 -> ends at y + 152, bottom pad = 14).
        let detail_rect = RectF {
            x: ix,
            y: cy,
            width: iw,
            height: 26.0,
        };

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
        })
    } else {
        None
    };

    // In-place expanded RightControls panel inside `right_island`.
    let right_controls_panel =
        if expand_mode == DockExpandMode::RightControls && right_expand > 0.05 {
            let bounds = right_island;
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

                // Row 2: Master Volume slider (height 32, aligned icon column).
                let vol_mute_btn = RectF {
                    x: ix,
                    y: cy + 3.0,
                    width: 26.0,
                    height: 26.0,
                };
                let slider_x = vol_mute_btn.right() + 10.0;
                let slider_w = (ix + iw - slider_x).max(100.0);
                let vol_label = RectF {
                    x: slider_x,
                    y: cy,
                    width: slider_w - 46.0,
                    height: 15.0,
                };
                let vol_value = RectF {
                    x: slider_x + slider_w - 46.0,
                    y: cy,
                    width: 46.0,
                    height: 15.0,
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

    DockLayout {
        layout_mode,
        canvas_width,
        row_y,
        row_height,
        left_island,
        left_radius: cur_left_r,
        left_expand_progress: left_expand,
        left_cpu_ram_hit,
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
        right_radius: cur_right_r,
        right_expand_progress: right_expand,
        volume_btn,
        brightness_btn,
        right_status_btn,
        fullwidth_status_rect,
        top_split_pill_slot,
        preview_card,
        left_system_panel,
        left_weather_panel,
        right_controls_panel,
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
/// Follows morphed capsules directly with zero dead gap and preserves cross-process click-through.
pub fn compute_dock_region_rects(
    layout: &DockLayout,
    shape: ShellShapeProfile,
    fullscreen_hidden: bool,
    preview_open: bool,
    center_dock_suspended: bool,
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
        if layout.left_expand_progress > 0.01 {
            if let Some(r) = RegionRect::from_logical(
                layout.left_island,
                WINDOW_REGION_MARGIN_PX,
                layout.left_radius,
                scale,
            ) {
                rects.push(r);
            }
        }
        if layout.right_expand_progress > 0.01 {
            if let Some(r) = RegionRect::from_logical(
                layout.right_island,
                WINDOW_REGION_MARGIN_PX,
                layout.right_radius,
                scale,
            ) {
                rects.push(r);
            }
        }
    } else {
        let (top_r, bot_r) = dock_island_radius(layout.row_height, shape, layout.layout_mode);
        let center_corner = if layout.layout_mode == BottomDockLayoutMode::AttachedIsland {
            0.0
        } else {
            top_r.min(bot_r)
        };
        let left_corner = if layout.layout_mode == BottomDockLayoutMode::AttachedIsland {
            0.0
        } else {
            layout.left_radius
        };
        let right_corner = if layout.layout_mode == BottomDockLayoutMode::AttachedIsland {
            0.0
        } else {
            layout.right_radius
        };

        for (is_center, island, corner_r) in [
            (false, layout.left_island, left_corner),
            (true, layout.center_island, center_corner),
            (false, layout.right_island, right_corner),
        ] {
            if is_center && center_dock_suspended {
                continue;
            }
            let expanded = rect_with_attached_wings(island, layout.layout_mode);
            if let Some(r) =
                RegionRect::from_logical(expanded, WINDOW_REGION_MARGIN_PX, corner_r, scale)
            {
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
                    y: bridge_top,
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
/// between islands, in the `TopPillHost` slot, and outside morphed capsules / preview cards.
pub fn hit_test_dock_point(layout: &DockLayout, lx: f32, ly: f32) -> DockHitTarget {
    if let Some(ref sys) = layout.left_system_panel {
        if sys.collapse_btn.contains(lx, ly) {
            return DockHitTarget::PanelCollapseButton;
        }
        if sys.tab_weather_btn.contains(lx, ly) {
            return DockHitTarget::LeftTabWeather;
        }
        if sys.caffeine_btn.contains(lx, ly) {
            return DockHitTarget::LeftSystemCaffeineButton;
        }
        if sys.bounds.contains(lx, ly) {
            return DockHitTarget::LeftIslandBody;
        }
    }

    if let Some(ref wx) = layout.left_weather_panel {
        if wx.collapse_btn.contains(lx, ly) {
            return DockHitTarget::PanelCollapseButton;
        }
        if wx.tab_system_btn.contains(lx, ly) {
            return DockHitTarget::LeftTabSystem;
        }
        if wx.refresh_btn.contains(lx, ly) {
            return DockHitTarget::LeftWeatherRefreshButton;
        }
        if wx.bounds.contains(lx, ly) {
            return DockHitTarget::LeftIslandBody;
        }
    }

    if let Some(ref ctrl) = layout.right_controls_panel {
        if ctrl.collapse_btn.contains(lx, ly) {
            return DockHitTarget::PanelCollapseButton;
        }
        if ctrl.subview != ControlCenterSubView::Main {
            if ctrl.subview_back.contains(lx, ly) {
                return DockHitTarget::CcSubViewBack;
            }
            if ctrl.subview_scan.width > 0.0 && ctrl.subview_scan.contains(lx, ly) {
                return DockHitTarget::CcSubViewScan;
            }
            for (idx, row) in ctrl.subview_rows.iter().enumerate() {
                if row.contains(lx, ly) {
                    return DockHitTarget::CcSubViewRow(idx);
                }
            }
            if ctrl.bounds.contains(lx, ly) {
                return DockHitTarget::RightIslandBody;
            }
        } else {
            if ctrl.wifi_toggle.contains(lx, ly) {
                return DockHitTarget::CcWifiToggle;
            }
            if ctrl.wifi_expand.contains(lx, ly) {
                return DockHitTarget::CcWifiExpand;
            }
            if ctrl.bt_toggle.contains(lx, ly) {
                return DockHitTarget::CcBtToggle;
            }
            if ctrl.bt_expand.contains(lx, ly) {
                return DockHitTarget::CcBtExpand;
            }
            if ctrl.mic_toggle.contains(lx, ly) {
                return DockHitTarget::CcMicToggle;
            }
            if ctrl.settings_btn.contains(lx, ly) {
                return DockHitTarget::CcSettingsButton;
            }
            if ctrl.vol_mute_btn.contains(lx, ly) {
                return DockHitTarget::RightControlsMuteButton;
            }
            if ctrl.vol_slider_hit.contains(lx, ly) {
                return DockHitTarget::RightControlsVolumeSlider;
            }
            if ctrl.bright_slider_hit.contains(lx, ly) {
                return DockHitTarget::RightControlsBrightnessSlider;
            }
            for (idx, row) in ctrl.mixer_rows.iter().enumerate() {
                if row.mute_btn.contains(lx, ly) {
                    return DockHitTarget::CcAppMute(idx);
                }
                if row.slider_hit.contains(lx, ly) {
                    return DockHitTarget::CcAppSlider(idx);
                }
            }
            if ctrl.power_confirm_yes.width > 0.0 && ctrl.power_confirm_yes.contains(lx, ly) {
                return DockHitTarget::CcPowerConfirmYes;
            }
            if ctrl.power_confirm_cancel.width > 0.0 && ctrl.power_confirm_cancel.contains(lx, ly) {
                return DockHitTarget::CcPowerConfirmCancel;
            }
            if ctrl.power_lock.width > 0.0 && ctrl.power_lock.contains(lx, ly) {
                return DockHitTarget::CcPowerLock;
            }
            if ctrl.power_sleep.width > 0.0 && ctrl.power_sleep.contains(lx, ly) {
                return DockHitTarget::CcPowerSleep;
            }
            if ctrl.power_restart.width > 0.0 && ctrl.power_restart.contains(lx, ly) {
                return DockHitTarget::CcPowerRestart;
            }
            if ctrl.power_shutdown.width > 0.0 && ctrl.power_shutdown.contains(lx, ly) {
                return DockHitTarget::CcPowerShutdown;
            }
            if ctrl.bounds.contains(lx, ly) {
                return DockHitTarget::RightIslandBody;
            }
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
                return DockHitTarget::LeftCaffeineHit;
            }
            if layout.weather_rect.contains(lx, ly) {
                return DockHitTarget::LeftWeatherHit;
            }
            if layout.left_cpu_ram_hit.contains(lx, ly) {
                return DockHitTarget::LeftCpuRamHit;
            }
            if layout.volume_btn.contains(lx, ly) {
                return DockHitTarget::RightVolumeHit;
            }
            if layout.brightness_btn.contains(lx, ly) {
                return DockHitTarget::RightBrightnessHit;
            }
            if layout.right_status_btn.contains(lx, ly) {
                return DockHitTarget::RightStatusHit;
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

    if layout.left_expand_progress <= 0.05 {
        if layout.caffeine_btn.contains(lx, ly) {
            return DockHitTarget::LeftCaffeineHit;
        }
        if layout.weather_rect.contains(lx, ly) {
            return DockHitTarget::LeftWeatherHit;
        }
        if layout.left_cpu_ram_hit.contains(lx, ly) {
            return DockHitTarget::LeftCpuRamHit;
        }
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

    if layout.right_expand_progress <= 0.05 {
        if layout.volume_btn.contains(lx, ly) {
            return DockHitTarget::RightVolumeHit;
        }
        if layout.brightness_btn.contains(lx, ly) {
            return DockHitTarget::RightBrightnessHit;
        }
        if layout.right_status_btn.contains(lx, ly) {
            return DockHitTarget::RightStatusHit;
        }
    }
    if rect_with_attached_wings(layout.right_island, layout.layout_mode).contains(lx, ly) {
        return DockHitTarget::RightIslandBody;
    }

    DockHitTarget::Outside
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resting_morph(mode: BottomDockLayoutMode, privacy: bool) -> IslandMorphState {
        let ((lw, lh, lr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::None,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            mode,
            privacy,
            1380.0,
            440.0,
        );
        IslandMorphState {
            left_expand: 0.0,
            left_width: lw,
            left_height: lh,
            left_radius: lr,
            right_expand: 0.0,
            right_width: rw,
            right_height: rh,
            right_radius: rr,
        }
    }

    #[test]
    fn split_left_and_right_hit_targets_and_transparent_gaps() {
        let morph = resting_morph(BottomDockLayoutMode::Floating, true);
        let layout = compute_dock_layout(
            1380.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BottomDockLayoutMode::Floating,
            4,
            Some(2),
            true,
            188.0,
            None,
            DockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            morph,
            0.0,
            None,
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
                layout.left_cpu_ram_hit.x + 8.0,
                layout.left_cpu_ram_hit.y + 8.0
            ),
            DockHitTarget::LeftCpuRamHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.weather_rect.x + 8.0,
                layout.weather_rect.y + 8.0
            ),
            DockHitTarget::LeftWeatherHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.caffeine_btn.x + 5.0,
                layout.caffeine_btn.y + 5.0
            ),
            DockHitTarget::LeftCaffeineHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.volume_btn.x + 8.0,
                layout.volume_btn.y + 8.0
            ),
            DockHitTarget::RightVolumeHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.brightness_btn.x + 8.0,
                layout.brightness_btn.y + 8.0
            ),
            DockHitTarget::RightBrightnessHit
        );
        assert_eq!(
            hit_test_dock_point(
                &layout,
                layout.right_status_btn.x + 8.0,
                layout.right_status_btn.y + 8.0
            ),
            DockHitTarget::RightStatusHit
        );
    }

    #[test]
    fn in_place_morph_anchors_bottom_upward_and_top_split_downward_without_overlap() {
        // Bottom Floating: LeftSystem grows upward with bottom locked to baseline.
        let ((lw, lh, lr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::LeftSystem,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BottomDockLayoutMode::Floating,
            false,
            1380.0,
            440.0,
        );
        let bot = compute_dock_layout(
            1380.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BottomDockLayoutMode::Floating,
            6,
            None,
            false,
            188.0,
            None,
            DockExpandMode::LeftSystem,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            IslandMorphState {
                left_expand: 1.0,
                left_width: lw,
                left_height: lh,
                left_radius: lr,
                right_expand: 0.0,
                right_width: rw,
                right_height: rh,
                right_radius: rr,
            },
            0.0,
            None,
        );
        assert!((bot.left_island.bottom() - (bot.row_y + bot.row_height)).abs() < 0.5);
        assert!(bot.left_island.y < bot.row_y);
        assert!(bot.left_island.right() < bot.center_island.x);
        assert!(bot.left_system_panel.is_some());
        assert!(bot.left_weather_panel.is_none());

        // TopFloatingSplit: LeftWeather locks top at top_split_margin and grows downward.
        let ((lw2, lh2, lr2), (rw2, rh2, rr2)) = dock_target_island_metrics(
            DockExpandMode::LeftWeather,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BottomDockLayoutMode::TopFloatingSplit,
            false,
            1920.0,
            440.0,
        );
        let top = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BottomDockLayoutMode::TopFloatingSplit,
            6,
            None,
            false,
            200.0,
            None,
            DockExpandMode::LeftWeather,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            IslandMorphState {
                left_expand: 1.0,
                left_width: lw2,
                left_height: lh2,
                left_radius: lr2,
                right_expand: 0.0,
                right_width: rw2,
                right_height: rh2,
                right_radius: rr2,
            },
            0.0,
            None,
        );
        assert!((top.left_island.y - BOTTOM_DOCK_FLOATING_MARGIN_Y).abs() < 0.5);
        assert!(top.left_island.bottom() > top.row_y + top.row_height);
        let pill = top.top_split_pill_slot.expect("pill slot");
        assert!(top.left_island.right() < pill.x);
        assert!(top.left_weather_panel.is_some());
        assert!(top.left_system_panel.is_none());

        // HRGN covers the morphed capsule directly and excludes screen corners and pill slot.
        let rects =
            compute_dock_region_rects(&top, ShellShapeProfile::Pill, false, false, false, 1.0);
        assert!(!rects.iter().any(|r| r.contains_px(20, 20)));
        assert!(!rects.iter().any(|r| r.contains_px(1890, 20)));
        assert!(!rects
            .iter()
            .any(|r| r.contains_px((pill.x + pill.width * 0.5) as i32, 20)));
        assert!(rects.iter().any(|r| r.contains_px(
            (top.left_island.x + 40.0) as i32,
            (top.left_island.y + 80.0) as i32
        )));
    }

    fn expanded_layout_for(
        mode: DockExpandMode,
        subview: ControlCenterSubView,
        mixer_count: usize,
        layout_mode: BottomDockLayoutMode,
    ) -> DockLayout {
        let ((lw, lh, lr), (rw, rh, rr)) = dock_target_island_metrics(
            mode,
            subview,
            mixer_count,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            layout_mode,
            false,
            1380.0,
            440.0,
        );
        compute_dock_layout(
            1380.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            layout_mode,
            5,
            None,
            false,
            188.0,
            None,
            mode,
            subview,
            PendingPowerConfirm::None,
            mixer_count,
            4,
            IslandMorphState {
                left_expand: if mode.is_left() { 1.0 } else { 0.0 },
                left_width: lw,
                left_height: lh,
                left_radius: lr,
                right_expand: if mode.is_right() { 1.0 } else { 0.0 },
                right_width: rw,
                right_height: rh,
                right_radius: rr,
            },
            0.0,
            None,
        )
    }

    #[test]
    fn expanded_panels_have_collapse_hit_targets_and_zero_dead_space() {
        // LeftSystem
        let sys_lay = expanded_layout_for(
            DockExpandMode::LeftSystem,
            ControlCenterSubView::Main,
            0,
            BottomDockLayoutMode::Floating,
        );
        let sys = sys_lay.left_system_panel.as_ref().expect("left system");
        assert!(sys.collapse_btn.width >= 20.0 && sys.collapse_btn.height >= 20.0);
        assert_eq!(
            hit_test_dock_point(
                &sys_lay,
                sys.collapse_btn.x + sys.collapse_btn.width * 0.5,
                sys.collapse_btn.y + sys.collapse_btn.height * 0.5
            ),
            DockHitTarget::PanelCollapseButton
        );
        assert_eq!(
            hit_test_dock_point(
                &sys_lay,
                sys.tab_weather_btn.x + sys.tab_weather_btn.width * 0.5,
                sys.tab_weather_btn.y + sys.tab_weather_btn.height * 0.5
            ),
            DockHitTarget::LeftTabWeather
        );
        let sys_pad = sys.bounds.bottom() - sys.caffeine_btn.bottom();
        assert!(
            (10.0..=18.0).contains(&sys_pad),
            "LeftSystem bottom dead space out of range: {sys_pad}"
        );

        // LeftWeather
        let wx_lay = expanded_layout_for(
            DockExpandMode::LeftWeather,
            ControlCenterSubView::Main,
            0,
            BottomDockLayoutMode::Floating,
        );
        let wx = wx_lay.left_weather_panel.as_ref().expect("left weather");
        assert!(wx.collapse_btn.width >= 20.0 && wx.collapse_btn.height >= 20.0);
        assert_eq!(
            hit_test_dock_point(
                &wx_lay,
                wx.collapse_btn.x + wx.collapse_btn.width * 0.5,
                wx.collapse_btn.y + wx.collapse_btn.height * 0.5
            ),
            DockHitTarget::PanelCollapseButton
        );
        assert_eq!(
            hit_test_dock_point(
                &wx_lay,
                wx.tab_system_btn.x + wx.tab_system_btn.width * 0.5,
                wx.tab_system_btn.y + wx.tab_system_btn.height * 0.5
            ),
            DockHitTarget::LeftTabSystem
        );
        let wx_pad = wx.bounds.bottom() - wx.detail_rect.bottom();
        assert!(
            (10.0..=18.0).contains(&wx_pad),
            "LeftWeather bottom dead space out of range: {wx_pad}"
        );

        // RightControls Main (1, 2, 3 mixer rows)
        for rows in [1usize, 2, 3] {
            let rc_lay = expanded_layout_for(
                DockExpandMode::RightControls,
                ControlCenterSubView::Main,
                rows,
                BottomDockLayoutMode::Floating,
            );
            let ctrl = rc_lay
                .right_controls_panel
                .as_ref()
                .expect("right controls");
            assert!(ctrl.collapse_btn.width >= 20.0 && ctrl.collapse_btn.height >= 20.0);
            assert_eq!(
                hit_test_dock_point(
                    &rc_lay,
                    ctrl.collapse_btn.x + ctrl.collapse_btn.width * 0.5,
                    ctrl.collapse_btn.y + ctrl.collapse_btn.height * 0.5
                ),
                DockHitTarget::PanelCollapseButton
            );
            let rc_pad = ctrl.bounds.bottom() - ctrl.power_lock.bottom();
            assert!(
                (10.0..=18.0).contains(&rc_pad),
                "RightControls ({rows} rows) bottom dead space out of range: {rc_pad}"
            );
        }

        // Subviews (WifiList, BluetoothList)
        for sub in [
            ControlCenterSubView::WifiList,
            ControlCenterSubView::BluetoothList,
        ] {
            let sub_lay = expanded_layout_for(
                DockExpandMode::RightControls,
                sub,
                0,
                BottomDockLayoutMode::Floating,
            );
            let ctrl = sub_lay.right_controls_panel.as_ref().expect("subview");
            assert!(ctrl.collapse_btn.width >= 20.0 && ctrl.collapse_btn.height >= 20.0);
            assert_eq!(
                hit_test_dock_point(
                    &sub_lay,
                    ctrl.collapse_btn.x + ctrl.collapse_btn.width * 0.5,
                    ctrl.collapse_btn.y + ctrl.collapse_btn.height * 0.5
                ),
                DockHitTarget::PanelCollapseButton
            );
            assert_eq!(
                hit_test_dock_point(
                    &sub_lay,
                    ctrl.subview_back.x + ctrl.subview_back.width * 0.5,
                    ctrl.subview_back.y + ctrl.subview_back.height * 0.5
                ),
                DockHitTarget::CcSubViewBack
            );
        }
    }

    #[test]
    fn app_mixer_rows_have_strictly_identical_slider_column_alignment() {
        let rc_lay = expanded_layout_for(
            DockExpandMode::RightControls,
            ControlCenterSubView::Main,
            3,
            BottomDockLayoutMode::Floating,
        );
        let ctrl = rc_lay
            .right_controls_panel
            .as_ref()
            .expect("right controls");
        assert_eq!(ctrl.mixer_rows.len(), 3);
        let first_x = ctrl.mixer_rows[0].slider_track.x;
        let first_w = ctrl.mixer_rows[0].slider_track.width;
        let first_name_w = ctrl.mixer_rows[0].name_rect.width;
        let first_pct_x = ctrl.mixer_rows[0].pct_rect.x;
        assert!(first_w >= 80.0);
        for (idx, row) in ctrl.mixer_rows.iter().enumerate() {
            assert!(
                (row.slider_track.x - first_x).abs() < 0.001,
                "Row {idx} slider_track.x mismatch"
            );
            assert!(
                (row.slider_track.width - first_w).abs() < 0.001,
                "Row {idx} slider_track.width mismatch"
            );
            assert!(
                (row.name_rect.width - first_name_w).abs() < 0.001,
                "Row {idx} name_rect.width mismatch"
            );
            assert!(
                (row.pct_rect.x - first_pct_x).abs() < 0.001,
                "Row {idx} pct_rect.x mismatch"
            );
            assert!(
                (row.slider_track.height - 5.0).abs() < 0.001,
                "Row {idx} slider_track.height should be 5.0 DIP"
            );
        }
    }

    #[test]
    fn control_center_power_buttons_never_truncate_labels() {
        let rc_lay = expanded_layout_for(
            DockExpandMode::RightControls,
            ControlCenterSubView::Main,
            2,
            BottomDockLayoutMode::Floating,
        );
        let ctrl = rc_lay
            .right_controls_panel
            .as_ref()
            .expect("right controls");
        assert!(
            ctrl.power_lock.width >= 64.0,
            "Lock width too narrow: {}",
            ctrl.power_lock.width
        );
        assert!(
            ctrl.power_sleep.width >= 68.0,
            "Sleep width too narrow: {}",
            ctrl.power_sleep.width
        );
        assert!(
            ctrl.power_restart.width >= 80.0,
            "Restart width too narrow: {}",
            ctrl.power_restart.width
        );
        assert!(
            ctrl.power_shutdown.width >= 90.0,
            "Shut down width too narrow: {}",
            ctrl.power_shutdown.width
        );
        assert!(ctrl.power_shutdown.right() <= ctrl.bounds.right() - 13.5);
    }

    #[test]
    fn compute_dock_region_rects_excludes_center_dock_when_suspended_while_keeping_side_islands() {
        for mode in [
            BottomDockLayoutMode::Floating,
            BottomDockLayoutMode::AttachedIsland,
            BottomDockLayoutMode::TopFloatingSplit,
        ] {
            let layout = compute_dock_layout(
                1380.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                mode,
                6,
                Some(4),
                false,
                188.0,
                None,
                DockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                IslandMorphState::default(),
                0.0,
                None,
            );
            let normal = compute_dock_region_rects(
                &layout,
                ShellShapeProfile::Pill,
                false,
                false,
                false,
                1.0,
            );
            let suspended = compute_dock_region_rects(
                &layout,
                ShellShapeProfile::Pill,
                false,
                false,
                true,
                1.0,
            );
            assert_eq!(normal.len(), 3);
            assert_eq!(suspended.len(), 2);

            let left_cx = (layout.left_island.x + layout.left_island.width * 0.5) as i32;
            let left_cy = (layout.left_island.y + layout.left_island.height * 0.5) as i32;
            let center_cx = (layout.center_island.x + layout.center_island.width * 0.5) as i32;
            let center_cy = (layout.center_island.y + layout.center_island.height * 0.5) as i32;
            let right_cx = (layout.right_island.x + layout.right_island.width * 0.5) as i32;
            let right_cy = (layout.right_island.y + layout.right_island.height * 0.5) as i32;

            assert!(suspended.iter().any(|r| r.contains_px(left_cx, left_cy)));
            assert!(suspended.iter().any(|r| r.contains_px(right_cx, right_cy)));
            assert!(!suspended
                .iter()
                .any(|r| r.contains_px(center_cx, center_cy)));
        }
    }

    #[test]
    fn center_overlay_live_width_displaces_siblings_in_floating_and_attached_with_edge_clamp() {
        for mode in [
            BottomDockLayoutMode::Floating,
            BottomDockLayoutMode::AttachedIsland,
        ] {
            let morph = resting_morph(mode, false);
            let gap = dock_island_gap(ShellSizePreset::Default, mode);
            let narrow_overlay = compute_dock_layout(
                1380.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                mode,
                6,
                None,
                false,
                188.0,
                None,
                DockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                morph,
                0.0,
                Some(300.0),
            );
            let wide_overlay = compute_dock_layout(
                1380.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                mode,
                6,
                None,
                false,
                188.0,
                None,
                DockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                morph,
                0.0,
                Some(620.0),
            );

            assert!(
                wide_overlay.left_island.x < narrow_overlay.left_island.x - 100.0,
                "LeftIsland should slide left in {mode:?}"
            );
            assert!(
                wide_overlay.right_island.x > narrow_overlay.right_island.x + 100.0,
                "RightIsland should slide right in {mode:?}"
            );
            assert!(
                ((wide_overlay.center_island.x - wide_overlay.left_island.right()) - gap).abs()
                    < 0.5,
                "Exact gap between LeftIsland and Center slot in {mode:?}"
            );
            assert!(
                ((wide_overlay.right_island.x - wide_overlay.center_island.right()) - gap).abs()
                    < 0.5,
                "Exact gap between Center slot and RightIsland in {mode:?}"
            );

            // Narrow screen clamp: sibling islands must stay within >= 8 DIP monitor margins.
            let clamped = compute_dock_layout(
                960.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                mode,
                6,
                None,
                false,
                188.0,
                None,
                DockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                morph,
                0.0,
                Some(620.0),
            );
            assert!(
                clamped.left_island.x >= 8.0,
                "LeftIsland clipped past left margin: {}",
                clamped.left_island.x
            );
            assert!(
                clamped.right_island.right() <= 960.0 - 8.0 + 0.01,
                "RightIsland clipped past right margin: {}",
                clamped.right_island.right()
            );
        }
    }

    #[test]
    fn center_overlay_live_width_displaces_left_top_pill_and_right_in_top_floating_split() {
        let mode = BottomDockLayoutMode::TopFloatingSplit;
        let morph = resting_morph(mode, false);
        let gap = dock_island_gap(ShellSizePreset::Default, mode);

        let narrow = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            mode,
            6,
            None,
            false,
            188.0,
            None,
            DockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            morph,
            0.0,
            Some(300.0),
        );
        let wide = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            mode,
            6,
            None,
            false,
            188.0,
            None,
            DockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            morph,
            0.0,
            Some(620.0),
        );

        let narrow_pill = narrow.top_split_pill_slot.expect("narrow pill slot");
        let wide_pill = wide.top_split_pill_slot.expect("wide pill slot");

        assert!(
            wide.left_island.x < narrow.left_island.x - 100.0,
            "LeftIsland should slide left in TopFloatingSplit"
        );
        assert!(
            wide_pill.x < narrow_pill.x - 100.0,
            "TopPill slot should slide left with LeftIsland"
        );
        assert!(
            wide.right_island.x > narrow.right_island.x + 100.0,
            "RightIsland should slide right in TopFloatingSplit"
        );
        assert!(
            ((wide_pill.x - wide.left_island.right()) - gap).abs() < 0.5,
            "Exact gap between LeftIsland and TopPill"
        );
        assert!(
            ((wide.center_island.x - wide_pill.right()) - gap).abs() < 0.5,
            "Exact gap between TopPill and Center slot"
        );
        assert!(
            ((wide.right_island.x - wide.center_island.right()) - gap).abs() < 0.5,
            "Exact gap between Center slot and RightIsland"
        );
        assert!(
            wide.center_island.x >= wide_pill.right()
                && wide.center_island.right() <= wide.right_island.x,
            "Center slot must sit cleanly between TopPill and RightIsland without overlap"
        );
    }

    #[test]
    fn clearing_center_overlay_live_width_restores_exact_resting_coordinates() {
        for mode in [
            BottomDockLayoutMode::Floating,
            BottomDockLayoutMode::AttachedIsland,
            BottomDockLayoutMode::FullWidthBar,
            BottomDockLayoutMode::TopFloatingSplit,
        ] {
            let morph = resting_morph(mode, false);
            let before = compute_dock_layout(
                1920.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                mode,
                6,
                Some(3),
                false,
                188.0,
                None,
                DockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                morph,
                0.0,
                None,
            );
            let after = compute_dock_layout(
                1920.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                mode,
                6,
                Some(3),
                false,
                188.0,
                None,
                DockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                morph,
                0.0,
                None,
            );
            assert_eq!(before.left_island, after.left_island);
            assert_eq!(before.center_island, after.center_island);
            assert_eq!(before.right_island, after.right_island);
            assert_eq!(before.top_split_pill_slot, after.top_split_pill_slot);

            // Frame 0 continuity: passing exact resting center width matches resting siblings.
            let frame0 = compute_dock_layout(
                1920.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                mode,
                6,
                Some(3),
                false,
                188.0,
                None,
                DockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                morph,
                0.0,
                Some(before.center_island.width),
            );
            assert!((frame0.left_island.x - before.left_island.x).abs() < 0.01);
            assert!((frame0.right_island.x - before.right_island.x).abs() < 0.01);
            if let (Some(p0), Some(pb)) = (frame0.top_split_pill_slot, before.top_split_pill_slot) {
                assert!((p0.x - pb.x).abs() < 0.01);
            }
        }
    }
}
