use limzshell_core::services::updater::UpdaterPhase;
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;

use crate::dock_state::BarPosition;
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use super::host::SettingsState;
use super::render::rr;
use super::types::{accent_swatch_rgba, theme_swatch_preview, ControlKind, SettingsControl};

impl SettingsState {
    pub(super) fn draw_control(&self, idx: usize, ctrl: &SettingsControl, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let ctx = &surface.d2d_ctx;
        let hov = self.hovered_idx == Some(idx);

        unsafe {
            match ctrl.kind {
                ControlKind::Close => {
                    // Ghost close button: 100% transparent at rest, subtle neutral fill on hover.
                    if hov {
                        surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                    }
                    let col = if hov { p.text_primary } else { p.text_muted };
                    let gpu = self.gpu.borrow();
                    draw_lucide_centered(
                        ctx,
                        &gpu,
                        &surface.solid_brush,
                        LucideIcon::X,
                        ctrl.rect.x + ctrl.rect.width * 0.5,
                        ctrl.rect.y + ctrl.rect.height * 0.5,
                        13.0,
                        col,
                    );
                }
                ControlKind::SidebarNav(icon) => {
                    // Neutral translucent active pill (no neon accent block, no vertical left stripe).
                    let active_bg = if p.is_light {
                        Rgba::from_hex(0x0F172A, 0.07)
                    } else {
                        Rgba::from_hex(0xFFFFFF, 0.08)
                    };
                    let subtle_hov = if p.is_light {
                        Rgba::from_hex(0x0F172A, 0.04)
                    } else {
                        Rgba::from_hex(0xFFFFFF, 0.04)
                    };
                    if ctrl.active {
                        surface.solid_brush.SetColor(&active_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &surface.solid_brush);
                    } else if hov {
                        surface.solid_brush.SetColor(&subtle_hov.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &surface.solid_brush);
                    }
                    let fg = if ctrl.active || hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    let icon_col = if ctrl.active {
                        p.accent
                    } else if hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            icon,
                            ctrl.rect.x + 16.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            13.5,
                            icon_col,
                        );
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.nav,
                        RectF {
                            x: ctrl.rect.x + 32.0,
                            y: ctrl.rect.y + 7.0,
                            width: ctrl.rect.width - 38.0,
                            height: 18.0,
                        },
                        fg,
                    );
                }
                ControlKind::ThemeCard(preset) => {
                    let (sw_bg, sw_bdr, sw_ink) = theme_swatch_preview(preset);
                    let card_bg = if ctrl.active {
                        p.tile_active_bg
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.well_bg
                    };
                    let card_bdr = if ctrl.active { p.accent } else { p.card_border };
                    surface.solid_brush.SetColor(&card_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 10.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&card_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(ctrl.rect, 10.0),
                        &surface.solid_brush,
                        if ctrl.active { 1.4 } else { 1.0 },
                        None,
                    );

                    // Mini surface preview inside card (`R_inner = 6.0`).
                    let swatch = RectF {
                        x: ctrl.rect.x + 6.0,
                        y: ctrl.rect.y + 6.0,
                        width: ctrl.rect.width - 12.0,
                        height: 28.0,
                    };
                    surface.solid_brush.SetColor(&sw_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(swatch, 6.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&sw_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(swatch, 6.0), &surface.solid_brush, 1.0, None);
                    surface.solid_brush.SetColor(&sw_ink.to_d2d());
                    ctx.FillRoundedRectangle(
                        &rr(
                            RectF {
                                x: swatch.x + 8.0,
                                y: swatch.y + 12.0,
                                width: 22.0,
                                height: 3.5,
                            },
                            1.75,
                        ),
                        &surface.solid_brush,
                    );
                    surface.solid_brush.SetColor(&p.accent.to_d2d());
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F {
                                x: swatch.right() - 10.0,
                                y: swatch.y + 14.0,
                            },
                            radiusX: 3.2,
                            radiusY: 3.2,
                        },
                        &surface.solid_brush,
                    );

                    if ctrl.active {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            LucideIcon::Check,
                            ctrl.rect.right() - 12.0,
                            ctrl.rect.bottom() - 12.0,
                            10.0,
                            p.accent,
                        );
                    }

