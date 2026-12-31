use limzshell_core::models::ShellShapeProfile;

use crate::dock_state::ControlCenterSubView;
use crate::layout::RectF;
use crate::window::{RegionRect, WINDOW_REGION_MARGIN_PX};

use super::types::{DockHitTarget, DockLayout};

/// Computes physical-pixel HRGN rects for `BottomDockHost`'s `SetWindowRgn`.
/// Excludes transparent gaps and the `TopPillHost` slot to preserve cross-process click-through.
pub fn compute_dock_region_rects(
    layout: &DockLayout,
    shape: ShellShapeProfile,
    fullscreen_hidden: bool,
    idle_hidden: bool,
    preview_open: bool,
    scale: f32,
) -> Vec<RegionRect> {
    if fullscreen_hidden {
        return Vec::new();
    }
    if idle_hidden {
        let mut out = Vec::with_capacity(1);
        if let Some(r) = RegionRect::from_logical(layout.idle_reveal_strip, 0, 0.0, scale) {
            out.push(r);
        }
        return out;
    }
    let mut rects = Vec::with_capacity(7);
    let _ = shape;

    for (island, corner_r) in [
        (layout.left_stats_island, layout.left_stats_radius),
        (layout.left_weather_island, layout.left_weather_radius),
        (layout.center_island, layout.center_radius),
        (layout.right_controls_island, layout.right_controls_radius),
        (layout.right_settings_island, layout.right_settings_radius),
    ] {
        if let Some(r) = RegionRect::from_logical(island, WINDOW_REGION_MARGIN_PX, corner_r, scale)
        {
            rects.push(r);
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
        if sys.task_manager_btn.contains(lx, ly) {
            return DockHitTarget::LeftSystemTaskManagerButton;
        }
        if sys.caffeine_btn.contains(lx, ly) {
            return DockHitTarget::LeftSystemCaffeineButton;
        }
        if sys.bounds.contains(lx, ly) {
            return DockHitTarget::LeftStatsIslandBody;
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
        if wx.calendar_prev_btn.contains(lx, ly) {
            return DockHitTarget::CalendarPrevMonth;
        }
        if wx.calendar_next_btn.contains(lx, ly) {
            return DockHitTarget::CalendarNextMonth;
        }
        if let Some(today_btn) = wx.calendar_today_btn {
            if today_btn.contains(lx, ly) {
                return DockHitTarget::CalendarToday;
            }
        }
        for (idx, cell) in wx.calendar_day_rects.iter().enumerate() {
            if cell.contains(lx, ly) {
                return DockHitTarget::CalendarDay(idx);
            }
        }
        if wx.bounds.contains(lx, ly) {
            return DockHitTarget::LeftWeatherIslandBody;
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
                return DockHitTarget::RightControlsIslandBody;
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
            if ctrl.vol_output_chip.contains(lx, ly) {
                return DockHitTarget::CcAudioOutputChip;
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
                return DockHitTarget::RightControlsIslandBody;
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

    if layout.left_stats_expand_progress <= 0.05 {
        if layout.caffeine_btn.contains(lx, ly) {
            return DockHitTarget::LeftCaffeineHit;
        }
        if layout.left_cpu_ram_hit.contains(lx, ly) {
            return DockHitTarget::LeftCpuRamHit;
        }
    }
    if layout.left_stats_island.contains(lx, ly) {
        return DockHitTarget::LeftStatsIslandBody;
    }

    if layout.left_weather_expand_progress <= 0.05 && layout.weather_rect.contains(lx, ly) {
        return DockHitTarget::LeftWeatherHit;
    }
    if layout.left_weather_island.contains(lx, ly) {
        return DockHitTarget::LeftWeatherIslandBody;
    }

    if layout.win_search_btn.contains(lx, ly) {
        return DockHitTarget::WinSearchButton;
    }
    for (idx, slot) in layout.app_slots.iter().enumerate() {
        if slot.contains(lx, ly) {
            return DockHitTarget::AppSlot(idx);
        }
    }
    if layout.center_island.contains(lx, ly) {
        return DockHitTarget::CenterIslandBody;
    }

    if layout.right_controls_expand_progress <= 0.05 {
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
    if layout.right_controls_island.contains(lx, ly) {
        return DockHitTarget::RightControlsIslandBody;
    }

    if layout.right_settings_island.contains(lx, ly) {
        return DockHitTarget::OpenSettings;
    }

    DockHitTarget::Outside
}
