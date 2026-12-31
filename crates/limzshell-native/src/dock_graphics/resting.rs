use limzshell_core::events::WeatherIconKind;
use limzshell_core::models::ShellShapeProfile;
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ELLIPSE, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
};

use crate::dock_layout::{DockHitTarget, DockTooltipSpec};
use crate::dock_state::format_short_date;
use crate::icons::LucideIcon;
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use super::primitives::{to_d2d_rect, to_rounded_rect, volume_lucide_icon, weather_lucide_icon};
use super::{DockGraphicsEngine, DockRenderState};

impl DockGraphicsEngine {
    pub(super) fn paint_left_stats_capsule(
        &self,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let seg_r = ThemePalette::small_radius(state.shape);

        if state.hovered == DockHitTarget::LeftCpuRamHit
            || state.pressed == DockHitTarget::LeftCpuRamHit
        {
            let bg = if state.pressed == DockHitTarget::LeftCpuRamHit {
                p.pressed_bg
            } else {
                p.hover_bg
            };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.left_cpu_ram_hit, seg_r),
                    &self.surface.solid_brush,
                );
            }
        }

        let cpu_val = format!(
            "{}%",
            state.stats.cpu_usage_percent.round().clamp(0.0, 100.0) as u32
        );
        let ram_val = format!(
            "{}%",
            state.stats.memory_usage_percent.round().clamp(0.0, 100.0) as u32
        );

        self.draw_metric_pair(
            layout.cpu_rect,
            "CPU",
            &cpu_val,
            p.text_secondary,
            p.text_primary,
        )?;
        self.draw_metric_pair(
            layout.ram_rect,
            "RAM",
            &ram_val,
            p.text_secondary,
            p.text_primary,
        )?;

        if state.privacy.mic_active || state.privacy.camera_active {
            let dot_color = if state.privacy.camera_active {
                p.semantic_emerald
            } else if state.privacy.mic_muted {
                p.semantic_crimson
            } else {
                p.semantic_amber
            };
            let cx = layout.privacy_dot.x + layout.privacy_dot.width * 0.5;
            let cy = layout.privacy_dot.y + layout.privacy_dot.height * 0.5;
            unsafe {
                self.surface.solid_brush.SetColor(&dot_color.to_d2d());
                self.surface.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: cx, y: cy },
                        radiusX: 3.5,
                        radiusY: 3.5,
                    },
                    &self.surface.solid_brush,
                );
            }
        }

        let caff_hovered = state.hovered == DockHitTarget::LeftCaffeineHit;
        let caff_pressed = state.pressed == DockHitTarget::LeftCaffeineHit;
        let caff_bg = if caff_pressed {
            p.pressed_bg
        } else if caff_hovered {
            p.hover_bg
        } else {
            Rgba::from_hex(0x000000, 0.0)
        };
        if caff_bg.a > 0.001 {
            unsafe {
                self.surface.solid_brush.SetColor(&caff_bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.caffeine_btn, seg_r),
                    &self.surface.solid_brush,
                );
            }
        }
        let caff_color = if state.caffeine.active {
            p.semantic_amber
        } else if caff_hovered {
            p.text_primary
        } else {
            p.text_secondary
        };
        self.draw_icon(
            LucideIcon::Coffee,
            layout.caffeine_btn.x + layout.caffeine_btn.width * 0.5,
            layout.caffeine_btn.y + layout.caffeine_btn.height * 0.5,
            13.5,
            caff_color,
        );

        Ok(())
    }

    pub(super) fn paint_left_weather_capsule(
        &self,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let seg_r = ThemePalette::small_radius(state.shape);

        if state.hovered == DockHitTarget::LeftWeatherHit
            || state.pressed == DockHitTarget::LeftWeatherHit
        {
            let bg = if state.pressed == DockHitTarget::LeftWeatherHit {
                p.pressed_bg
            } else {
                p.hover_bg
            };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.weather_rect, seg_r),
                    &self.surface.solid_brush,
                );
            }
        }

        let icon_cx = layout.weather_rect.x + 11.0;
        let icon_cy = layout.weather_rect.y + layout.weather_rect.height * 0.5;
        let weather_tone = if state.weather.is_offline || state.weather.temperature_c.is_none() {
            p.text_muted
        } else {
            match state.weather.icon_kind {
                WeatherIconKind::Sun => p.semantic_amber,
                WeatherIconKind::Cloud
                | WeatherIconKind::Rain
                | WeatherIconKind::Storm
                | WeatherIconKind::Snow
                | WeatherIconKind::Moon => p.semantic_ice,
            }
        };
        self.draw_icon(
            weather_lucide_icon(state.weather.icon_kind),
            icon_cx,
            icon_cy,
            13.5,
            weather_tone,
        );

        let temp_str = match state.weather.temperature_c {
            Some(c) => format!("{c}\u{00B0}"),
            None => String::from("--\u{00B0}"),
        };
        let temp_rect = RectF {
            x: layout.weather_rect.x + 21.0,
            y: layout.weather_rect.y,
            width: 30.0,
            height: layout.weather_rect.height,
        };
        self.draw_tabular_text(
            &temp_str,
            &self.formats.weather_temp,
            temp_rect,
            if state.weather.is_offline {
                p.text_secondary
            } else {
                p.text_primary
            },
        )?;

        let dot_rect = RectF {
            x: temp_rect.right(),
            y: layout.weather_rect.y,
            width: 10.0,
            height: layout.weather_rect.height,
        };
        self.draw_plain_text("\u{00B7}", &self.formats.monogram, dot_rect, p.text_muted)?;

        let short_date = format_short_date(state.today);
        let date_rect = RectF {
            x: dot_rect.right(),
            y: layout.weather_rect.y,
            width: (layout.weather_rect.right() - dot_rect.right() - 2.0).max(40.0),
            height: layout.weather_rect.height,
        };
        self.draw_tabular_text(
            &short_date,
            &self.formats.weather_temp,
            date_rect,
            p.text_secondary,
        )?;

        Ok(())
    }

    pub(super) fn paint_center_apps_content(
        &self,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let slot_r = ThemePalette::control_radius(state.shape);
        let ctx = &self.surface.d2d_ctx;

        // Permanent WinSearch launcher button at the left edge of center_island.
        let search_hov = state.hovered == DockHitTarget::WinSearchButton;
        let search_prs = state.pressed == DockHitTarget::WinSearchButton;
        if state.search_open || search_hov || search_prs {
            let bg = if search_prs {
                p.pressed_bg
            } else if state.search_open {
                p.accent_soft
            } else {
                p.hover_bg
            };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.win_search_btn, slot_r),
                    &self.surface.solid_brush,
                );
            }
        }
        let search_icon_col = if state.search_open {
            p.accent
        } else if search_hov || search_prs {
            p.text_primary
        } else {
            p.text_secondary
        };
        self.draw_icon(
            LucideIcon::Search,
            layout.win_search_btn.x + layout.win_search_btn.width * 0.5,
            layout.win_search_btn.y + layout.win_search_btn.height * 0.5,
            14.5,
            search_icon_col,
        );
        self.draw_vertical_divider(
            layout.win_search_divider_x,
            layout.row_y,
            layout.row_height,
            p.divider,
        );

        if let Some(sep_x) = layout.separator_x {
            self.draw_vertical_divider(sep_x, layout.row_y, layout.row_height, p.divider_zone);
        }

        for (idx, slot_rect) in layout.app_slots.iter().enumerate() {
            let Some(app) = state.slots.get(idx) else {
                break;
            };
            let drag_offset_x = match state.pin_drag {
                Some((from_idx, _, offset_x)) if from_idx == idx => offset_x,
                _ => 0.0,
            };
            let is_dragged = state
                .pin_drag
                .is_some_and(|(from_idx, _, _)| from_idx == idx);
            let shifted_slot = RectF {
                x: slot_rect.x + drag_offset_x,
                y: slot_rect.y,
                width: slot_rect.width,
                height: slot_rect.height,
            };
            let is_hovered = !is_dragged && state.hovered == DockHitTarget::AppSlot(idx);
            let is_pressed = state.pressed == DockHitTarget::AppSlot(idx);
            let lift = if is_dragged {
                2.0
            } else if is_hovered {
                state.hover_lift * 2.5
            } else {
                0.0
            };
            let scale_bump = if is_pressed && !is_dragged {
                -1.0
            } else if is_hovered || is_dragged {
                if is_dragged {
                    1.0
                } else {
                    state.hover_lift * 1.5
                }
            } else {
                0.0
            };

            if is_hovered || is_pressed || is_dragged || app.is_focused {
                let bg = if is_dragged {
                    p.accent_soft
                } else if is_pressed {
                    p.pressed_bg
                } else if is_hovered {
                    p.hover_bg
                } else {
                    p.interactive_bg
                };
                unsafe {
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(shifted_slot, slot_r),
                        &self.surface.solid_brush,
                    );
                }
            }

            let draw_icon_size = (layout.icon_size + scale_bump * 2.0).max(14.0);
            let icon_rect = RectF {
                x: shifted_slot.x + (shifted_slot.width - draw_icon_size) * 0.5,
                y: shifted_slot.y + (shifted_slot.height - draw_icon_size) * 0.5 - lift,
                width: draw_icon_size,
                height: draw_icon_size,
            };

            let bitmap = app
                .icon_cache_key
                .as_deref()
                .and_then(|k| self.icon_bitmaps.get(k));

            if let Some(bmp) = bitmap {
                unsafe {
                    ctx.DrawBitmap(
                        bmp,
                        Some(&to_d2d_rect(icon_rect)),
                        if is_dragged { 0.85 } else { 1.0 },
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    );
                }
            } else {
                // Clean vector monogram fallback when an executable icon cannot be extracted.
                let mono_r = (draw_icon_size * 0.28).max(4.0);
                unsafe {
                    self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(icon_rect, mono_r),
                        &self.surface.solid_brush,
                    );
                    self.surface.solid_brush.SetColor(&p.divider.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &to_rounded_rect(icon_rect, mono_r),
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                }
                let initial: String = app
                    .name
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| String::from("A"));
                self.draw_plain_text(&initial, &self.formats.monogram, icon_rect, p.text_primary)?;
            }

            // Running / focused indicator pill at the bottom edge of the slot.
            if app.is_running() && !is_dragged {
                let (ind_w, ind_color) = if app.is_focused {
                    (12.0, p.accent)
                } else {
                    (4.5, p.text_secondary)
                };
                let ind_rect = RectF {
                    x: slot_rect.x + (slot_rect.width - ind_w) * 0.5,
                    y: slot_rect.bottom() - 2.5,
                    width: ind_w,
                    height: 2.0,
                };
                unsafe {
                    self.surface.solid_brush.SetColor(&ind_color.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(ind_rect, 1.0),
                        &self.surface.solid_brush,
                    );
                }
            }
        }

        // Crisp vertical insertion bar during pinned-app drag-reorder.
        if let Some((from_idx, target_idx, _)) = state.pin_drag {
            if from_idx != target_idx {
                if let Some(target_rect) = layout.app_slots.get(target_idx) {
                    let bar_x = if target_idx > from_idx {
                        target_rect.right() + 1.0
                    } else {
                        target_rect.x - 3.0
                    };
                    let bar = RectF {
                        x: bar_x,
                        y: layout.row_y + 7.0,
                        width: 2.0,
                        height: (layout.row_height - 14.0).max(12.0),
                    };
                    unsafe {
                        self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                        ctx.FillRoundedRectangle(
                            &to_rounded_rect(bar, 1.0),
                            &self.surface.solid_brush,
                        );
                    }
                }
            }
        }

        if let Some((x1, y1, x2, y2)) = layout.center_divider_line {
            if layout.center_expand_progress > 0.08 {
                let div_col = p
                    .divider
                    .with_alpha(layout.center_expand_progress.clamp(0.0, 1.0));
                unsafe {
                    self.surface.solid_brush.SetColor(&div_col.to_d2d());
                    ctx.DrawLine(
                        D2D_POINT_2F { x: x1, y: y1 },
                        D2D_POINT_2F { x: x2, y: y2 },
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                }
            }
        }
        Ok(())
    }

    pub(super) fn paint_right_controls_capsule(
        &self,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let r = ThemePalette::small_radius(state.shape);

        // Volume segment (icon + %).
        let vol_hov = state.hovered == DockHitTarget::RightVolumeHit;
        let vol_prs = state.pressed == DockHitTarget::RightVolumeHit;
        if vol_hov || vol_prs {
            let bg = if vol_prs { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.volume_btn, r),
                    &self.surface.solid_brush,
                );
            }
        }
        let spk_color = if state.volume_muted || state.volume_percent == 0 {
            p.semantic_crimson
        } else {
            p.semantic_ice
        };
        self.draw_icon(
            volume_lucide_icon(state.volume_percent, state.volume_muted),
            layout.volume_btn.x + 10.0,
            layout.volume_btn.y + layout.volume_btn.height * 0.5,
            13.5,
            spk_color,
        );
        let vol_text = if state.volume_muted {
            String::from("Mute")
        } else {
            format!("{}%", state.volume_percent.min(100))
        };
        let vol_rect = RectF {
            x: layout.volume_btn.x + 20.0,
            y: layout.volume_btn.y,
            width: layout.volume_btn.width - 23.0,
            height: layout.volume_btn.height,
        };
        self.draw_tabular_text(
            &vol_text,
            &self.formats.volume_pct,
            vol_rect,
            if state.volume_muted {
                p.semantic_crimson
            } else {
                p.text_primary
            },
        )?;

        // Brightness segment (sun icon + %).
        let br_hov = state.hovered == DockHitTarget::RightBrightnessHit;
        let br_prs = state.pressed == DockHitTarget::RightBrightnessHit;
        if br_hov || br_prs {
            let bg = if br_prs { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.brightness_btn, r),
                    &self.surface.solid_brush,
                );
            }
        }
        let sun_color = if !state.brightness_supported {
            p.text_muted
        } else {
            p.semantic_amber
        };
        self.draw_icon(
            LucideIcon::Sun,
            layout.brightness_btn.x + 10.0,
            layout.brightness_btn.y + layout.brightness_btn.height * 0.5,
            13.5,
            sun_color,
        );
        let br_text = if state.brightness_supported {
            format!("{}%", state.brightness_percent.min(100))
        } else {
            String::from("--%")
        };
        let br_rect = RectF {
            x: layout.brightness_btn.x + 19.0,
            y: layout.brightness_btn.y,
            width: layout.brightness_btn.width - 22.0,
            height: layout.brightness_btn.height,
        };
        self.draw_tabular_text(
            &br_text,
            &self.formats.volume_pct,
            br_rect,
            if state.brightness_supported {
                p.text_primary
            } else {
                p.text_muted
            },
        )?;

        // Micro-hairline divider before connectivity indicators (12 DIP tall).
        self.draw_vertical_divider(
            layout.right_status_btn.x - 3.0,
            layout.row_y,
            layout.row_height,
            p.divider_zone,
        );

        // Compact Wi-Fi + Bluetooth status indicators (uniform calm monochrome).
        let st_hov = state.hovered == DockHitTarget::RightStatusHit;
        let st_prs = state.pressed == DockHitTarget::RightStatusHit;
        if st_hov || st_prs {
            let bg = if st_prs { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.right_status_btn, r),
                    &self.surface.solid_brush,
                );
            }
        }
        let icon_cy = layout.right_status_btn.y + layout.right_status_btn.height * 0.5;
        let wifi_icon = if state.network.wifi_enabled {
            LucideIcon::Wifi
        } else {
            LucideIcon::WifiOff
        };
        let bt_icon = if state.network.bluetooth_enabled {
            LucideIcon::Bluetooth
        } else {
            LucideIcon::BluetoothOff
        };
        self.draw_icon(
            wifi_icon,
            layout.right_status_btn.x + 11.0,
            icon_cy,
            13.5,
            if state.network.wifi_enabled {
                p.semantic_ice
            } else {
                p.text_muted
            },
        );
        self.draw_icon(
            bt_icon,
            layout.right_status_btn.x + 28.0,
            icon_cy,
            13.5,
            if state.network.bluetooth_enabled {
                p.semantic_ice
            } else {
                p.text_muted
            },
        );

        Ok(())
    }

    pub(super) fn paint_right_settings_capsule(
        &self,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let rest_alpha = (1.0 - state.layout.right_settings_expand_progress * 3.0).clamp(0.0, 1.0);
        if rest_alpha <= 0.02 {
            return Ok(());
        }
        let rect = state.layout.right_settings_island;
        let p = state.palette;
        let hov = state.hovered == DockHitTarget::OpenSettings;
        let prs = state.pressed == DockHitTarget::OpenSettings;

        if hov || prs {
            let bg = if prs { p.pressed_bg } else { p.hover_bg }.with_alpha(rest_alpha);
            let inner = RectF {
                x: rect.x + 3.0,
                y: rect.y + 3.0,
                width: (rect.width - 6.0).max(12.0),
                height: (rect.height - 6.0).max(12.0),
            };
            let inner_r = (state.layout.right_settings_radius - 3.0).max(4.0);
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(inner, inner_r),
                    &self.surface.solid_brush,
                );
            }
        }

        let icon_color = if hov || prs {
            p.text_primary
        } else {
            p.text_secondary
        }
        .with_alpha(rest_alpha);
        let rest_cy = if state.layout.bar_position.unfolds_downward() {
            rect.y + state.layout.row_height * 0.5
        } else {
            rect.bottom() - state.layout.row_height * 0.5
        };
        self.draw_icon(
            LucideIcon::Settings,
            rect.x + rect.width * 0.5,
            rest_cy,
            15.0,
            icon_color,
        );
        Ok(())
    }

    pub(super) fn paint_resting_tooltip(
        &self,
        tooltip: DockTooltipSpec,
        p: ThemePalette,
        shape: ShellShapeProfile,
    ) -> windows::core::Result<()> {
        let r = ThemePalette::control_radius(shape).min(8.0);
        let bg = p
            .surface_mid
            .with_alpha(if p.is_light { 0.96 } else { 0.94 });
        let rr = to_rounded_rect(tooltip.rect, r);
        unsafe {
            self.surface.solid_brush.SetColor(&bg.to_d2d());
            self.surface
                .d2d_ctx
                .FillRoundedRectangle(&rr, &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.border.to_d2d());
            self.surface
                .d2d_ctx
                .DrawRoundedRectangle(&rr, &self.surface.solid_brush, 1.0, None);
        }
        self.draw_plain_text(
            tooltip.text,
            &self.formats.tooltip,
            tooltip.rect,
            p.text_primary,
        )
    }
}
