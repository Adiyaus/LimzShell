use std::mem::ManuallyDrop;

use limzshell_core::models::InstalledApp;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;

use crate::dock_state::PendingPowerConfirm;
use crate::gpu::{ensure_lazy_window_surface, is_device_lost};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use super::list::{az_jump_rail_metrics, search_power_button_rects, FlatAzEntry};
use super::state::{SearchHit, WinSearchState};
use super::{
    AZ_LETTERS, AZ_RAIL_TOP_OFFSET, SEARCH_BODY_HEIGHT_DIP, SEARCH_BODY_WIDTH_DIP,
    SEARCH_CANVAS_HEIGHT_DIP, SEARCH_CANVAS_WIDTH_DIP,
};

pub(super) struct SearchFormats {
    pub(super) input: IDWriteTextFormat,
    pub(super) section: IDWriteTextFormat,
    pub(super) item: IDWriteTextFormat,
    pub(super) small: IDWriteTextFormat,
    pub(super) center_small: IDWriteTextFormat,
    pub(super) trailing_small: IDWriteTextFormat,
    pub(super) calc_value: IDWriteTextFormat,
    pub(super) rail: IDWriteTextFormat,
    pub(super) monogram: IDWriteTextFormat,
}

impl WinSearchState {
    pub(super) fn render_if_dirty(&mut self) -> bool {
        if !self.morph.is_visible() || !self.dirty {
            return false;
        }
        self.dirty = false;

        if self.morph.is_open_or_opening() {
            let mut to_load = Vec::new();
            if self.query.trim().is_empty() {
                for &idx in &self.frequent_indices {
                    if let Some(a) = self.apps.get(idx) {
                        to_load.push(a.launch_path.clone());
                    }
                }
                for entry in self
                    .flat_az
                    .iter()
                    .skip(self.scroll_offset)
                    .take(self.visible_list_capacity())
                {
                    if let FlatAzEntry::App(idx) = entry {
                        if let Some(a) = self.apps.get(*idx) {
                            to_load.push(a.launch_path.clone());
                        }
                    }
                }
            } else {
                for &idx in self
                    .filtered_indices
                    .iter()
                    .skip(self.scroll_offset)
                    .take(self.visible_list_capacity())
                {
                    if let Some(a) = self.apps.get(idx) {
                        to_load.push(a.launch_path.clone());
                    }
                }
            }
            for path in to_load {
                self.ensure_icon(&path);
            }
        }

        let w_px = (SEARCH_CANVAS_WIDTH_DIP * self.scale).round().max(1.0) as u32;
        let h_px = (SEARCH_CANVAS_HEIGHT_DIP * self.scale).round().max(1.0) as u32;
        if ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            self.scale,
        ) {
            self.icon_bitmaps.clear();
        }
        if self.surface.is_none() {
            return false;
        }

