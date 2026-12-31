use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::{HitTarget, RectF, TabScrollEdgeZone};
use crate::pomodoro::format_duration_secs;
use crate::state_machine::ActiveTab;
use crate::theme::ThemePalette;

use super::primitives::{battery_tone_color, pomodoro_phase_tone};
use super::{GraphicsEngine, RenderState};

impl GraphicsEngine {
    pub(super) fn paint_idle_content(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let layout = state.idle_layout;
        let p = state.palette;

        self.draw_text(
            state.clock_text,
            &self.formats.clock,
            layout.clock,
            p.text_primary.with_alpha(alpha),
            true,
        )?;

        if state.has_session {
            if let (Some(sep), Some(art_rect), Some(status_rect)) =
                (layout.sep_media, layout.media_art, layout.media_status_icon)
            {
                self.draw_vertical_hairline(sep, p.divider_zone.with_alpha(alpha))?;
                let art_alpha = if state.is_playing {
                    alpha
                } else {
                    alpha * 0.65
                };
                if let Some(ref art) = self.album_art {
                    self.draw_bitmap_rounded(&art.bitmap, art_rect, 5.0, art_alpha)?;
                } else {
                    self.fill_rounded(art_rect, 5.0, p.well_bg.with_alpha(art_alpha))?;
                    let disc_col = if state.is_playing {
                        p.accent
                    } else {
                        p.text_secondary
                    };
                    self.draw_mini_disc_glyph(art_rect, disc_col.with_alpha(art_alpha))?;
                }
                self.stroke_rounded(art_rect, 5.0, p.border.with_alpha(art_alpha * 0.75))?;

                if state.is_playing {
                    self.draw_mini_equalizer_glyph(status_rect, p.accent.with_alpha(alpha))?;
                } else {
                    self.draw_mini_pause_glyph(status_rect, p.text_secondary.with_alpha(alpha))?;
                }
            }
        }

        if state.pomodoro.is_active_in_idle() {
            if let (Some(sep), Some(dot_rect), Some(label_rect)) =
                (layout.sep_pomo, layout.pomo_dot, layout.pomo_label)
            {
                if layout.sep_pomo_is_dot {
                    self.fill_dot(sep, p.divider_zone.with_alpha(alpha))?;
                } else {
                    self.draw_vertical_hairline(sep, p.divider_zone.with_alpha(alpha))?;
                }

                let (tone, _) = pomodoro_phase_tone(state.pomodoro, p);
                let dot_col = if state.pomodoro.is_paused_mid_session() {
                    tone.with_alpha(alpha * 0.78)
                } else {
                    tone.with_alpha(alpha)
                };
                self.fill_dot(dot_rect, dot_col)?;

                let timer_text = format_duration_secs(state.pomodoro.remaining_secs);
                let text_col = if state.pomodoro.is_running {
                    p.text_primary
                } else {
                    p.text_secondary
                };
                self.draw_text(
                    &timer_text,
                    &self.formats.idle_label,
                    label_rect,
                    text_col.with_alpha(alpha),
                    true,
                )?;
            }
        }

        if let (Some((pct, is_charging)), Some(sep_b), Some(bat_icon), Some(bat_label)) = (
            state.idle_battery,
            layout.sep_battery,
            layout.battery_icon,
            layout.battery_label,
        ) {
            self.draw_vertical_hairline(sep_b, p.divider_zone.with_alpha(alpha))?;
            let tone = battery_tone_color(pct, is_charging, p);
            self.draw_mini_battery_glyph(
                bat_icon,
                pct,
                is_charging,
                tone.with_alpha(alpha),
                p.text_primary.with_alpha(0.16 * alpha),
            )?;
            let pct_text = format!("{pct}%");
            self.draw_text(
                &pct_text,
                &self.formats.idle_battery,
                bat_label,
                tone.with_alpha(alpha),
                true,
            )?;
        }

        if let Some(ind) = layout.notif_indicator {
            if state.notifications.dnd_enabled {
                self.draw_moon_glyph(ind, p.semantic_amber.with_alpha(alpha))?;
            } else if state.notifications.unread_count > 0 {
                let dot = RectF {
                    x: ind.x + (ind.width - 5.0) * 0.5,
                    y: ind.y + (ind.height - 5.0) * 0.5,
                    width: 5.0,
                    height: 5.0,
                };
                self.fill_dot(dot, p.accent.with_alpha(alpha))?;
            }
        }

        Ok(())
    }

