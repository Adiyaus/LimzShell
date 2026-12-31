use std::mem::ManuallyDrop;

use limzshell_core::events::WeatherIconKind;
use limzshell_core::models::AudioOutputKind;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1LinearGradientBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{IDWriteTextFormat, DWRITE_TEXT_RANGE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use crate::dock_layout::{DockHitTarget, PreviewCardLayout};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use super::{DockGraphicsEngine, DockRenderState};

impl DockGraphicsEngine {
    pub(super) fn draw_icon(&self, icon: LucideIcon, cx: f32, cy: f32, size: f32, color: Rgba) {
        let gpu = self.gpu.borrow();
        draw_lucide_centered(
            &self.surface.d2d_ctx,
            &gpu,
            &self.surface.solid_brush,
            icon,
            cx,
            cy,
            size,
            color,
        );
    }

    pub(super) fn draw_collapse_button(
        &self,
        rect: RectF,
        unfold_down: bool,
        hovered: bool,
        pressed: bool,
        p: ThemePalette,
    ) {
        let ctx = &self.surface.d2d_ctx;
        if hovered || pressed {
            let bg = if pressed { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                ctx.FillRoundedRectangle(&to_rounded_rect(rect, 7.0), &self.surface.solid_brush);
            }
        }
        let col = if hovered {
            p.text_primary
        } else {
            p.text_secondary
        };
        let icon = if unfold_down {
            LucideIcon::ChevronUp
        } else {
            LucideIcon::ChevronDown
        };
        self.draw_icon(
            icon,
            rect.x + rect.width * 0.5,
            rect.y + rect.height * 0.5,
            13.5,
            col,
        );
    }

    pub(super) fn draw_progress_bar(&self, track: RectF, ratio: f32, bg: Rgba, fill: Rgba) {
        let r = track.height * 0.5;
        let ctx = &self.surface.d2d_ctx;
        unsafe {
            self.surface.solid_brush.SetColor(&bg.to_d2d());
            ctx.FillRoundedRectangle(&to_rounded_rect(track, r), &self.surface.solid_brush);
            let fill_w = (track.width * ratio.clamp(0.0, 1.0)).max(0.0);
            if fill_w > 1.0 {
                let fill_rect = RectF {
                    x: track.x,
                    y: track.y,
                    width: fill_w.max(track.height).min(track.width),
                    height: track.height,
                };
                self.surface.solid_brush.SetColor(&fill.to_d2d());
                ctx.FillRoundedRectangle(&to_rounded_rect(fill_rect, r), &self.surface.solid_brush);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_slider(
        &self,
        track: RectF,
        ratio: f32,
        bg: Rgba,
        fill: Rgba,
        thumb_col: Rgba,
        ring_col: Rgba,
        active: bool,
    ) {
        self.draw_progress_bar(track, ratio, bg, fill);
        let thumb_x = track.x + track.width * ratio.clamp(0.0, 1.0);
        let thumb_y = track.y + track.height * 0.5;
        let thumb_r = if active { 5.5 } else { 5.0 };
        let ell = D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: thumb_x,
                y: thumb_y,
            },
            radiusX: thumb_r,
            radiusY: thumb_r,
        };
        unsafe {
            if active {
                self.surface
                    .solid_brush
                    .SetColor(&fill.with_alpha(0.22).to_d2d());
                self.surface.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: ell.point,
                        radiusX: thumb_r + 3.5,
                        radiusY: thumb_r + 3.5,
                    },
                    &self.surface.solid_brush,
                );
            }
            self.surface.solid_brush.SetColor(&thumb_col.to_d2d());
            self.surface
                .d2d_ctx
                .FillEllipse(&ell, &self.surface.solid_brush);
            if active {
                self.surface.solid_brush.SetColor(&ring_col.to_d2d());
                self.surface.d2d_ctx.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: ell.point,
                        radiusX: thumb_r + 1.5,
                        radiusY: thumb_r + 1.5,
                    },
                    &self.surface.solid_brush,
                    1.2,
                    None,
                );
            }
        }
    }

    pub(super) fn draw_horizontal_divider(&self, x0: f32, x1: f32, y: f32, color: Rgba) {
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawLine(
                D2D_POINT_2F { x: x0, y },
                D2D_POINT_2F { x: x1, y },
                &self.surface.solid_brush,
                1.0,
                None,
            );
        }
    }

    pub(super) fn draw_flyout_action_button(
        &self,
        rect: RectF,
        label: &str,
        active: bool,
        hovered: bool,
        pressed: bool,
        p: ThemePalette,
    ) -> windows::core::Result<()> {
        let bg = if active {
            p.accent_soft
        } else if pressed {
            p.pressed_bg
        } else if hovered {
            p.hover_bg
        } else {
            p.interactive_bg
        };
        let border = if active { p.accent_border } else { p.divider };
        let fg = if active { p.accent } else { p.text_primary };
        let rr = to_rounded_rect(rect, 6.0);
        unsafe {
            self.surface.solid_brush.SetColor(&bg.to_d2d());
            self.surface
                .d2d_ctx
                .FillRoundedRectangle(&rr, &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&border.to_d2d());
            self.surface
                .d2d_ctx
                .DrawRoundedRectangle(&rr, &self.surface.solid_brush, 1.0, None);
        }
        self.draw_plain_text(label, &self.formats.monogram, rect, fg)
    }

    pub(super) fn paint_preview_card(
        &mut self,
        preview: &PreviewCardLayout,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let p = state.palette;
        let alpha = state.preview_opacity.clamp(0.0, 1.0);
        let r = 12.0;
        let card = preview.card;
        let grad = self.surface_gradient(card, p)?;
        let ctx = &self.surface.d2d_ctx;

        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: to_d2d_rect(RectF {
                x: card.x - 4.0,
                y: card.y - 4.0,
                width: card.width + 8.0,
                height: card.height + 10.0,
            }),
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: alpha,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            ctx.PushLayer(&layer_params, None);
        }

        let draw_res = (|| -> windows::core::Result<()> {
            let shadow_rr = to_rounded_rect(
                RectF {
                    x: card.x - 1.0,
                    y: card.y + 4.0,
                    width: card.width + 2.0,
                    height: card.height + 2.0,
                },
                r + 1.0,
            );
            let card_rr = to_rounded_rect(card, r);
            unsafe {
                self.surface.solid_brush.SetColor(&p.shadow_outer.to_d2d());
                ctx.FillRoundedRectangle(&shadow_rr, &self.surface.solid_brush);
                ctx.FillRoundedRectangle(&card_rr, &grad);
                self.surface.solid_brush.SetColor(&p.border.to_d2d());
                ctx.DrawRoundedRectangle(&card_rr, &self.surface.solid_brush, 1.0, None);
            }

            // Header title + close button.
            self.draw_plain_text(
                state.preview_title,
                &self.formats.preview_title,
                preview.title,
                p.text_primary,
            )?;

            let close_hovered = state.hovered == DockHitTarget::PreviewCloseButton;
            if close_hovered {
                unsafe {
                    self.surface
                        .solid_brush
                        .SetColor(&p.semantic_crimson_soft.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(preview.close_btn, 5.0),
                        &self.surface.solid_brush,
                    );
                }
            }
            let x_col = if close_hovered {
                p.semantic_crimson
            } else {
                p.text_secondary
            };
            self.draw_icon(
                LucideIcon::X,
                preview.close_btn.x + preview.close_btn.width * 0.5,
                preview.close_btn.y + preview.close_btn.height * 0.5,
                12.0,
                x_col,
            );

            // Recessed thumbnail frame (`R_inner = 12 - 6 = 6px`).
            let frame_rr = to_rounded_rect(preview.thumb_frame, 6.0);
            unsafe {
                self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&frame_rr, &self.surface.solid_brush);
            }

            let matching_bmp = self
                .preview_bitmap
                .as_ref()
                .filter(|b| Some(b.hwnd) == state.preview_hwnd)
                .map(|b| &b.bitmap);

            if let Some(bmp) = matching_bmp {
                let clip = unsafe {
                    self.gpu
                        .borrow()
                        .d2d_factory
                        .CreateRoundedRectangleGeometry(&frame_rr)?
                };
                let clip_params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: to_d2d_rect(preview.thumb_frame),
                    geometricMask: ManuallyDrop::new(Some(clip.into())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                unsafe {
                    ctx.PushLayer(&clip_params, None);
                    ctx.DrawBitmap(
                        bmp,
                        Some(&to_d2d_rect(preview.thumb_frame)),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    );
                    ctx.PopLayer();
                    let _ = ManuallyDrop::into_inner(clip_params.geometricMask);
                    let _ = ManuallyDrop::into_inner(clip_params.opacityBrush);
                }
            } else {
                let msg = if state.preview_minimized {
                    "Minimized"
                } else {
                    "Preview"
                };
                self.draw_plain_text(
                    msg,
                    &self.formats.clock_center,
                    preview.thumb_frame,
                    p.text_muted,
                )?;
            }

            Ok(())
        })();

        unsafe {
            ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        draw_res
    }

    pub(super) fn draw_metric_pair(
        &self,
        rect: RectF,
        label: &str,
        value: &str,
        label_col: Rgba,
        val_col: Rgba,
    ) -> windows::core::Result<()> {
        let label_rect = RectF {
            x: rect.x,
            y: rect.y,
            width: 25.0,
            height: rect.height,
        };
        let val_rect = RectF {
            x: rect.x + 25.0,
            y: rect.y,
            width: (rect.width - 25.0).max(34.0),
            height: rect.height,
        };
        self.draw_plain_text(label, &self.formats.metric_label, label_rect, label_col)?;
        self.draw_tabular_text(value, &self.formats.metric_val, val_rect, val_col)
    }

    pub(super) fn draw_vertical_divider(&self, x: f32, row_y: f32, row_h: f32, color: Rgba) {
        let half = 6.0_f32.min((row_h - 8.0) * 0.5).max(3.0);
        let cy = row_y + row_h * 0.5;
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawLine(
                D2D_POINT_2F { x, y: cy - half },
                D2D_POINT_2F { x, y: cy + half },
                &self.surface.solid_brush,
                1.0,
                None,
            );
        }
    }

    pub(super) fn draw_plain_text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        if text.is_empty() || rect.width <= 1.0 || rect.height <= 1.0 {
            return Ok(());
        }
        let wide = HSTRING::from(text);
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawText(
                wide.as_wide(),
                format,
                &to_d2d_rect(rect),
                &self.surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        Ok(())
    }

    pub(super) fn draw_tabular_text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: Rgba,
    ) -> windows::core::Result<()> {
        if text.is_empty() || rect.width <= 1.0 || rect.height <= 1.0 {
            return Ok(());
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let dev = self.gpu.borrow();
        let layout = unsafe {
            dev.dwrite
                .CreateTextLayout(&wide, format, rect.width.max(1.0), rect.height.max(1.0))?
        };
        unsafe {
            let _ = layout.SetTypography(
                &dev.tabular,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                },
            );
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawTextLayout(
                D2D_POINT_2F {
                    x: rect.x,
                    y: rect.y,
                },
                &layout,
                &self.surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }

    pub(super) fn surface_gradient(
        &mut self,
        rect: RectF,
        palette: ThemePalette,
    ) -> windows::core::Result<ID2D1LinearGradientBrush> {
        let reuse = self.cached_gradient.as_ref().is_some_and(|(t, m, b, _)| {
            *t == palette.surface_top && *m == palette.surface_mid && *b == palette.surface_bottom
        });

        if !reuse {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: palette.surface_top.to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.55,
                    color: palette.surface_mid.to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: palette.surface_bottom.to_d2d(),
                },
            ];
            let brush = unsafe {
                let stop_col =
                    windows::Win32::Graphics::Direct2D::ID2D1RenderTarget::CreateGradientStopCollection(
                        &self.surface.d2d_ctx,
                        &stops,
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )?;
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: 0.0, y: rect.y },
                    endPoint: D2D_POINT_2F {
                        x: 0.0,
                        y: rect.bottom(),
                    },
                };
                self.surface
                    .d2d_ctx
                    .CreateLinearGradientBrush(&props, None, &stop_col)?
            };
            self.cached_gradient = Some((
                palette.surface_top,
                palette.surface_mid,
                palette.surface_bottom,
                brush,
            ));
        }

        let brush = self
            .cached_gradient
            .as_ref()
            .map(|(_, _, _, b)| b.clone())
            .ok_or_else(windows::core::Error::from_win32)?;
        unsafe {
            brush.SetStartPoint(D2D_POINT_2F { x: 0.0, y: rect.y });
            brush.SetEndPoint(D2D_POINT_2F {
                x: 0.0,
                y: rect.bottom(),
            });
        }
        Ok(brush)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum PowerGlyphKind {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

pub(super) fn weather_lucide_icon(kind: WeatherIconKind) -> LucideIcon {
    match kind {
        WeatherIconKind::Sun => LucideIcon::Sun,
        WeatherIconKind::Moon => LucideIcon::Moon,
        WeatherIconKind::Cloud => LucideIcon::Cloud,
        WeatherIconKind::Rain => LucideIcon::CloudRain,
        WeatherIconKind::Snow => LucideIcon::CloudSnow,
        WeatherIconKind::Storm => LucideIcon::CloudLightning,
    }
}

pub(super) fn volume_lucide_icon(percent: u8, muted: bool) -> LucideIcon {
    if muted || percent == 0 {
        LucideIcon::VolumeX
    } else if percent < 50 {
        LucideIcon::Volume1
    } else {
        LucideIcon::Volume2
    }
}

pub(super) fn audio_output_lucide_icon(kind: AudioOutputKind) -> LucideIcon {
    match kind {
        AudioOutputKind::Headphones | AudioOutputKind::Headset => LucideIcon::Headphones,
        AudioOutputKind::Bluetooth => LucideIcon::Bluetooth,
        AudioOutputKind::Display => LucideIcon::Monitor,
        AudioOutputKind::Speakers | AudioOutputKind::Other => LucideIcon::Speaker,
    }
}

pub(super) fn audio_output_kind_label(kind: AudioOutputKind) -> &'static str {
    match kind {
        AudioOutputKind::Speakers => "Speakers",
        AudioOutputKind::Headphones => "Headphones",
        AudioOutputKind::Headset => "Headset",
        AudioOutputKind::Bluetooth => "Bluetooth audio",
        AudioOutputKind::Display => "Display audio",
        AudioOutputKind::Other => "Audio output",
    }
}

