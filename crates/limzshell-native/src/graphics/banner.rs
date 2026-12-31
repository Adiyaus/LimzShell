use limzshell_core::events::HardwareHudKind;
use limzshell_core::services::hud::format_hud_label;

use crate::layout::{HitTarget, RectF};
use crate::state_machine::PillToastKind;
use crate::theme::ThemePalette;

use super::primitives::to_rounded_rect;
use super::{GraphicsEngine, RenderState};

impl GraphicsEngine {
    pub(super) fn paint_pomodoro_alert(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let Some(alert) = state.pomodoro_alert else {
            return Ok(());
        };
        let layout = state.alert_layout;
        let p = state.palette;
        let focus_finished = alert.finished_phase == limzshell_core::models::PomodoroPhase::Focus;
        let accent = if focus_finished {
            p.semantic_amber
        } else {
            p.semantic_emerald
        };
        let soft = if focus_finished {
            p.semantic_amber_soft
        } else {
            p.semantic_emerald_soft
        };

        self.fill_rounded(
            layout.icon_badge,
            layout.icon_badge.height * 0.5,
            soft.with_alpha(alpha),
        )?;
        self.fill_dot(
            RectF {
                x: layout.icon_badge.x + 11.0,
                y: layout.icon_badge.y + 11.0,
                width: 10.0,
                height: 10.0,
            },
            accent.with_alpha(alpha),
        )?;

        let title = if focus_finished {
            "Focus Complete"
        } else {
            "Break Complete"
        };
        let sub = format!("Session #{} finished", alert.completed_sessions);
        let action_label = if focus_finished {
            "Start Break"
        } else {
            "Start Focus"
        };

        self.draw_text(
            title,
            &self.formats.title,
            layout.title,
            p.text_primary.with_alpha(alpha),
            false,
        )?;
        self.draw_text(
            &sub,
            &self.formats.artist,
            layout.subtitle,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        let btn_r = ThemePalette::small_radius(state.shape);
        self.paint_button_bg(
            layout.primary_btn,
            HitTarget::AlertPrimary,
            state.hovered,
            state.pressed,
            Some(accent),
            true,
            btn_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_text(
            action_label,
            &self.formats.btn_center,
            layout.primary_btn,
            p.text_on_accent.with_alpha(alpha),
            false,
        )?;

        self.paint_button_bg(
            layout.dismiss_btn,
            HitTarget::AlertDismiss,
            state.hovered,
            state.pressed,
            Some(p.interactive_bg),
            true,
            btn_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_text(
            "Dismiss",
            &self.formats.small_center,
            layout.dismiss_btn,
            p.text_secondary.with_alpha(alpha),
            false,
        )?;

        Ok(())
    }

    pub(super) fn paint_incoming_notification(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let Some(notif) = state.incoming_notification else {
            return Ok(());
        };
        let layout = state.incoming_layout;
        let p = state.palette;

        self.fill_rounded(
            layout.icon_badge,
            layout.icon_badge.height * 0.5,
            p.accent_soft.with_alpha(alpha),
        )?;
        self.draw_bell_glyph(
            RectF {
                x: layout.icon_badge.x + 9.0,
                y: layout.icon_badge.y + 9.0,
                width: 14.0,
                height: 14.0,
            },
            p.accent.with_alpha(alpha),
        )?;

        self.draw_text(
            &notif.app_name,
            &self.formats.row_sub,
            layout.app_label,
            p.accent.with_alpha(alpha),
            false,
        )?;
        self.draw_text(
            &notif.title,
            &self.formats.row_title,
            layout.title,
            p.text_primary.with_alpha(alpha),
            false,
        )?;
        if !notif.body.is_empty() {
            self.draw_text(
                &notif.body,
                &self.formats.row_sub,
                layout.body,
                p.text_secondary.with_alpha(alpha),
                false,
            )?;
        }

        let btn_r = ThemePalette::small_radius(state.shape);
        self.paint_button_bg(
            layout.dismiss_btn,
            HitTarget::IncomingNotifDismiss,
            state.hovered,
            state.pressed,
            None,
            true,
            btn_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_close_x(layout.dismiss_btn, p.text_secondary.with_alpha(alpha))?;
        Ok(())
    }

    pub(super) fn paint_hardware_hud(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let Some(hud) = state.hardware_hud else {
            return Ok(());
        };
        let layout = state.hud_layout;
        let p = state.palette;
        let is_muted = hud.kind == HardwareHudKind::Volume && hud.muted;
        let tone = if is_muted {
            p.semantic_crimson
        } else if hud.kind == HardwareHudKind::Brightness {
            p.semantic_amber
        } else {
            p.accent
        };

        match hud.kind {
            HardwareHudKind::Volume => {
                self.draw_volume_glyph(layout.icon, hud.level, hud.muted, tone.with_alpha(alpha))?;
            }
            HardwareHudKind::Brightness => {
                self.draw_sun_glyph(layout.icon, tone.with_alpha(alpha))?;
            }
        }

        let track_r = layout.bar_track.height * 0.5;
        self.fill_rounded(layout.bar_track, track_r, p.well_bg.with_alpha(alpha))?;
        let ratio = state.hud_display_level.clamp(0.0, 1.0);
        let fill_w = (layout.bar_track.width * ratio).max(if ratio > 0.005 { 4.0 } else { 0.0 });
        if fill_w > 0.0 {
            self.fill_rounded(
                RectF {
                    x: layout.bar_track.x,
                    y: layout.bar_track.y,
                    width: fill_w,
                    height: layout.bar_track.height,
                },
                track_r,
                tone.with_alpha(alpha),
            )?;
        }

        let label = format_hud_label(hud);
        self.draw_text(
            &label,
            &self.formats.row_pct,
            layout.value_label,
            if is_muted {
                p.semantic_crimson.with_alpha(alpha)
            } else {
                p.text_primary.with_alpha(alpha)
            },
            true,
        )?;
        Ok(())
    }

    pub(super) fn paint_drag_over(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let layout = state.drag_over_layout;
        let p = state.palette;
        let box_r = ThemePalette::control_radius(state.shape);

        self.fill_rounded(
            layout.dashed_box,
            box_r,
            p.accent_soft.with_alpha(alpha * 0.7),
        )?;
        let rr = to_rounded_rect(layout.dashed_box, box_r);
        let brush = self.solid_brush(p.accent.with_alpha(alpha));
        unsafe {
            self.d2d_ctx
                .DrawRoundedRectangle(&rr, brush, 1.5, &self.dashed_stroke);
        }

        self.draw_drop_arrow_glyph(layout.icon, p.accent.with_alpha(alpha))?;
        self.draw_text(
            "Drop files to Stash",
            &self.formats.btn_center,
            layout.title,
            p.text_primary.with_alpha(alpha),
            false,
        )?;
        self.draw_text(
            "Release to stage for quick Zip, PNG convert, or Reveal",
            &self.formats.small_center,
            layout.subtitle,
            p.text_secondary.with_alpha(alpha),
            false,
        )?;
        Ok(())
    }

    pub(super) fn paint_system_toast(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let Some(toast) = state.system_toast else {
            return Ok(());
        };
        let layout = state.toast_layout;
        let p = state.palette;
        let (tone, soft) = match toast.kind {
            PillToastKind::BluetoothConnected => (p.semantic_emerald, p.semantic_emerald_soft),
            PillToastKind::LowBattery => (p.semantic_crimson, p.semantic_crimson_soft),
            PillToastKind::DropzoneAction => (p.accent, p.accent_soft),
        };

        self.fill_rounded(
            layout.icon_badge,
            layout.icon_badge.height * 0.5,
            soft.with_alpha(alpha),
        )?;
        let ring_dim = 16.0;
        self.draw_mini_battery_glyph(
            RectF {
                x: layout.icon_badge.x + (layout.icon_badge.width - ring_dim) * 0.5,
                y: layout.icon_badge.y + (layout.icon_badge.height - ring_dim) * 0.5,
                width: ring_dim,
                height: ring_dim,
            },
            toast.percentage.unwrap_or(50),
            false,
            tone.with_alpha(alpha),
            p.text_primary.with_alpha(0.16 * alpha),
        )?;

        self.draw_text(
            &toast.title,
            &self.formats.title,
            layout.title,
            p.text_primary.with_alpha(alpha),
            false,
        )?;
        self.draw_text(
            &toast.subtitle,
            &self.formats.artist,
            layout.subtitle,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        let btn_r = ThemePalette::small_radius(state.shape);
        self.paint_button_bg(
            layout.dismiss_btn,
            HitTarget::ToastDismiss,
            state.hovered,
            state.pressed,
            None,
            true,
            btn_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_close_x(layout.dismiss_btn, p.text_secondary.with_alpha(alpha))?;
        Ok(())
    }
}