                    let lbl_r = RectF {
                        x: ctrl.rect.x + 4.0,
                        y: swatch.bottom() + 4.0,
                        width: ctrl.rect.width - if ctrl.active { 20.0 } else { 8.0 },
                        height: 16.0,
                    };
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.badge,
                        lbl_r,
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_body
                        },
                    );
                }
                ControlKind::AccentSwatch(preset) => {
                    if hov {
                        surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                    }
                    let dot_col = accent_swatch_rgba(preset);
                    let dot_cx = ctrl.rect.x + 15.0;
                    let dot_cy = ctrl.rect.y + ctrl.rect.height * 0.5;
                    surface.solid_brush.SetColor(&dot_col.to_d2d());
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F {
                                x: dot_cx,
                                y: dot_cy,
                            },
                            radiusX: 7.0,
                            radiusY: 7.0,
                        },
                        &surface.solid_brush,
                    );
                    if ctrl.active {
                        let ring_col = if p.is_light {
                            Rgba::from_hex(0x0F172A, 0.45)
                        } else {
                            Rgba::from_hex(0xFFFFFF, 0.65)
                        };
                        surface.solid_brush.SetColor(&ring_col.to_d2d());
                        ctx.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: dot_cx,
                                    y: dot_cy,
                                },
                                radiusX: 9.5,
                                radiusY: 9.5,
                            },
                            &surface.solid_brush,
                            1.3,
                            None,
                        );
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x + 26.0,
                            y: ctrl.rect.y,
                            width: ctrl.rect.width - 28.0,
                            height: ctrl.rect.height,
                        },
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_secondary
                        },
                    );
                }
                ControlKind::SegmentedItem => {
                    if ctrl.active {
                        let active_fill = if p.is_light {
                            Rgba::from_hex(0xFFFFFF, 1.0)
                        } else {
                            Rgba::from_hex(0xFFFFFF, 0.10)
                        };
                        let top_spec = if p.is_light {
                            Rgba::from_hex(0x0F172A, 0.08)
                        } else {
                            Rgba::from_hex(0xFFFFFF, 0.14)
                        };
                        surface.solid_brush.SetColor(&active_fill.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 5.0), &surface.solid_brush);
                        surface.solid_brush.SetColor(&top_spec.to_d2d());
                        ctx.DrawLine(
                            D2D_POINT_2F {
                                x: ctrl.rect.x + 5.0,
                                y: ctrl.rect.y + 0.5,
                            },
                            D2D_POINT_2F {
                                x: ctrl.rect.right() - 5.0,
                                y: ctrl.rect.y + 0.5,
                            },
                            &surface.solid_brush,
                            1.0,
                            None,
                        );
                    } else if hov {
                        surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 5.0), &surface.solid_brush);
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.pill,
                        ctrl.rect,
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_secondary
                        },
                    );
                }
                ControlKind::MonitorCard(target_pos) => {
                    let bg = if ctrl.active {
                        p.tile_active_bg
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.well_bg
                    };
                    let bdr = if ctrl.active { p.accent } else { p.card_border };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 10.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&bdr.to_d2d());
                    ctx.DrawRoundedRectangle(
                        &rr(ctrl.rect, 10.0),
                        &surface.solid_brush,
                        if ctrl.active { 1.4 } else { 1.0 },
                        None,
                    );

                    // Mini monitor screen bezel inside card.
                    let mon = RectF {
                        x: ctrl.rect.x + 14.0,
                        y: ctrl.rect.y + 10.0,
                        width: ctrl.rect.width - 28.0,
                        height: 46.0,
                    };
                    surface.solid_brush.SetColor(&p.surface_bottom.to_d2d());
                    ctx.FillRoundedRectangle(&rr(mon, 6.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&p.border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(mon, 6.0), &surface.solid_brush, 1.0, None);

                    // Mini bar anchored at top or bottom of mini monitor.
                    let bar_y = match target_pos {
                        BarPosition::Top => mon.y + 5.0,
                        BarPosition::Bottom => mon.bottom() - 11.0,
                    };
                    let bar_col = if ctrl.active {
                        p.accent
                    } else {
                        p.text_secondary
                    };
                    surface.solid_brush.SetColor(&bar_col.to_d2d());
                    ctx.FillRoundedRectangle(
                        &rr(
                            RectF {
                                x: mon.x + 18.0,
                                y: bar_y,
                                width: mon.width - 36.0,
                                height: 6.0,
                            },
                            3.0,
                        ),
                        &surface.solid_brush,
                    );

                    if ctrl.active {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            LucideIcon::Check,
                            ctrl.rect.right() - 16.0,
                            ctrl.rect.bottom() - 14.0,
                            12.0,
                            p.accent,
                        );
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x,
                            y: mon.bottom() + 6.0,
                            width: ctrl.rect.width,
                            height: 18.0,
                        },
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_body
                        },
                    );
                }
                ControlKind::StepperBtn => {
                    let bg = if hov { p.hover_bg } else { p.well_bg };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush, 1.0, None);
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.pill,
                        ctrl.rect,
                        p.text_primary,
                    );
                }
                ControlKind::ScaleTrack => {
                    let ratio = ((self.config.bottom_dock_scale_percent.clamp(75, 115) as f32
                        - 75.0)
                        / 40.0)
                        .clamp(0.0, 1.0);
                    let cy = ctrl.rect.y + ctrl.rect.height * 0.5;
                    let track = RectF {
                        x: ctrl.rect.x,
                        y: cy - 3.0,
                        width: ctrl.rect.width,
                        height: 6.0,
                    };
                    surface.solid_brush.SetColor(&p.slider_track_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(track, 3.0), &surface.solid_brush);
                    let fill_w = (track.width * ratio).max(6.0);
                    surface.solid_brush.SetColor(&p.accent.to_d2d());
                    ctx.FillRoundedRectangle(
                        &rr(
                            RectF {
                                x: track.x,
                                y: track.y,
                                width: fill_w,
                                height: track.height,
                            },
                            3.0,
                        ),
                        &surface.solid_brush,
                    );
                    let knob_x = track.x + track.width * ratio;
                    surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: knob_x, y: cy },
                            radiusX: if hov { 6.5 } else { 5.5 },
                            radiusY: if hov { 6.5 } else { 5.5 },
                        },
                        &surface.solid_brush,
                    );
                }
                ControlKind::ToggleRow => {
                    if hov {
                        surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.row_label,
                        RectF {
                            x: ctrl.rect.x + 10.0,
                            y: ctrl.rect.y + 4.0,
                            width: ctrl.rect.width - 60.0,
                            height: 17.0,
                        },
                        p.text_primary,
                    );
                    if let Some(sub) = ctrl.subtitle.as_deref() {
                        self.draw_text(
                            sub,
                            &self.formats.row_subtitle,
                            RectF {
                                x: ctrl.rect.x + 10.0,
                                y: ctrl.rect.y + 21.0,
                                width: ctrl.rect.width - 60.0,
                                height: 15.0,
                            },
                            p.text_muted,
                        );
                    }

                    // Precision native toggle switch (`32 x 18 DIP`, radius `9.0`, white knob when ON).
                    let sw_w = 32.0;
                    let sw_h = 18.0;
                    let sw_r = RectF {
                        x: ctrl.rect.right() - 10.0 - sw_w,
                        y: ctrl.rect.y + (ctrl.rect.height - sw_h) * 0.5,
                        width: sw_w,
                        height: sw_h,
                    };
                    let track_off = if p.is_light {
                        Rgba::from_hex(0x0F172A, 0.14)
                    } else {
                        Rgba::from_hex(0xFFFFFF, 0.12)
                    };
                    let track_bg = if ctrl.active {
                        if p.is_light {
                            p.accent
                        } else {
                            p.accent.with_alpha(0.88)
                        }
                    } else {
                        track_off
                    };
                    surface.solid_brush.SetColor(&track_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(sw_r, 9.0), &surface.solid_brush);
                    if !ctrl.active {
                        surface.solid_brush.SetColor(&p.card_border.to_d2d());
                        ctx.DrawRoundedRectangle(&rr(sw_r, 9.0), &surface.solid_brush, 1.0, None);
                    }
                    let knob_x = if ctrl.active {
                        sw_r.right() - 9.0
                    } else {
                        sw_r.x + 9.0
                    };
                    let knob_col = if ctrl.active || p.is_light {
                        Rgba::from_hex(0xFFFFFF, 1.0)
                    } else {
                        Rgba::from_hex(0xD4D8E1, 1.0)
                    };
                    let knob_ellipse = D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: knob_x,
                            y: sw_r.y + sw_h * 0.5,
                        },
                        radiusX: 7.0,
                        radiusY: 7.0,
                    };
                    surface.solid_brush.SetColor(&knob_col.to_d2d());
                    ctx.FillEllipse(&knob_ellipse, &surface.solid_brush);
                    surface
                        .solid_brush
                        .SetColor(&Rgba::from_hex(0x000000, 0.12).to_d2d());
                    ctx.DrawEllipse(&knob_ellipse, &surface.solid_brush, 0.75, None);
                }
                ControlKind::ChoiceRow(icon) => {
                    if ctrl.active {
                        surface.solid_brush.SetColor(&p.tile_active_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                        surface
                            .solid_brush
                            .SetColor(&p.accent.with_alpha(0.42).to_d2d());
                        ctx.DrawRoundedRectangle(
                            &rr(ctrl.rect, 7.0),
                            &surface.solid_brush,
                            1.0,
                            None,
                        );
                    } else if hov {
                        surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                    }
                    let icon_col = if ctrl.active {
                        p.accent
                    } else if hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            icon,
                            ctrl.rect.x + 18.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            14.0,
                            icon_col,
                        );
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.row_label,
                        RectF {
                            x: ctrl.rect.x + 34.0,
                            y: ctrl.rect.y + 4.0,
                            width: ctrl.rect.width - 70.0,
                            height: 17.0,
                        },
                        if ctrl.active || hov {
                            p.text_primary
                        } else {
                            p.text_body
                        },
                    );
                    if let Some(sub) = ctrl.subtitle.as_deref() {
                        self.draw_tabular_text(
                            sub,
                            &self.formats.row_subtitle,
                            RectF {
                                x: ctrl.rect.x + 34.0,
                                y: ctrl.rect.y + 21.0,
                                width: ctrl.rect.width - 70.0,
                                height: 15.0,
                            },
                            p.text_muted,
                        );
                    }
                    if ctrl.active {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            LucideIcon::Check,
                            ctrl.rect.right() - 18.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            13.0,
                            p.accent,
                        );
                    }
                }
                ControlKind::DestructiveRow => {
                    let row_bg = if ctrl.active {
                        p.semantic_crimson.with_alpha(if hov { 0.22 } else { 0.16 })
                    } else if hov {
                        p.hover_bg
                    } else {
                        Rgba::from_hex(0x000000, 0.0)
                    };
                    if row_bg.a > 0.001 {
                        surface.solid_brush.SetColor(&row_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                    }
                    if ctrl.active {
                        surface
                            .solid_brush
                            .SetColor(&p.semantic_crimson.with_alpha(0.55).to_d2d());
                        ctx.DrawRoundedRectangle(
                            &rr(ctrl.rect, 7.0),
                            &surface.solid_brush,
                            1.0,
                            None,
                        );
                    }
                    let title_col = if ctrl.active {
                        p.semantic_crimson
                    } else {
                        p.text_primary
                    };
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.row_label,
                        RectF {
                            x: ctrl.rect.x + 10.0,
                            y: ctrl.rect.y + 4.0,
                            width: ctrl.rect.width - 96.0,
                            height: 17.0,
                        },
                        title_col,
                    );
                    if let Some(sub) = ctrl.subtitle.as_deref() {
                        self.draw_text(
                            sub,
                            &self.formats.row_subtitle,
                            RectF {
                                x: ctrl.rect.x + 10.0,
                                y: ctrl.rect.y + 21.0,
                                width: ctrl.rect.width - 96.0,
                                height: 15.0,
                            },
                            p.text_muted,
                        );
                    }

                    let pill_w = 72.0;
                    let pill_h = 24.0;
                    let pill_r = RectF {
                        x: ctrl.rect.right() - 10.0 - pill_w,
                        y: ctrl.rect.y + (ctrl.rect.height - pill_h) * 0.5,
                        width: pill_w,
                        height: pill_h,
                    };
                    let pill_bg = if ctrl.active {
                        p.semantic_crimson
                    } else if hov {
                        p.semantic_crimson
                            .with_alpha(if p.is_light { 0.20 } else { 0.24 })
                    } else {
                        p.semantic_crimson_soft
                    };
                    let pill_bdr = if ctrl.active {
                        p.semantic_crimson
                    } else {
                        p.semantic_crimson.with_alpha(0.38)
                    };
                    let pill_fg = if ctrl.active {
                        Rgba::from_hex(0xFFFFFF, 1.0)
                    } else {
                        p.semantic_crimson
                    };
                    surface.solid_brush.SetColor(&pill_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(pill_r, 6.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&pill_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(pill_r, 6.0), &surface.solid_brush, 1.0, None);
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            LucideIcon::Power,
                            pill_r.x + 14.0,
                            pill_r.y + pill_r.height * 0.5,
                            11.5,
                            pill_fg,
                        );
                    }
                    self.draw_text(
                        if ctrl.active { "Confirm" } else { "Quit" },
                        &self.formats.badge,
                        RectF {
                            x: pill_r.x + 22.0,
                            y: pill_r.y + 4.0,
                            width: pill_r.width - 26.0,
                            height: 16.0,
                        },
                        pill_fg,
                    );
                }
                ControlKind::ResetRow => {
                    let row_bg = if ctrl.active {
                        p.semantic_amber.with_alpha(if hov { 0.22 } else { 0.16 })
                    } else if hov {
                        p.hover_bg
                    } else {
                        Rgba::from_hex(0x000000, 0.0)
                    };
                    if row_bg.a > 0.001 {
                        surface.solid_brush.SetColor(&row_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(ctrl.rect, 7.0), &surface.solid_brush);
                    }
                    if ctrl.active {
                        surface
                            .solid_brush
                            .SetColor(&p.semantic_amber.with_alpha(0.55).to_d2d());
                        ctx.DrawRoundedRectangle(
                            &rr(ctrl.rect, 7.0),
                            &surface.solid_brush,
                            1.0,
                            None,
                        );
                    }
                    let title_col = if ctrl.active {
                        p.semantic_amber
                    } else {
                        p.text_primary
                    };
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.row_label,
                        RectF {
                            x: ctrl.rect.x + 10.0,
                            y: ctrl.rect.y + 4.0,
                            width: ctrl.rect.width - 96.0,
                            height: 17.0,
                        },
                        title_col,
                    );
                    if let Some(sub) = ctrl.subtitle.as_deref() {
                        self.draw_text(
                            sub,
                            &self.formats.row_subtitle,
                            RectF {
                                x: ctrl.rect.x + 10.0,
                                y: ctrl.rect.y + 21.0,
                                width: ctrl.rect.width - 96.0,
                                height: 15.0,
                            },
                            p.text_muted,
                        );
                    }

                    let pill_w = 78.0;
                    let pill_h = 24.0;
                    let pill_r = RectF {
                        x: ctrl.rect.right() - 10.0 - pill_w,
                        y: ctrl.rect.y + (ctrl.rect.height - pill_h) * 0.5,
                        width: pill_w,
                        height: pill_h,
                    };
                    let pill_bg = if ctrl.active {
                        p.semantic_amber
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.well_bg
                    };
                    let pill_bdr = if ctrl.active {
                        p.semantic_amber
                    } else {
                        p.card_border
                    };
                    let pill_fg = if ctrl.active {
                        Rgba::from_hex(0x0B0D12, 1.0)
                    } else if hov {
                        p.text_primary
                    } else {
                        p.text_secondary
                    };
                    surface.solid_brush.SetColor(&pill_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(pill_r, 6.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&pill_bdr.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(pill_r, 6.0), &surface.solid_brush, 1.0, None);
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            LucideIcon::RotateCw,
                            pill_r.x + 14.0,
                            pill_r.y + pill_r.height * 0.5,
                            11.5,
                            pill_fg,
                        );
                    }
                    self.draw_text(
                        if ctrl.active { "Confirm" } else { "Reset" },
                        &self.formats.badge,
                        RectF {
                            x: pill_r.x + 22.0,
                            y: pill_r.y + 4.0,
                            width: pill_r.width - 26.0,
                            height: 16.0,
                        },
                        pill_fg,
                    );
                }
                ControlKind::SecondaryButton => {
                    let bg = if hov { p.hover_bg } else { p.well_bg };
                    let fg = if hov { p.text_primary } else { p.text_body };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(ctrl.rect, 8.0), &surface.solid_brush, 1.0, None);
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            LucideIcon::Folder,
                            ctrl.rect.x + 18.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            13.5,
                            if hov {
                                p.text_primary
                            } else {
                                p.text_secondary
                            },
                        );
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x + 24.0,
                            y: ctrl.rect.y,
                            width: ctrl.rect.width - 30.0,
                            height: ctrl.rect.height,
                        },
                        fg,
                    );
                }
                ControlKind::PrimaryCta => {
                    let bg = if ctrl.active {
                        if hov {
                            p.accent.with_alpha(0.90)
                        } else {
                            p.accent
                        }
                    } else {
                        p.tile_active_bg
                    };
                    let fg = if ctrl.active {
                        p.text_on_accent
                    } else {
                        p.text_secondary
                    };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(ctrl.rect, 8.0), &surface.solid_brush);
                    let icon = match self.updater_status.phase {
                        UpdaterPhase::ReadyToInstall { .. } => LucideIcon::Check,
                        _ => LucideIcon::RefreshCw,
                    };
                    {
                        let gpu = self.gpu.borrow();
                        draw_lucide_centered(
                            ctx,
                            &gpu,
                            &surface.solid_brush,
                            icon,
                            ctrl.rect.x + 20.0,
                            ctrl.rect.y + ctrl.rect.height * 0.5,
                            13.5,
                            fg,
                        );
                    }
                    self.draw_text(
                        ctrl.label.as_ref(),
                        &self.formats.pill,
                        RectF {
                            x: ctrl.rect.x + 24.0,
                            y: ctrl.rect.y,
                            width: ctrl.rect.width - 30.0,
                            height: ctrl.rect.height,
                        },
                        fg,
                    );
                }
            }
        }
    }
}
