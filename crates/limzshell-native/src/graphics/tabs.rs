use limzshell_core::models::{BatterySourceKind, PomodoroPhase};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_GRADIENT_STOP, D2D_POINT_2F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
};

use crate::layout::{HitTarget, RectF};
use crate::pomodoro::format_duration_secs;
use crate::state_machine::format_eta_minutes;
use crate::theme::{Rgba, ThemePalette};

use super::primitives::{battery_tone_color, pomodoro_phase_tone, to_d2d_rect, to_rounded_rect};
use super::{GraphicsEngine, RenderState};

impl GraphicsEngine {
    pub(super) fn paint_media_tab(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let m = &state.expanded_layout.media;
        let p = state.palette;
        let art_r = ThemePalette::control_radius(state.shape);
        let ambient_tint = if state.has_session {
            self.album_art.as_ref().and_then(|a| {
                if p.is_light {
                    a.light_tint
                } else {
                    a.dark_tint
                }
            })
        } else {
            None
        };

        if let Some(tint) = ambient_tint {
            let pill = state.expanded_layout.pill;
            let body_top = state.expanded_layout.header_divider.bottom();
            let wash_rect = RectF {
                x: pill.x,
                y: body_top,
                width: pill.width,
                height: (pill.bottom() - body_top).max(1.0),
            };
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: tint.with_alpha(alpha).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.58,
                    color: tint.with_alpha(alpha * 0.35).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba { a: 0.0, ..tint }.to_d2d(),
                },
            ];
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: wash_rect.x,
                    y: wash_rect.y,
                },
                endPoint: D2D_POINT_2F {
                    x: wash_rect.right(),
                    y: wash_rect.bottom(),
                },
            };
            unsafe {
                if let Ok(col) = ID2D1RenderTarget::CreateGradientStopCollection(
                    &self.d2d_ctx,
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) {
                    if let Ok(brush) = self.d2d_ctx.CreateLinearGradientBrush(&props, None, &col) {
                        self.d2d_ctx.FillRectangle(&to_d2d_rect(wash_rect), &brush);
                    }
                }
            }
        }

        self.fill_rounded(m.art, art_r, p.well_bg.with_alpha(alpha))?;
        if state.has_session {
            if let Some(ref art) = self.album_art {
                self.draw_bitmap_rounded(&art.bitmap, m.art, art_r, alpha)?;
            } else {
                let disc_col = if state.is_playing {
                    p.accent
                } else {
                    p.text_secondary
                };
                self.draw_disc_glyph(m.art, disc_col.with_alpha(alpha))?;
            }
        } else {
            self.draw_disc_glyph(m.art, p.text_muted.with_alpha(alpha))?;
        }
        let art_rim_color = ambient_tint
            .map(|t| Rgba {
                a: 0.44 * alpha,
                ..t
            })
            .unwrap_or_else(|| p.border.with_alpha(alpha));
        let art_rim = self.solid_brush(art_rim_color);
        let art_rr = to_rounded_rect(
            RectF {
                x: m.art.x + 0.5,
                y: m.art.y + 0.5,
                width: m.art.width - 1.0,
                height: m.art.height - 1.0,
            },
            (art_r - 0.5).max(1.0),
        );
        unsafe {
            self.d2d_ctx
                .DrawRoundedRectangle(&art_rr, art_rim, 1.0, None);
        }

        let (title_text, artist_text) = if state.has_session {
            let t = if state.media_title.is_empty() {
                "Unknown Track"
            } else {
                state.media_title
            };
            let a = if state.media_artist.is_empty() {
                "Windows Media Session"
            } else {
                state.media_artist
            };
            (t, a)
        } else {
            (
                "No Active Media",
                "Play audio in Spotify, browser, or media player",
            )
        };
        self.draw_text(
            title_text,
            &self.formats.title,
            m.title,
            p.text_primary.with_alpha(alpha),
            false,
        )?;
        if state.has_session && !state.source_app.is_empty() {
            self.draw_text(
                state.source_app,
                &self.formats.source_badge,
                m.source_badge,
                p.text_secondary.with_alpha(alpha),
                false,
            )?;
        }
        self.draw_text(
            artist_text,
            &self.formats.artist,
            m.artist,
            p.text_secondary.with_alpha(alpha),
            false,
        )?;

        let seek_hover =
            state.can_seek && (state.is_seeking || state.hovered == HitTarget::MediaSeekTrack);
        let track_rect = if seek_hover {
            RectF {
                x: m.seek_track.x,
                y: m.seek_track.y - 0.5,
                width: m.seek_track.width,
                height: m.seek_track.height + 1.0,
            }
        } else {
            m.seek_track
        };
        self.fill_rounded(
            track_rect,
            track_rect.height * 0.5,
            p.well_bg.with_alpha(alpha),
        )?;
        let ratio = state.progress_ratio.clamp(0.0, 1.0);
        if state.has_session && ratio > 0.0 {
            let fill_w = (track_rect.width * ratio).max(track_rect.height);
            let fill_col = if state.is_playing || state.is_seeking {
                p.accent
            } else {
                p.text_muted
            };
            self.fill_rounded(
                RectF {
                    width: fill_w.min(track_rect.width),
                    ..track_rect
                },
                track_rect.height * 0.5,
                fill_col.with_alpha(alpha),
            )?;
        }
        if seek_hover && state.has_session {
            let thumb_x = track_rect.x + track_rect.width * ratio;
            let thumb_y = track_rect.y + track_rect.height * 0.5;
            let thumb_r = if state.is_seeking { 5.5 } else { 4.8 };
            let halo_brush = self.solid_brush(p.accent.with_alpha(0.22 * alpha));
            unsafe {
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: thumb_x,
                            y: thumb_y,
                        },
                        radiusX: thumb_r + 3.0,
                        radiusY: thumb_r + 3.0,
                    },
                    halo_brush,
                );
            }
            let outer_brush = self.solid_brush(p.accent.with_alpha(alpha));
            unsafe {
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: thumb_x,
                            y: thumb_y,
                        },
                        radiusX: thumb_r,
                        radiusY: thumb_r,
                    },
                    outer_brush,
                );
            }
            let inner_brush = self.solid_brush(p.text_primary.with_alpha(alpha));
            unsafe {
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: thumb_x,
                            y: thumb_y,
                        },
                        radiusX: thumb_r - 1.8,
                        radiusY: thumb_r - 1.8,
                    },
                    inner_brush,
                );
            }
        }

        self.draw_text(
            state.time_pos_text,
            &self.formats.time_leading,
            m.time_pos,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;
        self.draw_text(
            state.time_dur_text,
            &self.formats.time_trailing,
            m.time_dur,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        self.draw_horizontal_hairline(m.controls_divider, p.divider.with_alpha(alpha))?;

        let ctrl_r = ThemePalette::small_radius(state.shape);
        let primary_r = ThemePalette::control_radius(state.shape);
        let side_col = if state.has_session {
            p.text_primary.with_alpha(alpha)
        } else {
            p.text_muted.with_alpha(alpha * 0.65)
        };

        self.paint_button_bg(
            m.prev_btn,
            HitTarget::MediaPrev,
            state.hovered,
            state.pressed,
            None,
            state.has_session,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_prev_glyph(m.prev_btn, side_col)?;

        let play_bg = if state.has_session {
            Some(p.text_primary)
        } else {
            Some(p.well_bg)
        };
        self.paint_button_bg(
            m.play_pause_btn,
            HitTarget::MediaPlayPause,
            state.hovered,
            state.pressed,
            play_bg,
            state.has_session,
            primary_r,
            p,
            alpha,
            state.hover_t,
        )?;
        let play_glyph_col = if state.has_session {
            p.text_on_accent.with_alpha(alpha)
        } else {
            p.text_muted.with_alpha(alpha * 0.7)
        };
        if state.is_playing {
            self.draw_pause_glyph(m.play_pause_btn, play_glyph_col)?;
        } else {
            self.draw_play_glyph(m.play_pause_btn, play_glyph_col)?;
        }

        self.paint_button_bg(
            m.next_btn,
            HitTarget::MediaNext,
            state.hovered,
            state.pressed,
            None,
            state.has_session,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_next_glyph(m.next_btn, side_col)?;

        Ok(())
    }

    pub(super) fn paint_pomodoro_tab(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let pm = &state.expanded_layout.pomodoro;
        let p = state.palette;
        let engine = state.pomodoro;
        let (phase_tone, phase_soft) = pomodoro_phase_tone(engine, p);

        // Progress ring with rounded stroke caps and subtle background track.
        let cx = pm.ring_box.x + pm.ring_box.width * 0.5;
        let cy = pm.ring_box.y + pm.ring_box.height * 0.5;
        let radius = (pm.ring_box.width * 0.5) - 5.0;
        let track_alpha = if p.is_light { 0.10 } else { 0.09 };
        let track_brush = self.solid_brush(p.text_primary.with_alpha(track_alpha * alpha));
        unsafe {
            self.d2d_ctx.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                track_brush,
                3.75,
                None,
            );
        }
        let remaining_ratio = state.pomodoro_ring_progress.clamp(0.0, 1.0);
        if remaining_ratio > 0.005 {
            self.draw_progress_arc(
                cx,
                cy,
                radius,
                remaining_ratio,
                3.75,
                phase_tone.with_alpha(alpha),
            )?;
        }

        // Vector phase icon centered inside the ring.
        let icon_col = if engine.is_running || engine.is_paused_mid_session() {
            phase_tone.with_alpha(alpha)
        } else {
            p.text_secondary.with_alpha(alpha)
        };
        if engine.is_paused_mid_session() {
            self.draw_pause_glyph(pm.ring_box, icon_col)?;
        } else if engine.is_break() {
            self.draw_coffee_glyph(pm.ring_box, icon_col)?;
        } else {
            self.draw_timer_glyph(pm.ring_box, icon_col)?;
        }

        // 4-session cycle dots directly beneath the ring.
        let filled_dots = engine.cycle_dots_filled();
        let dot_d = 5.0;
        let dot_gap = 5.0;
        let dots_total_w = dot_d * 4.0 + dot_gap * 3.0;
        let dots_start_x = pm.cycle_dots_box.x + (pm.cycle_dots_box.width - dots_total_w) * 0.5;
        let dots_y = pm.cycle_dots_box.y + (pm.cycle_dots_box.height - dot_d) * 0.5;
        for idx in 0..4u32 {
            let dot_rect = RectF {
                x: dots_start_x + (idx as f32) * (dot_d + dot_gap),
                y: dots_y,
                width: dot_d,
                height: dot_d,
            };
            let dot_col = if idx < filled_dots {
                phase_tone.with_alpha(alpha)
            } else {
                p.divider_zone.with_alpha(alpha)
            };
            self.fill_dot(dot_rect, dot_col)?;
        }

        // Countdown + compact phase pill badge + status label (zero raw pipes).
        let time_str = format_duration_secs(engine.remaining_secs);
        self.draw_text(
            &time_str,
            &self.formats.pomo_countdown,
            pm.countdown,
            p.text_primary.with_alpha(alpha),
            true,
        )?;

        let badge_r = pm.phase_badge.height * 0.5;
        self.fill_rounded(pm.phase_badge, badge_r, phase_soft.with_alpha(alpha))?;
        self.stroke_rounded(pm.phase_badge, badge_r, phase_tone.with_alpha(0.38 * alpha))?;
        self.draw_text(
            engine.phase_label(),
            &self.formats.small_center,
            pm.phase_badge,
            p.text_primary.with_alpha(alpha),
            false,
        )?;

        let (status_text, status_col) = if engine.is_running {
            ("Running", phase_tone)
        } else if engine.is_paused_mid_session() {
            ("Paused", p.semantic_amber)
        } else {
            ("Ready", p.text_secondary)
        };
        self.draw_text(
            status_text,
            &self.formats.artist,
            pm.status_label,
            status_col.with_alpha(alpha),
            false,
        )?;

        // Recessed segmented preset track with concentric active pill.
        let small_r = ThemePalette::small_radius(state.shape);
        let track_r = small_r + 2.0;
        self.fill_rounded(pm.preset_track, track_r, p.well_bg.with_alpha(alpha))?;
        self.stroke_rounded(pm.preset_track, track_r, p.divider.with_alpha(alpha))?;

        let presets = [
            (
                "Focus 25m",
                HitTarget::PomoPresetFocus,
                pm.preset_focus,
                matches!(engine.phase, PomodoroPhase::Idle | PomodoroPhase::Focus),
            ),
            (
                "Short 5m",
                HitTarget::PomoPresetShort,
                pm.preset_short,
                engine.phase == PomodoroPhase::ShortBreak,
            ),
            (
                "Long 15m",
                HitTarget::PomoPresetLong,
                pm.preset_long,
                engine.phase == PomodoroPhase::LongBreak,
            ),
        ];
        for (label, target, rect, active) in presets {
            let is_hovered = state.hovered == target;
            let is_pressed = state.pressed == target;
            if active {
                self.fill_rounded(rect, small_r, phase_soft.with_alpha(alpha))?;
                self.stroke_rounded(rect, small_r, phase_tone.with_alpha(0.42 * alpha))?;
            } else if is_pressed {
                self.fill_rounded(rect, small_r, p.pressed_bg.with_alpha(alpha))?;
            } else if is_hovered {
                self.fill_rounded(rect, small_r, p.hover_bg.with_alpha(alpha))?;
            }
            let col = if active || is_hovered {
                p.text_primary
            } else {
                p.text_secondary
            };
            self.draw_text(
                label,
                &self.formats.small_center,
                rect,
                col.with_alpha(alpha),
                true,
            )?;
        }

        // Translucent primary CTA + uniform 32 DIP secondary buttons.
        let ctrl_r = ThemePalette::control_radius(state.shape);
        let toggle_hovered = state.hovered == HitTarget::PomoToggleRun;
        let toggle_pressed = state.pressed == HitTarget::PomoToggleRun;
        let toggle_rect = if toggle_pressed {
            RectF {
                x: pm.toggle_btn.x + 1.0,
                y: pm.toggle_btn.y + 1.0,
                width: (pm.toggle_btn.width - 2.0).max(1.0),
                height: (pm.toggle_btn.height - 2.0).max(1.0),
            }
        } else {
            pm.toggle_btn
        };
        self.fill_rounded(
            toggle_rect,
            ctrl_r,
            p.pomo_cta_fill(phase_tone, toggle_hovered, toggle_pressed)
                .with_alpha(alpha),
        )?;
        self.stroke_rounded(
            toggle_rect,
            ctrl_r,
            p.pomo_cta_border(phase_tone).with_alpha(alpha),
        )?;
        let toggle_label = if engine.is_running { "Pause" } else { "Start" };
        self.draw_text(
            toggle_label,
            &self.formats.btn_center,
            toggle_rect,
            p.text_primary.with_alpha(alpha),
            false,
        )?;

        self.paint_button_bg(
            pm.reset_btn,
            HitTarget::PomoReset,
            state.hovered,
            state.pressed,
            Some(p.interactive_bg),
            true,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.stroke_rounded(pm.reset_btn, ctrl_r, p.divider.with_alpha(alpha))?;
        self.draw_text(
            "Reset",
            &self.formats.small_center,
            pm.reset_btn,
            p.text_body.with_alpha(alpha),
            false,
        )?;

        self.paint_button_bg(
            pm.skip_btn,
            HitTarget::PomoSkip,
            state.hovered,
            state.pressed,
            Some(p.interactive_bg),
            true,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.stroke_rounded(pm.skip_btn, ctrl_r, p.divider.with_alpha(alpha))?;
        self.draw_text(
            "Skip",
            &self.formats.small_center,
            pm.skip_btn,
            p.text_body.with_alpha(alpha),
            false,
        )?;

        Ok(())
    }

    pub(super) fn paint_battery_tab(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let bt = &state.expanded_layout.battery;
        let p = state.palette;
        let small_r = ThemePalette::small_radius(state.shape);

        let header = format!("Power & Bluetooth ({})", state.batteries.len());
        self.draw_text(
            &header,
            &self.formats.header_time,
            bt.header_label,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        self.paint_button_bg(
            bt.scan_btn,
            HitTarget::BatteryScan,
            state.hovered,
            state.pressed,
            Some(p.interactive_bg),
            true,
            small_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_text(
            "Scan",
            &self.formats.small_center,
            bt.scan_btn,
            p.text_primary.with_alpha(alpha),
            false,
        )?;

        self.draw_horizontal_hairline(bt.divider, p.divider.with_alpha(alpha))?;

        if state.batteries.is_empty() {
            let empty_title = RectF {
                x: bt.empty_box.x,
                y: bt.empty_box.y + 24.0,
                width: bt.empty_box.width,
                height: 20.0,
            };
            let empty_sub = RectF {
                x: bt.empty_box.x,
                y: empty_title.bottom() + 4.0,
                width: bt.empty_box.width,
                height: 18.0,
            };
            self.draw_text(
                "No battery sensors detected",
                &self.formats.btn_center,
                empty_title,
                p.text_primary.with_alpha(alpha),
                false,
            )?;
            self.draw_text(
                "Connect a Bluetooth device or laptop power telemetry",
                &self.formats.small_center,
                empty_sub,
                p.text_secondary.with_alpha(alpha),
                false,
            )?;
            return Ok(());
        }

        for (device, row) in state.batteries.iter().zip(bt.rows.iter()) {
            let tone = battery_tone_color(device.percentage, device.is_charging, p);
            self.draw_mini_battery_glyph(
                row.icon,
                device.percentage,
                device.is_charging,
                tone.with_alpha(alpha),
                p.text_primary.with_alpha(0.16 * alpha),
            )?;

            self.draw_text(
                &device.name,
                &self.formats.row_title,
                row.name,
                p.text_primary.with_alpha(alpha),
                false,
            )?;

            let sub = match device.source {
                BatterySourceKind::Laptop => {
                    if device.is_charging {
                        String::from("AC Charging")
                    } else {
                        format_eta_minutes(device.estimated_minutes_remaining)
                            .unwrap_or_else(|| String::from("On Battery"))
                    }
                }
                BatterySourceKind::BluetoothLe => String::from("Bluetooth LE"),
                BatterySourceKind::BluetoothClassic => String::from("Bluetooth"),
            };
            self.draw_text(
                &sub,
                &self.formats.row_sub,
                row.subtitle,
                p.text_secondary.with_alpha(alpha),
                true,
            )?;

            let pct_str = format!("{}%", device.percentage);
            self.draw_text(
                &pct_str,
                &self.formats.row_pct,
                row.pct_label,
                p.text_primary.with_alpha(alpha),
                true,
            )?;

            self.fill_rounded(row.bar_track, 1.5, p.well_bg.with_alpha(alpha))?;
            let frac = (device.percentage.min(100) as f32) / 100.0;
            if frac > 0.0 {
                let fill_w = (row.bar_track.width * frac).max(3.0);
                self.fill_rounded(
                    RectF {
                        width: fill_w.min(row.bar_track.width),
                        ..row.bar_track
                    },
                    1.5,
                    tone.with_alpha(alpha),
                )?;
            }
        }

        Ok(())
    }
}
