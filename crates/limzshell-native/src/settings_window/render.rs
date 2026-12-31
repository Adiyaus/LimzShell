use std::mem::ManuallyDrop;

use limzshell_core::models::{ShellBorderStyle, ShellShapeProfile};
use limzshell_core::services::updater::{current_app_version, UpdaterPhase};
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{IDWriteTextFormat, DWRITE_TEXT_RANGE};
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;

use crate::dock_state::BarPosition;
use crate::gpu::{ensure_lazy_window_surface, is_device_lost};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use super::host::SettingsState;
use super::types::format_updater_status_summary;
use super::{CONTENT_X, EYEBROW_GAP, EYEBROW_H, HEADER_H, SETTINGS_H, SETTINGS_W, SIDEBAR_W};

pub(super) struct SettingsFormats {
    pub(super) brand_title: IDWriteTextFormat,
    pub(super) header_title: IDWriteTextFormat,
    pub(super) eyebrow: IDWriteTextFormat,
    pub(super) row_label: IDWriteTextFormat,
    pub(super) row_subtitle: IDWriteTextFormat,
    pub(super) badge: IDWriteTextFormat,
    pub(super) pill: IDWriteTextFormat,
    pub(super) nav: IDWriteTextFormat,
}

impl SettingsState {
    pub(super) fn render_if_dirty(&mut self) -> bool {
        if !self.visible || !self.dirty {
            return false;
        }
        self.dirty = false;
        let w_px = (SETTINGS_W * self.scale).round().max(1.0) as u32;
        let h_px = (SETTINGS_H * self.scale).round().max(1.0) as u32;
        ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            self.scale,
        );
        if self.surface.is_none() {
            return false;
        }
        let res = self.draw_frame();
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                self.surface = None;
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

    fn draw_frame(&self) -> windows::core::Result<()> {
        let Some(surface) = self.surface.as_ref() else {
            return Ok(());
        };
        let ctx = &surface.d2d_ctx;
        let p = self.palette;

        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let inset = if self.embedded_mode { 1.0 } else { 2.0 };
            let shell_r = if self.embedded_mode {
                (self.embedded_radius - 1.0).max(4.0)
            } else {
                16.0
            };
            let clip_w = if self.embedded_mode {
                self.embedded_w.clamp(2.0, SETTINGS_W)
            } else {
                SETTINGS_W
            };
            let clip_h = if self.embedded_mode {
                self.embedded_h.clamp(2.0, SETTINGS_H)
            } else {
                SETTINGS_H
            };
            let shell = RectF {
                x: inset,
                y: inset,
                width: (SETTINGS_W - inset * 2.0).max(2.0),
                height: (SETTINGS_H - inset * 2.0).max(2.0),
            };
            let embedded_layer = if self.embedded_mode {
                let clip_rect = RectF {
                    x: inset,
                    y: inset,
                    width: (clip_w - inset * 2.0).max(1.0),
                    height: (clip_h - inset * 2.0).max(1.0),
                };
                let clip_r = shell_r
                    .min(clip_rect.width * 0.5)
                    .min(clip_rect.height * 0.5)
                    .max(1.0);
                let geom = self
                    .gpu
                    .borrow()
                    .d2d_factory
                    .CreateRoundedRectangleGeometry(&rr(clip_rect, clip_r))?;
                let params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: to_d2d_rect(clip_rect),
                    geometricMask: ManuallyDrop::new(Some(geom.into())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: self.embedded_alpha.clamp(0.0, 1.0),
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                ctx.PushLayer(&params, None);
                Some(params)
            } else {
                None
            };

            surface.solid_brush.SetColor(&p.surface_mid.to_d2d());
            ctx.FillRoundedRectangle(&rr(shell, shell_r), &surface.solid_brush);

            // Deeper left sidebar panel clipped to left column.
            ctx.PushAxisAlignedClip(
                &to_d2d_rect(RectF {
                    x: inset,
                    y: inset,
                    width: SIDEBAR_W - inset,
                    height: SETTINGS_H - inset * 2.0,
                }),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            surface.solid_brush.SetColor(&p.surface_bottom.to_d2d());
            ctx.FillRoundedRectangle(&rr(shell, shell_r), &surface.solid_brush);
            ctx.PopAxisAlignedClip();

            // Subtle 6% vertical hairline divider between sidebar and content pane.
            let sidebar_div = if p.is_light {
                Rgba::from_hex(0x0F172A, 0.08)
            } else {
                Rgba::from_hex(0xFFFFFF, 0.06)
            };
            surface.solid_brush.SetColor(&sidebar_div.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: SIDEBAR_W,
                    y: 2.0,
                },
                D2D_POINT_2F {
                    x: SIDEBAR_W,
                    y: SETTINGS_H - 2.0,
                },
                &surface.solid_brush,
                1.0,
                None,
            );

            // Top specular rim.
            surface.solid_brush.SetColor(&p.specular_top.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F { x: 18.0, y: 3.0 },
                D2D_POINT_2F {
                    x: SETTINGS_W - 18.0,
                    y: 3.0,
                },
                &surface.solid_brush,
                1.0,
                None,
            );

            // Restrained sidebar brand header: calm 26x26 glass well (no neon accent box).
            let brand_badge = RectF {
                x: 14.0,
                y: 16.0,
                width: 26.0,
                height: 26.0,
            };
            surface.solid_brush.SetColor(&p.well_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(brand_badge, 7.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&sidebar_div.to_d2d());
            ctx.DrawRoundedRectangle(&rr(brand_badge, 7.0), &surface.solid_brush, 1.0, None);
            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &surface.solid_brush,
                    LucideIcon::Settings,
                    brand_badge.x + brand_badge.width * 0.5,
                    brand_badge.y + brand_badge.height * 0.5,
                    13.5,
                    p.text_secondary,
                );
            }
            self.draw_text(
                "LimzShell",
                &self.formats.brand_title,
                RectF {
                    x: 48.0,
                    y: 13.0,
                    width: SIDEBAR_W - 56.0,
                    height: 18.0,
                },
                p.text_primary,
            );
            self.draw_tabular_text(
                current_app_version(),
                &self.formats.row_subtitle,
                RectF {
                    x: 48.0,
                    y: 31.0,
                    width: SIDEBAR_W - 56.0,
                    height: 14.0,
                },
                p.text_muted,
            );

            // Right header title + subtle hairline divider.
            self.draw_text(
                self.tab.title(),
                &self.formats.header_title,
                RectF {
                    x: CONTENT_X,
                    y: 13.0,
                    width: 280.0,
                    height: 22.0,
                },
                p.text_primary,
            );
            surface.solid_brush.SetColor(&sidebar_div.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: SIDEBAR_W + 1.0,
                    y: HEADER_H,
                },
                D2D_POINT_2F {
                    x: SETTINGS_W - 2.0,
                    y: HEADER_H,
                },
                &surface.solid_brush,
                1.0,
                None,
            );

