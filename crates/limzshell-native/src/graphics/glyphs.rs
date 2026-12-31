use std::f32::consts::FRAC_PI_2;
use std::mem::ManuallyDrop;

use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN, D2D_POINT_2F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1PathGeometry1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_ELLIPSE,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_SWEEP_DIRECTION_CLOCKWISE,
};

use crate::dock_state::BarPosition;
use crate::icons::{draw_lucide_centered, draw_lucide_icon, LucideIcon};
use crate::layout::{HitTarget, RectF};
use crate::state_machine::ActiveTab;
use crate::theme::{Rgba, ThemePalette};

use super::primitives::{to_d2d_rect, to_rounded_rect};
use super::GraphicsEngine;

impl GraphicsEngine {
    pub(super) fn draw_lucide(&self, icon: LucideIcon, r: RectF, color: Rgba, stroke_width: f32) {
        let gpu = self.gpu.borrow();
        draw_lucide_icon(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            icon,
            r,
            color,
            stroke_width,
        );
    }

    pub(super) fn draw_tab_icon(
        &self,
        tab: ActiveTab,
        r: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let icon = match tab {
            ActiveTab::Media => LucideIcon::Music,
            ActiveTab::Pomodoro => LucideIcon::Timer,
            ActiveTab::Stash => LucideIcon::Paperclip,
            ActiveTab::Battery => LucideIcon::Battery,
            ActiveTab::Notifications => LucideIcon::Bell,
        };
        self.draw_lucide(icon, r, color, 1.85);
        Ok(())
    }