    pub(super) fn paint_expanded_content(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let layout = state.expanded_layout;
        let p = state.palette;

        self.draw_text(
            state.date_time_text,
            &self.formats.header_time,
            layout.header_date_time,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        let tab_specs = [
            (ActiveTab::Media, HitTarget::TabMedia, layout.tab_media),
            (
                ActiveTab::Pomodoro,
                HitTarget::TabPomodoro,
                layout.tab_pomodoro,
            ),
            (ActiveTab::Stash, HitTarget::TabStash, layout.tab_stash),
            (
                ActiveTab::Battery,
                HitTarget::TabBattery,
                layout.tab_battery,
            ),
            (
                ActiveTab::Notifications,
                HitTarget::TabNotifications,
                layout.tab_notifications,
            ),
        ];
        let tab_r = ThemePalette::small_radius(state.shape);
        let active_rect = layout.tab_rect(state.active_tab);
        let ind_x = if state.tab_indicator_w > 1.0 {
            state.tab_indicator_x
        } else {
            active_rect.x
        };
        let ind_w = if state.tab_indicator_w > 1.0 {
            state.tab_indicator_w
        } else {
            active_rect.width
        };
        let indicator_rect = RectF {
            x: ind_x,
            y: active_rect.y,
            width: ind_w,
            height: active_rect.height,
        };
        self.fill_rounded(indicator_rect, tab_r, p.accent_soft.with_alpha(alpha))?;
        self.stroke_rounded(indicator_rect, tab_r, p.accent_border.with_alpha(alpha))?;
        let glow_bar = RectF {
            x: indicator_rect.x + 12.0,
            y: indicator_rect.bottom() - 2.0,
            width: (indicator_rect.width - 24.0).max(8.0),
            height: 2.0,
        };
        self.fill_rounded(glow_bar, 1.0, p.accent.with_alpha(alpha))?;

        let hover_scale = state.hover_t.clamp(0.0, 1.0);
        for (tab, hit, rect) in tab_specs {
            let is_active = state.active_tab == tab;
            let is_hovered = state.hovered == hit;
            let is_pressed = state.pressed == hit;
            if !is_active {
                if is_pressed {
                    self.fill_rounded(rect, tab_r, p.pressed_bg.with_alpha(alpha))?;
                } else if is_hovered && hover_scale > 0.01 {
                    self.fill_rounded(rect, tab_r, p.hover_bg.with_alpha(alpha * hover_scale))?;
                }
            }

            let fg = if is_active || is_hovered {
                p.text_primary
            } else {
                p.text_secondary
            };

            if is_active {
                let icon_rect = RectF {
                    x: rect.x + 7.0,
                    y: rect.y + (rect.height - 13.0) * 0.5,
                    width: 13.0,
                    height: 13.0,
                };
                self.draw_tab_icon(tab, icon_rect, p.accent.with_alpha(alpha))?;
                let label_rect = RectF {
                    x: icon_rect.right() + 3.0,
                    y: rect.y,
                    width: (rect.right() - icon_rect.right() - 7.0).max(20.0),
                    height: rect.height,
                };
                self.draw_text(
                    tab.label(),
                    &self.formats.tab_label,
                    label_rect,
                    fg.with_alpha(alpha),
                    false,
                )?;
            } else {
                let icon_rect = RectF {
                    x: rect.x + (rect.width - 13.0) * 0.5,
                    y: rect.y + (rect.height - 13.0) * 0.5,
                    width: 13.0,
                    height: 13.0,
                };
                self.draw_tab_icon(tab, icon_rect, fg.with_alpha(alpha))?;
            }

            if tab == ActiveTab::Notifications
                && state.notifications.unread_count > 0
                && !state.notifications.dnd_enabled
            {
                let badge = RectF {
                    x: rect.right() - 7.0,
                    y: rect.y + 3.0,
                    width: 5.0,
                    height: 5.0,
                };
                self.fill_dot(badge, p.accent.with_alpha(alpha))?;
            }
        }

        self.paint_button_bg(
            layout.close_btn,
            HitTarget::Close,
            state.hovered,
            state.pressed,
            None,
            true,
            tab_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_collapse_chevron(
            layout.close_btn,
            state.bar_position,
            p.text_secondary.with_alpha(alpha),
        )?;

        self.draw_horizontal_hairline(layout.header_divider, p.divider.with_alpha(alpha))?;

        let tab_t = state.tab_content_t.clamp(0.0, 1.0);
        let body_alpha = alpha * tab_t;
        let body_dx = state.tab_slide_dir * 6.0 * (1.0 - tab_t);
        self.with_translation(body_dx, 0.0, || match state.active_tab {
            ActiveTab::Media => self.paint_media_tab(state, body_alpha),
            ActiveTab::Pomodoro => self.paint_pomodoro_tab(state, body_alpha),
            ActiveTab::Stash => self.paint_stash_tab(state, body_alpha),
            ActiveTab::Battery => self.paint_battery_tab(state, body_alpha),
            ActiveTab::Notifications => self.paint_notifications_tab(state, body_alpha),
        })?;

        if let Some(edge) = state.hovered_tab_edge {
            let body_top = layout.header_divider.bottom();
            let cy = body_top + (layout.pill.bottom() - body_top) * 0.5;
            let (cx, icon) = match edge {
                TabScrollEdgeZone::Left => (layout.pill.x + 8.0, LucideIcon::ChevronLeft),
                TabScrollEdgeZone::Right => (layout.pill.right() - 8.0, LucideIcon::ChevronRight),
            };
            let gpu = self.gpu.borrow();
            draw_lucide_centered(
                &self.d2d_ctx,
                &gpu,
                &self.solid_brush,
                icon,
                cx,
                cy,
                12.0,
                p.text_secondary.with_alpha(alpha * 0.42),
            );
        }
        Ok(())
    }
}