            // Fixed chrome controls (sidebar tabs + close button).
            for (idx, ctrl) in self.layout.controls.iter().enumerate() {
                if ctrl.scroll_fixed {
                    self.draw_control(idx, ctrl, p);
                }
            }

            // Scrollable right content pane.
            ctx.PushAxisAlignedClip(
                &to_d2d_rect(RectF {
                    x: SIDEBAR_W + 1.0,
                    y: HEADER_H + 1.0,
                    width: SETTINGS_W - SIDEBAR_W - 3.0,
                    height: SETTINGS_H - HEADER_H - 3.0,
                }),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
            ctx.SetTransform(&Matrix3x2::translation(0.0, -self.scroll_y));

            if let Some(pv) = self.layout.preview_card {
                self.draw_live_bar_preview(pv, p);
            }

            for card in &self.layout.cards {
                if let Some(eyebrow) = card.eyebrow {
                    self.draw_text(
                        eyebrow,
                        &self.formats.eyebrow,
                        RectF {
                            x: card.rect.x + 2.0,
                            y: card.rect.y - EYEBROW_H - EYEBROW_GAP,
                            width: card.rect.width - 4.0,
                            height: EYEBROW_H,
                        },
                        p.text_muted,
                    );
                }
                surface.solid_brush.SetColor(&p.card_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(card.rect, 10.0), &surface.solid_brush);
                surface.solid_brush.SetColor(&p.card_border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(card.rect, 10.0), &surface.solid_brush, 1.0, None);
                for &div_y in &card.dividers {
                    surface.solid_brush.SetColor(&p.divider.to_d2d());
                    ctx.DrawLine(
                        D2D_POINT_2F {
                            x: card.rect.x + 14.0,
                            y: div_y,
                        },
                        D2D_POINT_2F {
                            x: card.rect.right() - 14.0,
                            y: div_y,
                        },
                        &surface.solid_brush,
                        1.0,
                        None,
                    );
                }
                for well in &card.wells {
                    surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(*well, 7.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(*well, 7.0), &surface.solid_brush, 1.0, None);
                }
            }

            for item in &self.layout.labels {
                let (fmt, col) = if item.is_subtitle {
                    (&self.formats.row_subtitle, p.text_secondary)
                } else {
                    (&self.formats.row_label, p.text_primary)
                };
                self.draw_text(item.text, fmt, item.rect, col);
            }

            for sc in &self.layout.shortcut_rows {
                let key_w = ((sc.keys.chars().count() as f32) * 6.5 + 18.0).clamp(44.0, 128.0);
                let key_h = 20.0_f32;
                let key_r = RectF {
                    x: sc.rect.right() - 14.0 - key_w,
                    y: sc.rect.y + (sc.rect.height - key_h) * 0.5,
                    width: key_w,
                    height: key_h,
                };
                self.draw_text(
                    sc.action,
                    &self.formats.row_label,
                    RectF {
                        x: sc.rect.x + 14.0,
                        y: sc.rect.y + (sc.rect.height - 16.0) * 0.5,
                        width: (key_r.x - sc.rect.x - 24.0).max(40.0),
                        height: 16.0,
                    },
                    p.text_body,
                );
                surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(key_r, 5.0), &surface.solid_brush);
                surface.solid_brush.SetColor(&p.card_border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(key_r, 5.0), &surface.solid_brush, 1.0, None);
                self.draw_text(sc.keys, &self.formats.badge, key_r, p.text_primary);
            }