pub(crate) fn create_bitmap_from_rgba(
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: u32,
    h: u32,
    rgba: &[u8],
) -> Option<ID2D1Bitmap1> {
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w == 0 || h == 0 || rgba.len() < expected {
        return None;
    }
    let mut pbgra = vec![0u8; expected];
    for (src, dst) in rgba[..expected]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pbgra.as_chunks_mut::<4>().0.iter_mut())
    {
        let a = src[3] as u16;
        dst[0] = ((src[2] as u16 * a + 127) / 255) as u8;
        dst[1] = ((src[1] as u16 * a + 127) / 255) as u8;
        dst[2] = ((src[0] as u16 * a + 127) / 255) as u8;
        dst[3] = src[3];
    }
    create_bitmap_from_pbgra(ctx, w, h, &pbgra)
}

pub(crate) fn create_bitmap_from_pbgra(
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: u32,
    h: u32,
    pbgra: &[u8],
) -> Option<ID2D1Bitmap1> {
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w == 0 || h == 0 || pbgra.len() < expected {
        return None;
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        colorContext: ManuallyDrop::new(None),
    };
    let created = unsafe {
        ctx.CreateBitmap(
            D2D_SIZE_U {
                width: w,
                height: h,
            },
            Some(pbgra.as_ptr().cast()),
            w * 4,
            &props,
        )
    };
    let _ = ManuallyDrop::into_inner(props.colorContext);
    created.ok()
}

pub(super) fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

pub(super) fn to_rounded_rect(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}