    pub(super) fn draw_bell_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Bell, r, color, 1.85);
        Ok(())
    }

    pub(super) fn draw_moon_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Moon, r, color, 1.85);
        Ok(())
    }

    pub(super) fn draw_stash_item_glyph(
        &self,
        r: RectF,
        is_file: bool,
        _is_image: bool,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let icon = if is_file {
            LucideIcon::Folder
        } else {
            LucideIcon::Paperclip
        };
        self.draw_lucide(icon, r, color, 1.85);
        Ok(())
    }

    pub(super) fn draw_pin_glyph(
        &self,
        r: RectF,
        _pinned: bool,
        color: Rgba,
    ) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Pin, r, color, 1.85);
        Ok(())
    }

    pub(super) fn draw_volume_glyph(
        &self,
        r: RectF,
        level: u8,
        muted: bool,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let icon = if muted || level == 0 {
            LucideIcon::VolumeX
        } else if level < 50 {
            LucideIcon::Volume1
        } else {
            LucideIcon::Volume2
        };
        self.draw_lucide(icon, r, color, 1.85);
        Ok(())
    }

    pub(super) fn draw_sun_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Sun, r, color, 1.85);
        Ok(())
    }

    pub(super) fn draw_drop_arrow_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let cx = r.x + r.width * 0.5;
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx,
                    y: r.y + 3.0,
                },
                D2D_POINT_2F {
                    x: cx,
                    y: r.bottom() - 6.0,
                },
                brush,
                1.8,
                &self.round_stroke,
            );
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx - 4.5,
                    y: r.bottom() - 10.5,
                },
                D2D_POINT_2F {
                    x: cx,
                    y: r.bottom() - 6.0,
                },
                brush,
                1.8,
                &self.round_stroke,
            );
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx + 4.5,
                    y: r.bottom() - 10.5,
                },
                D2D_POINT_2F {
                    x: cx,
                    y: r.bottom() - 6.0,
                },
                brush,
                1.8,
                &self.round_stroke,
            );
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: r.x + 3.0,
                    y: r.bottom() - 2.0,
                },
                D2D_POINT_2F {
                    x: r.right() - 3.0,
                    y: r.bottom() - 2.0,
                },
                brush,
                1.8,
                &self.round_stroke,
            );
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_button_bg(
        &self,
        rect: RectF,
        target: HitTarget,
        hovered: HitTarget,
        pressed: HitTarget,
        base_bg: Option<Rgba>,
        enabled: bool,
        radius: f32,
        palette: ThemePalette,
        alpha: f32,
        hover_t: f32,
    ) -> windows::core::Result<()> {
        let is_pressed = enabled && pressed == target;
        let is_hovered = enabled && hovered == target;
        let ht = hover_t.clamp(0.0, 1.0);

        let color = if !enabled {
            base_bg.map(|c| c.with_alpha(0.45))
        } else if let Some(base) = base_bg {
            if is_pressed {
                Some(base.with_alpha(0.84))
            } else if is_hovered {
                Some(base.with_alpha(1.0 - 0.06 * ht))
            } else {
                Some(base)
            }
        } else if is_pressed {
            Some(palette.pressed_bg)
        } else if is_hovered && ht > 0.01 {
            Some(palette.hover_bg.with_alpha(ht))
        } else {
            None
        };

        if let Some(col) = color {
            let draw_rect = if is_pressed {
                RectF {
                    x: rect.x + 1.0,
                    y: rect.y + 1.0,
                    width: (rect.width - 2.0).max(1.0),
                    height: (rect.height - 2.0).max(1.0),
                }
            } else {
                rect
            };
            self.fill_rounded(
                draw_rect,
                radius.min(draw_rect.height * 0.5),
                col.with_alpha(alpha),
            )?;
        }
        Ok(())
    }

    pub(super) fn draw_bitmap_rounded(
        &self,
        bitmap: &ID2D1Bitmap1,
        rect: RectF,
        radius: f32,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let rr = to_rounded_rect(rect, radius);
        let clip_geom = unsafe { self.d2d_factory.CreateRoundedRectangleGeometry(&rr)? };
        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: to_d2d_rect(rect),
            geometricMask: ManuallyDrop::new(Some(clip_geom.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: alpha,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            self.d2d_ctx.PushLayer(&layer_params, None);
            let dst = to_d2d_rect(rect);
            self.d2d_ctx.DrawBitmap(
                bitmap,
                Some(&dst),
                1.0,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            self.d2d_ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        Ok(())
    }

    pub(super) fn draw_progress_arc(
        &self,
        cx: f32,
        cy: f32,
        radius: f32,
        ratio: f32,
        stroke_width: f32,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        if ratio >= 0.999 {
            unsafe {
                self.d2d_ctx.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: cx, y: cy },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    brush,
                    stroke_width,
                    None,
                );
            }
            return Ok(());
        }
        let sweep = ratio * std::f32::consts::TAU;
        let start_angle = -FRAC_PI_2;
        let end_angle = start_angle + sweep;
        let start = D2D_POINT_2F {
            x: cx + radius * start_angle.cos(),
            y: cy + radius * start_angle.sin(),
        };
        let end = D2D_POINT_2F {
            x: cx + radius * end_angle.cos(),
            y: cy + radius * end_angle.sin(),
        };

        let geom: ID2D1PathGeometry1 = unsafe { self.d2d_factory.CreatePathGeometry()? };
        let sink = unsafe { geom.Open()? };
        unsafe {
            sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: end,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if ratio > 0.5 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            self.d2d_ctx
                .DrawGeometry(&geom, brush, stroke_width, &self.round_stroke);
        }
        Ok(())
    }

    pub(super) fn draw_mini_disc_glyph(
        &self,
        rect: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let outer_r = (rect.width.min(rect.height) * 0.34).max(4.5);
        let outer = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: outer_r,
            radiusY: outer_r,
        };
        let fill = self.solid_brush(color.with_alpha(0.18));
        unsafe {
            self.d2d_ctx.FillEllipse(&outer, fill);
        }
        let brush = self.solid_brush(color);
        unsafe {
            self.d2d_ctx.DrawEllipse(&outer, brush, 1.3, None);
            self.d2d_ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 1.8,
                    radiusY: 1.8,
                },
                brush,
            );
        }
        Ok(())
    }

    pub(super) fn draw_mini_equalizer_glyph(
        &self,
        rect: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let bottom = rect.y + rect.height * 0.5 + 4.5;
        let bars = [(-3.6_f32, 6.0_f32), (-0.9, 9.5), (1.8, 7.2)];
        for (dx, h) in bars {
            self.fill_rounded(
                RectF {
                    x: cx + dx,
                    y: bottom - h,
                    width: 1.8,
                    height: h,
                },
                0.9,
                color,
            )?;
        }
        Ok(())
    }

    pub(super) fn draw_mini_pause_glyph(
        &self,
        rect: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        self.fill_rounded(
            RectF {
                x: cx - 3.0,
                y: cy - 4.0,
                width: 2.1,
                height: 8.0,
            },
            0.9,
            color,
        )?;
        self.fill_rounded(
            RectF {
                x: cx + 0.9,
                y: cy - 4.0,
                width: 2.1,
                height: 8.0,
            },
            0.9,
            color,
        )
    }

    pub(super) fn draw_timer_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            LucideIcon::Timer,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            18.0,
            color,
        );
        Ok(())
    }

    pub(super) fn draw_coffee_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            LucideIcon::Coffee,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            18.0,
            color,
        );
        Ok(())
    }

    pub(super) fn stroke_rounded(
        &self,
        rect: RectF,
        radius: f32,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let inset = RectF {
            x: rect.x + 0.5,
            y: rect.y + 0.5,
            width: (rect.width - 1.0).max(1.0),
            height: (rect.height - 1.0).max(1.0),
        };
        let rr = to_rounded_rect(inset, (radius - 0.5).max(0.5));
        unsafe {
            self.d2d_ctx.DrawRoundedRectangle(&rr, brush, 1.0, None);
        }
        Ok(())
    }

    pub(super) fn draw_disc_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let outer_r = (rect.width.min(rect.height) * 0.28).max(8.0);
        let outer = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: outer_r,
            radiusY: outer_r,
        };
        let fill = self.solid_brush(color.with_alpha(0.16));
        unsafe {
            self.d2d_ctx.FillEllipse(&outer, fill);
        }
        let brush = self.solid_brush(color);
        unsafe {
            self.d2d_ctx.DrawEllipse(&outer, brush, 1.6, None);
            self.d2d_ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 2.8,
                    radiusY: 2.8,
                },
                brush,
            );
        }
        Ok(())
    }

    pub(super) fn draw_mini_battery_glyph(
        &self,
        rect: RectF,
        percentage: u8,
        is_charging: bool,
        color: Rgba,
        track_color: Rgba,
    ) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let dim = rect.width.min(rect.height);
        let stroke_w = (dim * 0.115).clamp(1.6, 1.85);
        let radius = (dim * 0.5 - stroke_w * 0.5 - 0.4).max(3.5);

        let track_brush = self.solid_brush(track_color);
        unsafe {
            self.d2d_ctx.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                track_brush,
                stroke_w,
                None,
            );
        }

        // Clockwise progress arc starting from 12 o'clock (-90 deg) with rounded cap.
        let ratio = (percentage.min(100) as f32) / 100.0;
        if ratio > 0.01 {
            self.draw_progress_arc(cx, cy, radius, ratio, stroke_w, color)?;
        }

        if is_charging {
            let s = (radius * 0.56).clamp(2.4, 4.2);
            let bolt_stroke = (stroke_w * 0.72).clamp(1.1, 1.35);
            let bolt_brush = self.solid_brush(color);
            let p0 = D2D_POINT_2F {
                x: cx + s * 0.18,
                y: cy - s,
            };
            let p1 = D2D_POINT_2F {
                x: cx - s * 0.45,
                y: cy + s * 0.05,
            };
            let p2 = D2D_POINT_2F {
                x: cx + s * 0.45,
                y: cy - s * 0.05,
            };
            let p3 = D2D_POINT_2F {
                x: cx - s * 0.18,
                y: cy + s,
            };
            unsafe {
                self.d2d_ctx
                    .DrawLine(p0, p1, bolt_brush, bolt_stroke, &self.round_stroke);
                self.d2d_ctx
                    .DrawLine(p1, p2, bolt_brush, bolt_stroke, &self.round_stroke);
                self.d2d_ctx
                    .DrawLine(p2, p3, bolt_brush, bolt_stroke, &self.round_stroke);
            }
        }

        Ok(())
    }

    pub(super) fn draw_vertical_hairline(
        &self,
        rect: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let sx = rect.x + 0.5;
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F { x: sx, y: rect.y },
                D2D_POINT_2F {
                    x: sx,
                    y: rect.bottom(),
                },
                brush,
                1.0,
                None,
            );
        }
        Ok(())
    }

    pub(super) fn draw_horizontal_hairline(
        &self,
        rect: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let dy = rect.y + 0.5;
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F { x: rect.x, y: dy },
                D2D_POINT_2F {
                    x: rect.right(),
                    y: dy,
                },
                brush,
                1.0,
                None,
            );
        }
        Ok(())
    }

    pub(super) fn fill_dot(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let r = rect.width.min(rect.height) * 0.5;
        unsafe {
            self.d2d_ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: rect.x + rect.width * 0.5,
                        y: rect.y + rect.height * 0.5,
                    },
                    radiusX: r,
                    radiusY: r,
                },
                brush,
            );
        }
        Ok(())
    }

    pub(super) fn draw_prev_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            LucideIcon::SkipBack,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            14.0,
            color,
        );
        Ok(())
    }

    pub(super) fn draw_next_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            LucideIcon::SkipForward,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            14.0,
            color,
        );
        Ok(())
    }

    pub(super) fn draw_play_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            LucideIcon::Play,
            rect.x + rect.width * 0.5 + 0.5,
            rect.y + rect.height * 0.5,
            14.0,
            color,
        );
        Ok(())
    }

    pub(super) fn draw_pause_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            LucideIcon::Pause,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            14.0,
            color,
        );
        Ok(())
    }

    pub(super) fn draw_collapse_chevron(
        &self,
        rect: RectF,
        bar_position: BarPosition,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let icon = if bar_position.unfolds_downward() {
            LucideIcon::ChevronUp
        } else {
            LucideIcon::ChevronDown
        };
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            icon,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            13.5,
            color,
        );
        Ok(())
    }

    pub(super) fn draw_close_x(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.d2d_ctx,
            &gpu,
            &self.solid_brush,
            LucideIcon::X,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            12.0,
            color,
        );
        Ok(())
    }
}