            if let Some(badge_r) = self.layout.scale_badge_rect {
                surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(badge_r, 6.0), &surface.solid_brush);
                surface.solid_brush.SetColor(&p.card_border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(badge_r, 6.0), &surface.solid_brush, 1.0, None);
                let scale_s = format!("{}%", self.config.bottom_dock_scale_percent);
                self.draw_tabular_text(&scale_s, &self.formats.badge, badge_r, p.text_primary);
            }

            if let Some(hero) = self.layout.updates_hero_rect {
                self.draw_updates_hero_content(hero, p);
            }

            for (idx, ctrl) in self.layout.controls.iter().enumerate() {
                if !ctrl.scroll_fixed {
                    self.draw_control(idx, ctrl, p);
                }
            }

            ctx.SetTransform(&Matrix3x2::identity());
            ctx.PopAxisAlignedClip();

            // Subtle scroll indicator thumb when content exceeds viewport.
            let max_s = self.max_scroll();
            if max_s > 1.0 {
                let track_h = SETTINGS_H - HEADER_H - 20.0;
                let ratio =
                    ((SETTINGS_H - HEADER_H) / self.layout.content_height_dip).clamp(0.2, 0.9);
                let thumb_h = (track_h * ratio).max(28.0);
                let progress = (self.scroll_y / max_s).clamp(0.0, 1.0);
                let thumb_y = HEADER_H + 10.0 + progress * (track_h - thumb_h);
                let thumb = RectF {
                    x: SETTINGS_W - 8.0,
                    y: thumb_y,
                    width: 3.0,
                    height: thumb_h,
                };
                surface.solid_brush.SetColor(&p.text_muted.to_d2d());
                ctx.FillRoundedRectangle(&rr(thumb, 1.5), &surface.solid_brush);
            }

            // Crisp outer border only in standalone mode; embedded mode reuses BottomDockHost's shell border.
            if !self.embedded_mode {
                surface.solid_brush.SetColor(&p.border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(shell, shell_r), &surface.solid_brush, 1.0, None);
            }

            if let Some(layer_params) = embedded_layer {
                ctx.PopLayer();
                let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
                let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
            }

            ctx.EndDraw(None, None)?;
            let hr = surface.swap_chain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(windows::core::Error::from(hr));
            }
        }
        Ok(())
    }

    fn draw_live_bar_preview(&self, rect: RectF, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let ctx = &surface.d2d_ctx;
        let pos = BarPosition::from_config(&self.config);
        let cap_r = match self.config.shape_profile {
            ShellShapeProfile::Pill => 7.0,
            ShellShapeProfile::Squircle => 5.0,
            ShellShapeProfile::Sharp => 2.5,
        };
        let border_w = if self.config.border_style == ShellBorderStyle::Crisp {
            1.3
        } else {
            0.9
        };
        unsafe {
            // Miniature desktop backdrop inside rounded card.
            let backdrop_bg = if p.is_light {
                Rgba::from_hex(0xDCE5F2, 1.0)
            } else {
                p.well_bg
            };
            surface.solid_brush.SetColor(&backdrop_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(rect, 12.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(rect, 12.0), &surface.solid_brush, 1.0, None);

            // Subtle label in opposite vertical corner.
            let label_y = match pos {
                BarPosition::Top => rect.bottom() - 22.0,
                BarPosition::Bottom => rect.y + 8.0,
            };
            self.draw_text(
                "Live Preview",
                &self.formats.row_subtitle,
                RectF {
                    x: rect.x + 12.0,
                    y: label_y,
                    width: 120.0,
                    height: 14.0,
                },
                p.text_muted,
            );

            // 6 modular Floating Split Bar capsules: Stats | Weather | Pill | Apps | Controls | Settings.
            let widths = [52.0_f32, 30.0, 62.0, 92.0, 56.0, 16.0];
            let gap = 5.0;
            let bar_h = 15.0;
            let total_w: f32 = widths.iter().sum::<f32>() + gap * 5.0;
            let mut x = rect.x + (rect.width - total_w) * 0.5;
            let bar_y = match pos {
                BarPosition::Top => rect.y + 12.0,
                BarPosition::Bottom => rect.bottom() - 12.0 - bar_h,
            };

            for (i, w) in widths.into_iter().enumerate() {
                let cap = RectF {
                    x,
                    y: bar_y,
                    width: w,
                    height: bar_h,
                };
                surface.solid_brush.SetColor(&p.surface_mid.to_d2d());
                ctx.FillRoundedRectangle(&rr(cap, cap_r), &surface.solid_brush);
                surface.solid_brush.SetColor(&p.border.to_d2d());
                ctx.DrawRoundedRectangle(&rr(cap, cap_r), &surface.solid_brush, border_w, None);

                // Minimal interior cues per capsule.
                let cy = cap.y + cap.height * 0.5;
                match i {
                    0 => {
                        surface.solid_brush.SetColor(&p.text_secondary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 7.0,
                                    y: cy - 1.5,
                                    width: 16.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &surface.solid_brush,
                        );
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 28.0,
                                    y: cy - 1.5,
                                    width: 14.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &surface.solid_brush,
                        );
                    }
                    1 => {
                        surface.solid_brush.SetColor(&p.brightness_fill.to_d2d());
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: cap.x + 9.0,
                                    y: cy,
                                },
                                radiusX: 2.5,
                                radiusY: 2.5,
                            },
                            &surface.solid_brush,
                        );
                        surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 15.0,
                                    y: cy - 1.5,
                                    width: 9.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &surface.solid_brush,
                        );
                    }
                    2 => {
                        surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 15.0,
                                    y: cy - 2.0,
                                    width: 32.0,
                                    height: 4.0,
                                },
                                2.0,
                            ),
                            &surface.solid_brush,
                        );
                    }
                    3 => {
                        // Tiny Search glyph cue + hairline divider + 4 pinned app tiles.
                        {
                            let gpu = self.gpu.borrow();
                            draw_lucide_centered(
                                ctx,
                                &gpu,
                                &surface.solid_brush,
                                LucideIcon::Search,
                                cap.x + 9.0,
                                cy,
                                6.5,
                                p.text_secondary,
                            );
                        }
                        surface.solid_brush.SetColor(&p.divider.to_d2d());
                        ctx.DrawLine(
                            D2D_POINT_2F {
                                x: cap.x + 16.0,
                                y: cap.y + 3.5,
                            },
                            D2D_POINT_2F {
                                x: cap.x + 16.0,
                                y: cap.bottom() - 3.5,
                            },
                            &surface.solid_brush,
                            0.8,
                            None,
                        );
                        for k in 0..4 {
                            let col = if k == 1 { p.accent } else { p.text_secondary };
                            surface.solid_brush.SetColor(&col.to_d2d());
                            let ix = cap.x + 21.0 + (k as f32) * 16.5;
                            ctx.FillRoundedRectangle(
                                &rr(
                                    RectF {
                                        x: ix,
                                        y: cy - 3.5,
                                        width: 7.0,
                                        height: 7.0,
                                    },
                                    2.0,
                                ),
                                &surface.solid_brush,
                            );
                        }
                    }
                    4 => {
                        surface.solid_brush.SetColor(&p.text_secondary.to_d2d());
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 8.0,
                                    y: cy - 1.5,
                                    width: 18.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &surface.solid_brush,
                        );
                        ctx.FillRoundedRectangle(
                            &rr(
                                RectF {
                                    x: cap.x + 32.0,
                                    y: cy - 1.5,
                                    width: 16.0,
                                    height: 3.0,
                                },
                                1.5,
                            ),
                            &surface.solid_brush,
                        );
                    }
                    5 => {
                        surface.solid_brush.SetColor(&p.accent.to_d2d());
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: cap.x + cap.width * 0.5,
                                    y: cy,
                                },
                                radiusX: 2.6,
                                radiusY: 2.6,
                            },
                            &surface.solid_brush,
                        );
                    }
                    _ => {}
                }
                x += w + gap;
            }
        }
    }

    fn draw_updates_hero_content(&self, hero: RectF, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let ctx = &surface.d2d_ctx;
        unsafe {
            let icon_box = RectF {
                x: hero.x + 16.0,
                y: hero.y + 16.0,
                width: 36.0,
                height: 36.0,
            };
            surface.solid_brush.SetColor(&p.well_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(icon_box, 9.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(icon_box, 9.0), &surface.solid_brush, 1.0, None);
            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &surface.solid_brush,
                    LucideIcon::Settings,
                    icon_box.x + icon_box.width * 0.5,
                    icon_box.y + icon_box.height * 0.5,
                    17.0,
                    p.text_secondary,
                );
            }

            self.draw_text(
                "LimzShell",
                &self.formats.header_title,
                RectF {
                    x: icon_box.right() + 12.0,
                    y: hero.y + 16.0,
                    width: 110.0,
                    height: 22.0,
                },
                p.text_primary,
            );
            let ver_badge = RectF {
                x: icon_box.right() + 100.0,
                y: hero.y + 17.0,
                width: 56.0,
                height: 20.0,
            };
            surface.solid_brush.SetColor(&p.well_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(ver_badge, 6.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(ver_badge, 6.0), &surface.solid_brush, 1.0, None);
            let ver_str = format!("v{}", current_app_version());
            self.draw_tabular_text(&ver_str, &self.formats.badge, ver_badge, p.text_primary);

            let eng_pill = RectF {
                x: icon_box.right() + 12.0,
                y: hero.y + 42.0,
                width: 214.0,
                height: 18.0,
            };
            self.draw_text(
                "Rust + Direct2D + DirectComposition",
                &self.formats.row_subtitle,
                eng_pill,
                p.text_secondary,
            );

            // Live updater status line with semantic tone.
            let status_text = format_updater_status_summary(&self.updater_status.phase);
            let status_col = match self.updater_status.phase {
                UpdaterPhase::UpdateAvailable { .. } | UpdaterPhase::ReadyToInstall { .. } => {
                    p.accent
                }
                UpdaterPhase::UpToDate => p.semantic_emerald,
                UpdaterPhase::Error(_) => p.semantic_crimson,
                _ => p.text_secondary,
            };
            self.draw_text(
                "Software Update",
                &self.formats.row_label,
                RectF {
                    x: hero.x + 16.0,
                    y: hero.y + 82.0,
                    width: hero.width - 32.0,
                    height: 18.0,
                },
                p.text_primary,
            );
            self.draw_text(
                &status_text,
                &self.formats.row_subtitle,
                RectF {
                    x: hero.x + 16.0,
                    y: hero.y + 104.0,
                    width: hero.width - 32.0,
                    height: 18.0,
                },
                status_col,
            );

            // Progress bar while downloading.
            if let UpdaterPhase::Downloading { percent, .. } = self.updater_status.phase {
                let track = RectF {
                    x: hero.x + 16.0,
                    y: hero.y + 130.0,
                    width: hero.width - 32.0,
                    height: 6.0,
                };
                surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(track, 3.0), &surface.solid_brush);
                let fill_w = (track.width * (percent.min(100) as f32 / 100.0)).max(6.0);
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

    pub(super) fn draw_tabular_text(
        &self,
        text: &str,
        fmt: &IDWriteTextFormat,
        rect: RectF,
        color: Rgba,
    ) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        if text.is_empty() || rect.width <= 1.0 || rect.height <= 1.0 {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let dev = self.gpu.borrow();
        let Ok(layout) = (unsafe {
            dev.dwrite
                .CreateTextLayout(&wide, fmt, rect.width.max(1.0), rect.height.max(1.0))
        }) else {
            return;
        };
        unsafe {
            let _ = layout.SetTypography(
                &dev.tabular,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                },
            );
            surface.solid_brush.SetColor(&color.to_d2d());
            surface.d2d_ctx.DrawTextLayout(
                D2D_POINT_2F {
                    x: rect.x,
                    y: rect.y,
                },
                &layout,
                &surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }
}

pub(super) fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

pub(super) fn rr(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}