        let res = self.draw_frame();
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                self.surface = None;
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
            width: self.embedded_w.clamp(1.0, SEARCH_CANVAS_WIDTH_DIP),
            height: self.embedded_h.clamp(1.0, SEARCH_CANVAS_HEIGHT_DIP),
        };
        let content_alpha = (self.morph.content_alpha() * self.embedded_alpha).clamp(0.0, 1.0);
        let settle_y = self.morph.content_settle_y();

        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            // Zero outer shell/border: seamlessly merges inside BottomDockHost's unified center_island.
            if content_alpha > 0.02 && self.embedded_w > 8.0 && self.embedded_h > 8.0 {
                let clip_geom: windows::Win32::Graphics::Direct2D::ID2D1Geometry = self
                    .gpu
                    .borrow()
                    .d2d_factory
                    .CreateRoundedRectangleGeometry(&rr(clip_rect, 14.0))?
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
                ctx.SetTransform(&Matrix3x2::translation(0.0, settle_y));
                self.draw_interior_content(p);
                ctx.SetTransform(&Matrix3x2::identity());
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

    pub(super) fn draw_interior_content(&self, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let ctx = &surface.d2d_ctx;
        let (bx, by) = self.body_origin();
        let w = SEARCH_BODY_WIDTH_DIP;
        let h = SEARCH_BODY_HEIGHT_DIP;

        unsafe {
            // Recessed Search Input Well (calm hairline border, zero neon cyan).
            let bar = RectF {
                x: bx + 16.0,
                y: by + 14.0,
                width: w - 32.0,
                height: 38.0,
            };
            surface.solid_brush.SetColor(&p.input_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(bar, 11.0), &surface.solid_brush);
            let bar_border = if self.query.is_empty() {
                p.input_border
            } else {
                p.input_focus_border
            };
            surface.solid_brush.SetColor(&bar_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(bar, 11.0), &surface.solid_brush, 1.0, None);

            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &surface.solid_brush,
                    LucideIcon::Search,
                    bar.x + 19.0,
                    bar.y + bar.height * 0.5,
                    15.0,
                    p.text_secondary,
                );
            }

            let input_text_r = RectF {
                x: bar.x + 36.0,
                y: bar.y,
                width: bar.width - 66.0,
                height: bar.height,
            };
            if self.query.is_empty() {
                self.draw_text(
                    "Search installed apps...",
                    &self.formats.input,
                    input_text_r,
                    p.text_muted,
                );
            } else {
                self.draw_text(
                    &self.query,
                    &self.formats.input,
                    input_text_r,
                    p.text_primary,
                );
                let clear_r = RectF {
                    x: bx + w - 42.0,
                    y: by + 21.0,
                    width: 24.0,
                    height: 24.0,
                };
                if self.hovered == SearchHit::ClearBtn {
                    surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(clear_r, 6.0), &surface.solid_brush);
                }
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &surface.solid_brush,
                    LucideIcon::X,
                    clear_r.x + clear_r.width * 0.5,
                    clear_r.y + clear_r.height * 0.5,
                    13.0,
                    if self.hovered == SearchHit::ClearBtn {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                );
            }

            if self.caret_visible {
                let prefix_chars = self.cursor_pos.min(self.query.chars().count());
                let approx_x = input_text_r.x + (prefix_chars as f32) * 7.8;
                let cx = approx_x.min(input_text_r.right() - 2.0);
                surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: cx,
                        y: bar.y + 9.0,
                    },
                    D2D_POINT_2F {
                        x: cx,
                        y: bar.bottom() - 9.0,
                    },
                    &surface.solid_brush,
                    1.4,
                    None,
                );
            }

            surface.solid_brush.SetColor(&p.divider.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: bx + 16.0,
                    y: by + 58.0,
                },
                D2D_POINT_2F {
                    x: bx + w - 16.0,
                    y: by + 58.0,
                },
                &surface.solid_brush,
                1.0,
                None,
            );

            if self.query.trim().is_empty() {
                // Section 1: 5-Column Frequent Apps Grid (borderless soft surface).
                self.draw_text(
                    "Frequent Apps",
                    &self.formats.section,
                    RectF {
                        x: bx + 16.0,
                        y: by + 64.0,
                        width: 200.0,
                        height: 16.0,
                    },
                    p.text_secondary,
                );
                let cell_w = (w - 32.0 - 32.0) / 5.0;
                for (i, &app_idx) in self.frequent_indices.iter().take(5).enumerate() {
                    let Some(app) = self.apps.get(app_idx) else {
                        continue;
                    };
                    let hov = self.hovered == SearchHit::FreqApp(i);
                    let cell = RectF {
                        x: bx + 16.0 + (i as f32) * (cell_w + 8.0),
                        y: if hov { by + 83.0 } else { by + 84.0 },
                        width: cell_w,
                        height: 62.0,
                    };
                    let bg = if hov { p.hover_bg } else { p.card_bg };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(cell, 10.0), &surface.solid_brush);

                    let icon_r = RectF {
                        x: cell.x + (cell.width - 32.0) * 0.5,
                        y: cell.y + 6.0,
                        width: 32.0,
                        height: 32.0,
                    };
                    self.draw_app_icon_or_monogram(app, icon_r, p);
                    let lbl_r = RectF {
                        x: cell.x + 5.0,
                        y: cell.y + 41.0,
                        width: cell.width - 10.0,
                        height: 17.0,
                    };
                    self.draw_text(
                        &app.name,
                        &self.formats.center_small,
                        lbl_r,
                        if hov { p.text_primary } else { p.text_body },
                    );
                }

                // Section 2: All Apps (A-Z) + non-overlapping 27-slot Jump Rail.
                self.draw_text(
                    "All Apps",
                    &self.formats.section,
                    RectF {
                        x: bx + 16.0,
                        y: by + 152.0,
                        width: 200.0,
                        height: 16.0,
                    },
                    p.text_secondary,
                );
                let rail_x = bx + w - 30.0;
                let row_w = rail_x - (bx + 24.0);
                let list_y = by + 172.0;
                let mut active_az_letter: Option<char> = None;
                for entry in self.flat_az.iter().take(self.scroll_offset + 1).rev() {
                    if let FlatAzEntry::Header(ch) = entry {
                        active_az_letter = Some(*ch);
                        break;
                    }
                }
                for (vis_i, entry) in self
                    .flat_az
                    .iter()
                    .skip(self.scroll_offset)
                    .take(10)
                    .enumerate()
                {
                    let ry = list_y + (vis_i as f32) * 33.0;
                    let row_r = RectF {
                        x: bx + 16.0,
                        y: ry,
                        width: row_w,
                        height: 31.0,
                    };
                    match entry {
                        FlatAzEntry::Header(ch) => {
                            let hdr = ch.to_string();
                            self.draw_text(
                                &hdr,
                                &self.formats.section,
                                RectF {
                                    x: row_r.x + 4.0,
                                    y: row_r.y,
                                    width: 22.0,
                                    height: row_r.height,
                                },
                                p.text_secondary,
                            );
                            surface.solid_brush.SetColor(&p.divider.to_d2d());
                            ctx.DrawLine(
                                D2D_POINT_2F {
                                    x: row_r.x + 24.0,
                                    y: row_r.y + row_r.height * 0.5,
                                },
                                D2D_POINT_2F {
                                    x: row_r.right() - 4.0,
                                    y: row_r.y + row_r.height * 0.5,
                                },
                                &surface.solid_brush,
                                1.0,
                                None,
                            );
                        }
                        FlatAzEntry::App(app_idx) => {
                            let Some(app) = self.apps.get(*app_idx) else {
                                continue;
                            };
                            let abs_i = self.scroll_offset + vis_i;
                            let is_sel = abs_i == self.selected_row;
                            let is_hov = self.hovered == SearchHit::ListRow(vis_i);
                            if is_sel || is_hov {
                                let bg = if is_sel { p.tile_active_bg } else { p.hover_bg };
                                surface.solid_brush.SetColor(&bg.to_d2d());
                                ctx.FillRoundedRectangle(&rr(row_r, 8.0), &surface.solid_brush);
                            }
                            if is_sel {
                                let bar_r = RectF {
                                    x: row_r.x + 2.0,
                                    y: row_r.y + 6.0,
                                    width: 2.5,
                                    height: 19.0,
                                };
                                surface.solid_brush.SetColor(&p.accent.to_d2d());
                                ctx.FillRoundedRectangle(&rr(bar_r, 1.25), &surface.solid_brush);
                            }
                            let icon_r = RectF {
                                x: row_r.x + 10.0,
                                y: row_r.y + 4.5,
                                width: 22.0,
                                height: 22.0,
                            };
                            self.draw_app_icon_or_monogram(app, icon_r, p);
                            self.draw_text(
                                &app.name,
                                &self.formats.item,
                                RectF {
                                    x: icon_r.right() + 10.0,
                                    y: row_r.y,
                                    width: row_r.width - 46.0,
                                    height: row_r.height,
                                },
                                if is_sel { p.text_primary } else { p.text_body },
                            );
                        }
                    }
                }

                // A-Z Jump Rail (`slot_height >= 13.5 DIP`, `18x13 DIP` active pill, zero overlap).
                let rail_y0 = by + AZ_RAIL_TOP_OFFSET;
                let (step, pill_h) = az_jump_rail_metrics();
                let active_pill_bg = if p.is_light {
                    Rgba::from_hex(0x0F172A, 0.12)
                } else {
                    Rgba::from_hex(0xFFFFFF, 0.14)
                };
                for (i, ch) in AZ_LETTERS.iter().enumerate() {
                    let slot_y = rail_y0 + (i as f32) * step;
                    let lr = RectF {
                        x: rail_x + 2.0,
                        y: slot_y + (step - pill_h) * 0.5,
                        width: 18.0,
                        height: pill_h,
                    };
                    let is_active_ch = active_az_letter == Some(*ch);
                    let is_hov_ch = self.hovered == SearchHit::AzLetter(i);
                    if is_hov_ch || is_active_ch {
                        surface.solid_brush.SetColor(&active_pill_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(lr, 4.0), &surface.solid_brush);
                    }
                    let col = if is_hov_ch || is_active_ch {
                        p.text_primary
                    } else {
                        p.text_muted
                    };
                    self.draw_text(&ch.to_string(), &self.formats.rail, lr, col);
                }
            } else {
                // Optional Quick Calculator Result card at top of query results.
                let mut list_y = by + 68.0;
                let has_calc = self.calc_result.is_some();
                if let Some(ref calc) = self.calc_result {
                    let calc_r = RectF {
                        x: bx + 16.0,
                        y: list_y,
                        width: w - 32.0,
                        height: 46.0,
                    };
                    let is_sel = self.selected_row == 0;
                    let is_hov = self.hovered == SearchHit::CalcResult;
                    let bg = if is_sel {
                        p.tile_active_bg
                    } else if is_hov {
                        p.hover_bg
                    } else {
                        p.card_bg
                    };
                    let bdr = if is_sel { p.accent } else { p.card_border };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(calc_r, 10.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&bdr.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(calc_r, 10.0), &surface.solid_brush, 1.0, None);
                    if is_sel {
                        let bar_r = RectF {
                            x: calc_r.x + 2.0,
                            y: calc_r.y + 10.0,
                            width: 2.5,
                            height: 26.0,
                        };
                        surface.solid_brush.SetColor(&p.accent.to_d2d());
                        ctx.FillRoundedRectangle(&rr(bar_r, 1.25), &surface.solid_brush);
                    }
                    self.draw_text(
                        &calc.display,
                        &self.formats.calc_value,
                        RectF {
                            x: calc_r.x + 14.0,
                            y: calc_r.y,
                            width: calc_r.width - 120.0,
                            height: calc_r.height,
                        },
                        p.text_primary,
                    );
                    self.draw_text(
                        "Enter to copy",
                        &self.formats.trailing_small,
                        RectF {
                            x: calc_r.right() - 104.0,
                            y: calc_r.y,
                            width: 90.0,
                            height: calc_r.height,
                        },
                        p.text_muted,
                    );
                    list_y += 54.0;
                }

                // Fuzzy search results list.
                if self.filtered_indices.is_empty() && !has_calc {
                    self.draw_text(
                        "No matching apps found",
                        &self.formats.item,
                        RectF {
                            x: bx + 20.0,
                            y: by + 88.0,
                            width: w - 40.0,
                            height: 28.0,
                        },
                        p.text_muted,
                    );
                } else {
                    let app_scroll = if has_calc {
                        self.scroll_offset.saturating_sub(1)
                    } else {
                        self.scroll_offset
                    };
                    let cap = self.visible_list_capacity();
                    for (vis_i, &app_idx) in self
                        .filtered_indices
                        .iter()
                        .skip(app_scroll)
                        .take(cap)
                        .enumerate()
                    {
                        let Some(app) = self.apps.get(app_idx) else {
                            continue;
                        };
                        let ry = list_y + (vis_i as f32) * 36.0;
                        let row_r = RectF {
                            x: bx + 16.0,
                            y: ry,
                            width: w - 32.0,
                            height: 34.0,
                        };
                        let abs_i = app_scroll + vis_i + usize::from(has_calc);
                        let is_sel = abs_i == self.selected_row;
                        let is_hov = self.hovered == SearchHit::ListRow(vis_i);
                        if is_sel || is_hov {
                            let bg = if is_sel { p.tile_active_bg } else { p.hover_bg };
                            surface.solid_brush.SetColor(&bg.to_d2d());
                            ctx.FillRoundedRectangle(&rr(row_r, 8.0), &surface.solid_brush);
                        }
                        if is_sel {
                            let bar_r = RectF {
                                x: row_r.x + 2.0,
                                y: row_r.y + 7.0,
                                width: 2.5,
                                height: 20.0,
                            };
                            surface.solid_brush.SetColor(&p.accent.to_d2d());
                            ctx.FillRoundedRectangle(&rr(bar_r, 1.25), &surface.solid_brush);
                        }
                        let icon_r = RectF {
                            x: row_r.x + 10.0,
                            y: row_r.y + 6.0,
                            width: 22.0,
                            height: 22.0,
                        };
                        self.draw_app_icon_or_monogram(app, icon_r, p);
                        self.draw_text(
                            &app.name,
                            &self.formats.item,
                            RectF {
                                x: icon_r.right() + 10.0,
                                y: row_r.y,
                                width: row_r.width - 48.0,
                                height: row_r.height,
                            },
                            if is_sel { p.text_primary } else { p.text_body },
                        );
                    }
                }
            }

            // Footer divider + subtle keycaps + non-truncating Power buttons.
            let foot_y = by + h - 38.0;
            surface.solid_brush.SetColor(&p.divider.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: bx + 16.0,
                    y: foot_y - 8.0,
                },
                D2D_POINT_2F {
                    x: bx + w - 16.0,
                    y: foot_y - 8.0,
                },
                &surface.solid_brush,
                1.0,
                None,
            );

            // Subtle keycap hints on left.
            let enter_cap = RectF {
                x: bx + 16.0,
                y: foot_y + 3.0,
                width: 38.0,
                height: 20.0,
            };
            surface.solid_brush.SetColor(&p.card_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(enter_cap, 5.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(enter_cap, 5.0), &surface.solid_brush, 1.0, None);
            self.draw_text(
                "Enter",
                &self.formats.center_small,
                enter_cap,
                p.text_secondary,
            );
            self.draw_text(
                "Launch",
                &self.formats.small,
                RectF {
                    x: enter_cap.right() + 6.0,
                    y: foot_y,
                    width: 44.0,
                    height: 26.0,
                },
                p.text_muted,
            );

            let esc_cap = RectF {
                x: enter_cap.right() + 56.0,
                y: foot_y + 3.0,
                width: 30.0,
                height: 20.0,
            };
            surface.solid_brush.SetColor(&p.card_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(esc_cap, 5.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(esc_cap, 5.0), &surface.solid_brush, 1.0, None);
            self.draw_text("Esc", &self.formats.center_small, esc_cap, p.text_secondary);
            self.draw_text(
                "Close",
                &self.formats.small,
                RectF {
                    x: esc_cap.right() + 6.0,
                    y: foot_y,
                    width: 40.0,
                    height: 26.0,
                },
                p.text_muted,
            );

            if self.power_confirm == PendingPowerConfirm::None {
                let rects = search_power_button_rects(bx, w, foot_y);
                let items = [
                    (
                        "Lock",
                        LucideIcon::Lock,
                        p.semantic_ice,
                        p.semantic_ice_soft,
                        SearchHit::PowerLock,
                    ),
                    (
                        "Sleep",
                        LucideIcon::Moon,
                        p.semantic_violet,
                        p.semantic_violet_soft,
                        SearchHit::PowerSleep,
                    ),
                    (
                        "Restart",
                        LucideIcon::RotateCw,
                        p.semantic_amber,
                        p.semantic_amber_soft,
                        SearchHit::PowerRestart,
                    ),
                    (
                        "Shut down",
                        LucideIcon::Power,
                        p.semantic_crimson,
                        p.semantic_crimson_soft,
                        SearchHit::PowerShutdown,
                    ),
                ];
                let gpu = self.gpu.borrow();
                for (r, (label, icon, tone, hover_tint, hit)) in rects.into_iter().zip(items) {
                    let hov = self.hovered == hit;
                    let bg = if hov { hover_tint } else { p.card_bg };
                    let bdr = if hov {
                        tone.with_alpha(0.45)
                    } else {
                        p.card_border
                    };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(r, 7.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&bdr.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(r, 7.0), &surface.solid_brush, 1.0, None);
                    draw_lucide_centered(
                        ctx,
                        &gpu,
                        &surface.solid_brush,
                        icon,
                        r.x + 12.0,
                        r.y + r.height * 0.5,
                        12.0,
                        if hov { tone } else { tone.with_alpha(0.82) },
                    );
                    self.draw_text(
                        label,
                        &self.formats.small,
                        RectF {
                            x: r.x + 21.0,
                            y: r.y,
                            width: r.width - 23.0,
                            height: r.height,
                        },
                        if hov { tone } else { p.text_body },
                    );
                }
            } else {
                let (prompt, tone, soft) = match self.power_confirm {
                    PendingPowerConfirm::Restart => {
                        ("Confirm Restart?", p.semantic_amber, p.semantic_amber_soft)
                    }
                    PendingPowerConfirm::Shutdown => (
                        "Confirm Shutdown?",
                        p.semantic_crimson,
                        p.semantic_crimson_soft,
                    ),
                    PendingPowerConfirm::None => ("", p.text_primary, p.interactive_bg),
                };
                let cancel_r = RectF {
                    x: bx + w - 16.0 - 62.0,
                    y: foot_y,
                    width: 62.0,
                    height: 26.0,
                };
                let yes_r = RectF {
                    x: cancel_r.x - 6.0 - 70.0,
                    y: foot_y,
                    width: 70.0,
                    height: 26.0,
                };
                self.draw_text(
                    prompt,
                    &self.formats.item,
                    RectF {
                        x: yes_r.x - 138.0,
                        y: foot_y,
                        width: 132.0,
                        height: 26.0,
                    },
                    tone,
                );
                let yes_bg = if self.hovered == SearchHit::PowerConfirmYes {
                    tone.with_alpha(if p.is_light { 0.22 } else { 0.28 })
                } else {
                    soft
                };
                surface.solid_brush.SetColor(&yes_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(yes_r, 7.0), &surface.solid_brush);
                surface
                    .solid_brush
                    .SetColor(&tone.with_alpha(0.50).to_d2d());
                ctx.DrawRoundedRectangle(&rr(yes_r, 7.0), &surface.solid_brush, 1.0, None);
                self.draw_text("Confirm", &self.formats.center_small, yes_r, tone);

                surface.solid_brush.SetColor(&p.interactive_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(cancel_r, 7.0), &surface.solid_brush);
                self.draw_text(
                    "Cancel",
                    &self.formats.center_small,
                    cancel_r,
                    p.text_secondary,
                );
            }
        }
    }

    pub(super) fn draw_app_icon_or_monogram(
        &self,
        app: &InstalledApp,
        rect: RectF,
        p: ThemePalette,
    ) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let key = app.launch_path.trim().to_ascii_lowercase();
        if let Some(bmp) = self.icon_bitmaps.get(&key) {
            unsafe {
                surface.d2d_ctx.DrawBitmap(
                    bmp,
                    Some(&to_d2d_rect(rect)),
                    1.0,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            }
        } else {
            unsafe {
                surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                surface
                    .d2d_ctx
                    .FillRoundedRectangle(&rr(rect, 6.0), &surface.solid_brush);
            }
            let init = app
                .name
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| String::from("A"));
            self.draw_text(&init, &self.formats.monogram, rect, p.text_primary);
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

pub(super) fn create_d2d_bitmap_rgba(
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
    let res = unsafe {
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
    res.ok()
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
