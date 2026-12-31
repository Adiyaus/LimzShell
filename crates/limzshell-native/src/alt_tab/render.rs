use std::mem::ManuallyDrop;

use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;

use crate::gpu::{ensure_lazy_window_surface, is_device_lost};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use super::host::AltTabState;
use super::layout::card_close_button_rect;
use super::{ALTTAB_CANVAS_HEIGHT_DIP, ALTTAB_CANVAS_WIDTH_DIP, DECK_PAD_X_DIP};

pub(super) struct AltTabFormats {
    pub(super) header: IDWriteTextFormat,
    pub(super) hint: IDWriteTextFormat,
    pub(super) title: IDWriteTextFormat,
    pub(super) badge: IDWriteTextFormat,
}

impl AltTabState {
    pub(super) fn render_if_dirty(&mut self) -> bool {
        if !self.morph.is_visible() || !self.dirty {
            return false;
        }
        self.dirty = false;
        let w_px = (ALTTAB_CANVAS_WIDTH_DIP * self.scale).round().max(1.0) as u32;
        let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * self.scale).round().max(1.0) as u32;
        if ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            self.scale,
        ) {
            self.preview_bitmaps.clear();
            self.icon_bitmaps.clear();
        }
        if self.surface.is_none() {
            return false;
        }
        let res = self.draw_frame();
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                self.surface = None;
                self.preview_bitmaps.clear();
                self.icon_bitmaps.clear();
                let _ = self.gpu.borrow_mut().recreate();
                if ensure_lazy_window_surface(
                    &mut self.surface,
                    &self.gpu,
                    self.hwnd,
                    true,
                    w_px,
                    h_px,
                    self.scale,
                ) {
                    let _ = self.draw_frame();
                }
            }
        }
        true
    }

    pub(super) fn draw_frame(&self) -> windows::core::Result<()> {
        let Some(surface) = self.surface.as_ref() else {
            return Ok(());
        };
        let ctx = &surface.d2d_ctx;
        let p = self.palette;
        let clip_rect = RectF {
            x: 0.0,
            y: 0.0,
            width: self.embedded_w.clamp(1.0, ALTTAB_CANVAS_WIDTH_DIP),
            height: self.embedded_h.clamp(1.0, ALTTAB_CANVAS_HEIGHT_DIP),
        };
        let content_alpha = (self.morph.content_alpha() * self.embedded_alpha).clamp(0.0, 1.0);

        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            // Zero outer shell/border: merges inside BottomDockHost's vertical center_island.
            if content_alpha > 0.02
                && !self.windows.is_empty()
                && self.embedded_w > 8.0
                && self.embedded_h > 8.0
            {
                let clip_geom: windows::Win32::Graphics::Direct2D::ID2D1Geometry = self
                    .gpu
                    .borrow()
                    .d2d_factory
                    .CreateRoundedRectangleGeometry(&rr(clip_rect, 12.0))?
                    .into();
                let layer = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: to_d2d_rect(clip_rect),
                    geometricMask: ManuallyDrop::new(Some(clip_geom)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: content_alpha,
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                ctx.PushLayer(&layer, None);
                self.draw_cards_interior(p);
                ctx.PopLayer();
                let _ = ManuallyDrop::into_inner(layer.geometricMask);
                let _ = ManuallyDrop::into_inner(layer.opacityBrush);
            }

            ctx.EndDraw(None, None)?;
            let hr = surface.swap_chain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(windows::core::Error::from(hr));
            }
        }
        Ok(())
    }

    pub(super) fn draw_cards_interior(&self, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let ctx = &surface.d2d_ctx;
        let (avail_w, _) = self.active_viewport();
        let deck = self.deck_layout();
        if deck.cards.is_empty() {
            return;
        }
        let sample_card = deck.cards[0];
        let scroll = self.scroll_x.position;

        // Compact header strip: window counter + keyboard hint.
        let header_r = RectF {
            x: DECK_PAD_X_DIP,
            y: 7.0,
            width: (avail_w - DECK_PAD_X_DIP * 2.0).max(80.0),
            height: 16.0,
        };
        let counter = format!(
            "Windows \u{00B7} {} / {}",
            self.selected_idx + 1,
            self.windows.len()
        );
        self.draw_text(&counter, &self.formats.header, header_r, p.text_secondary);
        if avail_w >= 340.0 {
            self.draw_text(
                "Tab / \u{2190} \u{2192} \u{00B7} Del Close \u{00B7} Esc",
                &self.formats.hint,
                header_r,
                p.text_muted,
            );
        }

        unsafe {
            // Spring-animated selection highlight sliding horizontally in deck space.
            let sel_r = RectF {
                x: self.highlight_x.position - scroll,
                y: sample_card.y,
                width: sample_card.width,
                height: sample_card.height,
            };
            surface.solid_brush.SetColor(&p.tile_active_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(sel_r, 12.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.tile_active_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(sel_r, 12.0), &surface.solid_brush, 1.0, None);
            let sel_bar = RectF {
                x: sel_r.x + 22.0,
                y: sel_r.bottom() - 2.0,
                width: (sel_r.width - 44.0).max(16.0),
                height: 2.0,
            };
            surface.solid_brush.SetColor(&p.accent.to_d2d());
            ctx.FillRoundedRectangle(&rr(sel_bar, 1.0), &surface.solid_brush);

            for (abs_i, content_card) in deck.cards.into_iter().enumerate() {
                let card = RectF {
                    x: content_card.x - scroll,
                    ..content_card
                };
                if card.right() < -4.0 || card.x > avail_w + 4.0 {
                    continue;
                }
                let Some(win) = self.windows.get(abs_i) else {
                    continue;
                };
                if abs_i != self.selected_idx {
                    let bg = if self.hovered_card == Some(abs_i) {
                        p.hover_bg
                    } else {
                        p.card_bg
                    };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(card, 12.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(card, 12.0), &surface.solid_brush, 1.0, None);
                }

                // App icon (16x16) + truncated window title.
                let icon_r = RectF {
                    x: card.x + 8.0,
                    y: card.y + 7.0,
                    width: 16.0,
                    height: 16.0,
                };
                if let Some(icon_bmp) = self.icon_bitmaps.get(&win.hwnd) {
                    ctx.DrawBitmap(
                        icon_bmp,
                        Some(&to_d2d_rect(icon_r)),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    );
                } else {
                    surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(icon_r, 4.0), &surface.solid_brush);
                    let initial: String = win
                        .title
                        .chars()
                        .find(|c| c.is_alphanumeric())
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .unwrap_or_else(|| String::from("W"));
                    self.draw_text(&initial, &self.formats.badge, icon_r, p.text_secondary);
                }

                let is_hovered = self.hovered_card == Some(abs_i);
                let title_r = RectF {
                    x: card.x + 28.0,
                    y: card.y + 7.0,
                    width: (card.width - if is_hovered { 54.0 } else { 36.0 }).max(20.0),
                    height: 17.0,
                };
                self.draw_text(
                    &win.title,
                    &self.formats.title,
                    title_r,
                    if abs_i == self.selected_idx {
                        p.text_primary
                    } else {
                        p.text_body
                    },
                );

                if is_hovered {
                    let close_r = card_close_button_rect(card);
                    let close_hov = self.hovered_close_card == Some(abs_i);
                    let close_bg = if close_hov {
                        p.semantic_crimson_soft
                    } else {
                        p.hover_bg
                    };
                    let close_fg = if close_hov {
                        p.semantic_crimson
                    } else {
                        p.text_secondary
                    };
                    let cx = close_r.x + close_r.width * 0.5;
                    let cy = close_r.y + close_r.height * 0.5;
                    let circle = D2D1_ELLIPSE {
                        point: windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F {
                            x: cx,
                            y: cy,
                        },
                        radiusX: close_r.width * 0.5,
                        radiusY: close_r.height * 0.5,
                    };
                    surface.solid_brush.SetColor(&close_bg.to_d2d());
                    ctx.FillEllipse(&circle, &surface.solid_brush);
                    if close_hov {
                        surface
                            .solid_brush
                            .SetColor(&p.semantic_crimson.with_alpha(0.55).to_d2d());
                        ctx.DrawEllipse(&circle, &surface.solid_brush, 1.0, None);
                    }
                    let gpu = self.gpu.borrow();
                    draw_lucide_centered(
                        ctx,
                        &gpu,
                        &surface.solid_brush,
                        LucideIcon::X,
                        cx,
                        cy,
                        9.5,
                        close_fg,
                    );
                }

                // Rounded-clipped thumbnail frame (concentric R_inner = 12 - 6 = 6).
                let thumb_r = RectF {
                    x: card.x + 6.0,
                    y: card.y + 29.0,
                    width: (card.width - 12.0).max(24.0),
                    height: (card.height - 39.0).max(24.0),
                };
                let thumb_rr = rr(thumb_r, 6.0);
                surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&thumb_rr, &surface.solid_brush);

                if let Some(bmp) = self.preview_bitmaps.get(&win.hwnd) {
                    if let Ok(clip) = self
                        .gpu
                        .borrow()
                        .d2d_factory
                        .CreateRoundedRectangleGeometry(&thumb_rr)
                    {
                        let layer = D2D1_LAYER_PARAMETERS1 {
                            contentBounds: to_d2d_rect(thumb_r),
                            geometricMask: ManuallyDrop::new(Some(clip.into())),
                            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            maskTransform: Matrix3x2::identity(),
                            opacity: 1.0,
                            opacityBrush: ManuallyDrop::new(None),
                            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                        };
                        ctx.PushLayer(&layer, None);
                        ctx.DrawBitmap(
                            bmp,
                            Some(&to_d2d_rect(thumb_r)),
                            1.0,
                            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                            None,
                            None,
                        );
                        ctx.PopLayer();
                        let _ = ManuallyDrop::into_inner(layer.geometricMask);
                        let _ = ManuallyDrop::into_inner(layer.opacityBrush);
                    }
                } else {
                    let badge = if win.is_minimized {
                        "Minimized"
                    } else {
                        win.process_name.as_str()
                    };
                    self.draw_text(badge, &self.formats.badge, thumb_r, p.text_secondary);
                }

                surface.solid_brush.SetColor(&p.divider.to_d2d());
                ctx.DrawRoundedRectangle(&thumb_rr, &surface.solid_brush, 1.0, None);
            }
        }
    }

    pub(super) fn draw_text(&self, text: &str, fmt: &IDWriteTextFormat, rect: RectF, color: Rgba) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let wide: Vec<u16> = HSTRING::from(text).as_wide().to_vec();
        unsafe {
            surface.solid_brush.SetColor(&color.to_d2d());
            surface.d2d_ctx.DrawText(
                &wide,
                fmt,
                &to_d2d_rect(rect),
                &surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn rr(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}
