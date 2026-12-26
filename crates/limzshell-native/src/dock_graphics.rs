use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::mem::ManuallyDrop;
use std::rc::Rc;

use limzshell_core::events::{WeatherIconKind, WeatherSnapshot};
use limzshell_core::models::{
    BottomDockLayoutMode, CaffeineStatus, PrivacyIndicatorState, ShellShapeProfile, SystemStats,
};
use limzshell_core::os::wic::image_bytes_to_rgba;
use limzshell_core::services::preview::RawWindowPreviewBgra;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1LinearGradientBrush, ID2D1PathGeometry1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;

use crate::dock_layout::{
    DockHitTarget, DockLayout, PreviewCardLayout, QuickControlsFlyoutLayout,
    SystemWeatherFlyoutLayout,
};
use crate::dock_state::{
    dock_island_radius, DockAppSlot, ATTACHED_WING_HEIGHT, ATTACHED_WING_WIDTH,
};
use crate::gpu::{is_device_lost, SharedGraphicsDevice, WindowRenderSurface};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

const MAX_GPU_ICON_CACHE: usize = 64;

pub struct DockRenderState<'a> {
    pub palette: ThemePalette,
    pub shape: ShellShapeProfile,
    pub layout: &'a DockLayout,
    pub stats: &'a SystemStats,
    pub weather: &'a WeatherSnapshot,
    pub privacy: &'a PrivacyIndicatorState,
    pub caffeine: CaffeineStatus,
    pub slots: &'a [DockAppSlot],
    pub volume_percent: u8,
    pub volume_muted: bool,
    pub brightness_supported: bool,
    pub brightness_percent: u8,
    pub clock_text: &'a str,
    pub battery_percent: Option<(u8, bool)>,
    pub hovered: DockHitTarget,
    pub pressed: DockHitTarget,
    pub hover_lift: f32,
    pub flyout_opacity: f32,
    pub preview_opacity: f32,
    pub preview_title: &'a str,
    pub preview_minimized: bool,
    pub preview_hwnd: Option<isize>,
}

struct DockTextFormats {
    metric_label: IDWriteTextFormat,
    metric_val: IDWriteTextFormat,
    weather_temp: IDWriteTextFormat,
    volume_pct: IDWriteTextFormat,
    monogram: IDWriteTextFormat,
    preview_title: IDWriteTextFormat,
    clock_center: IDWriteTextFormat,
    status_trailing: IDWriteTextFormat,
}

struct CachedPreviewBitmap {
    hwnd: isize,
    bitmap: ID2D1Bitmap1,
}

pub struct DockGraphicsEngine {
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    surface: WindowRenderSurface,
    formats: DockTextFormats,
    icon_bitmaps: HashMap<String, ID2D1Bitmap1>,
    preview_bitmap: Option<CachedPreviewBitmap>,
    cached_gradient: Option<(Rgba, Rgba, Rgba, ID2D1LinearGradientBrush)>,
}

impl DockGraphicsEngine {
    pub fn new(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) -> Result<Self, String> {
        let (surface, formats) = {
            let dev = gpu.borrow();
            let surface = dev.create_window_surface(hwnd, width_px, height_px, scale)?;
            let formats = create_dock_formats(&dev)?;
            (surface, formats)
        };
        Ok(Self {
            gpu,
            surface,
            formats,
            icon_bitmaps: HashMap::new(),
            preview_bitmap: None,
            cached_gradient: None,
        })
    }

    fn rebuild_for_current_device(&mut self) -> Result<(), String> {
        let gpu = Rc::clone(&self.gpu);
        let hwnd = self.surface.hwnd;
        let w = self.surface.width_px;
        let h = self.surface.height_px;
        let scale = self.surface.scale;
        *self = Self::new(gpu, hwnd, w, h, scale)?;
        Ok(())
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, scale: f32) -> Result<(), String> {
        let mut dev = self.gpu.borrow_mut();
        self.surface.resize(&mut dev, width_px, height_px, scale)?;
        self.cached_gradient = None;
        Ok(())
    }

    pub fn has_icon(&self, cache_key: &str) -> bool {
        self.icon_bitmaps.contains_key(cache_key)
    }

    /// Decodes raw PNG bytes directly via WIC into a GPU `ID2D1Bitmap1` (zero Base64).
    pub fn upload_icon_from_png(&mut self, cache_key: &str, png_bytes: &[u8]) {
        if self.icon_bitmaps.contains_key(cache_key) {
            return;
        }
        if self.icon_bitmaps.len() >= MAX_GPU_ICON_CACHE {
            if let Some(first_key) = self.icon_bitmaps.keys().next().cloned() {
                self.icon_bitmaps.remove(&first_key);
            }
        }
        let Some((w, h, rgba)) = image_bytes_to_rgba(png_bytes, 48) else {
            return;
        };
        if let Some(bmp) = create_bitmap_from_rgba(&self.surface.d2d_ctx, w, h, &rgba) {
            self.icon_bitmaps.insert(cache_key.to_string(), bmp);
        }
    }

    /// Evicts cached GPU icon bitmaps for apps no longer pinned or running.
    pub fn prune_unused_icons(&mut self, active_keys: &HashSet<String>) {
        self.icon_bitmaps.retain(|k, _| active_keys.contains(k));
    }

    /// Uploads a raw premultiplied BGRA preview frame directly to GPU `ID2D1Bitmap1`.
    pub fn upload_preview_pbgra(&mut self, frame: &RawWindowPreviewBgra) {
        if frame.width == 0 || frame.height == 0 || frame.pbgra.is_empty() {
            if self
                .preview_bitmap
                .as_ref()
                .is_some_and(|p| p.hwnd == frame.hwnd)
            {
                self.preview_bitmap = None;
            }
            return;
        }
        if let Some(bmp) = create_bitmap_from_pbgra(
            &self.surface.d2d_ctx,
            frame.width,
            frame.height,
            &frame.pbgra,
        ) {
            self.preview_bitmap = Some(CachedPreviewBitmap {
                hwnd: frame.hwnd,
                bitmap: bmp,
            });
        }
    }

    pub fn clear_preview_bitmap(&mut self) {
        self.preview_bitmap = None;
    }

    pub fn render(&mut self, state: &DockRenderState<'_>) -> Result<(), String> {
        if self.surface.generation != self.gpu.borrow().generation() {
            self.rebuild_for_current_device()?;
        }
        match self.draw_frame(state) {
            Ok(()) => Ok(()),
            Err(err) if is_device_lost(err.code()) => {
                self.gpu.borrow_mut().recreate()?;
                self.rebuild_for_current_device()?;
                self.draw_frame(state)
                    .map_err(|e| format!("dock render retry failed: {e:?}"))
            }
            Err(err) => Err(format!("dock render failed: {err:?}")),
        }
    }

    fn draw_frame(&mut self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let ctx = self.surface.d2d_ctx.clone();
        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let draw_res = self.paint_all(state);
            ctx.SetTransform(&Matrix3x2::identity());
            let end_res = ctx.EndDraw(None, None);
            draw_res?;
            end_res?;

            let hr = self.surface.swap_chain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(windows::core::Error::from(hr));
            }
        }
        Ok(())
    }

    fn paint_all(&mut self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let layout = state.layout;
        let palette = state.palette;

        if layout.layout_mode == BottomDockLayoutMode::FullWidthBar {
            let bar = RectF {
                x: 0.0,
                y: layout.row_y,
                width: layout.canvas_width,
                height: layout.row_height,
            };
            self.paint_full_width_bar(bar, palette)?;
        } else {
            let (top_r, bot_r) =
                dock_island_radius(layout.row_height, state.shape, layout.layout_mode);
            let attached = layout.layout_mode == BottomDockLayoutMode::AttachedIsland;

            self.paint_island_shell(layout.left_island, top_r, bot_r, attached, palette)?;
            self.paint_island_shell(layout.center_island, top_r, bot_r, attached, palette)?;
            self.paint_island_shell(layout.right_island, top_r, bot_r, attached, palette)?;
        }

        self.paint_left_island_content(state)?;
        self.paint_center_apps_content(state)?;
        self.paint_right_island_content(state)?;

        if let Some(ref sys) = layout.system_flyout {
            if state.flyout_opacity > 0.01 {
                self.paint_system_weather_flyout(sys, state)?;
            }
        }
        if let Some(ref ctrl) = layout.controls_flyout {
            if state.flyout_opacity > 0.01 {
                self.paint_quick_controls_flyout(ctrl, state)?;
            }
        }

        if let Some(ref preview) = layout.preview_card {
            if state.preview_opacity > 0.02 {
                self.paint_preview_card(preview, state)?;
            }
        }

        Ok(())
    }

    fn paint_full_width_bar(
        &mut self,
        bar: RectF,
        palette: ThemePalette,
    ) -> windows::core::Result<()> {
        let brush = self.surface_gradient(bar, palette)?;
        let ctx = &self.surface.d2d_ctx;
        unsafe {
            ctx.FillRectangle(&to_d2d_rect(bar), &brush);
            self.surface.solid_brush.SetColor(&palette.border.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: bar.x,
                    y: bar.y + 0.5,
                },
                D2D_POINT_2F {
                    x: bar.right(),
                    y: bar.y + 0.5,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );
            self.surface
                .solid_brush
                .SetColor(&palette.specular_top.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: bar.x,
                    y: bar.y + 1.5,
                },
                D2D_POINT_2F {
                    x: bar.right(),
                    y: bar.y + 1.5,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );
        }
        Ok(())
    }

    fn paint_island_shell(
        &mut self,
        rect: RectF,
        top_r: f32,
        bot_r: f32,
        attached_wings: bool,
        palette: ThemePalette,
    ) -> windows::core::Result<()> {
        let grad = self.surface_gradient(rect, palette)?;

        if attached_wings {
            let (fill_geom, stroke_geom) = self.build_attached_island_geometries(rect, top_r)?;
            let ctx = &self.surface.d2d_ctx;
            unsafe {
                ctx.FillGeometry(&fill_geom, &grad, None);
                self.surface.solid_brush.SetColor(&palette.border.to_d2d());
                ctx.DrawGeometry(&stroke_geom, &self.surface.solid_brush, 1.0, None);
            }
            return Ok(());
        }

        let r = top_r.min(bot_r).min(rect.height * 0.5).max(1.0);
        let shadow_rr = to_rounded_rect(
            RectF {
                x: rect.x - 1.0,
                y: rect.y + 3.0,
                width: rect.width + 2.0,
                height: rect.height + 2.0,
            },
            r + 1.0,
        );
        let rr = to_rounded_rect(rect, r);
        let ctx = &self.surface.d2d_ctx;
        unsafe {
            self.surface
                .solid_brush
                .SetColor(&palette.shadow_outer.to_d2d());
            ctx.FillRoundedRectangle(&shadow_rr, &self.surface.solid_brush);
            ctx.FillRoundedRectangle(&rr, &grad);

            // Specular top rim.
            self.surface
                .solid_brush
                .SetColor(&palette.specular_top.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: rect.x + r,
                    y: rect.y + 1.0,
                },
                D2D_POINT_2F {
                    x: rect.right() - r,
                    y: rect.y + 1.0,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );

            self.surface.solid_brush.SetColor(&palette.border.to_d2d());
            ctx.DrawRoundedRectangle(&rr, &self.surface.solid_brush, 1.0, None);
        }
        Ok(())
    }

    /// Builds a single unified path for an `AttachedIsland` with seamless concave bottom wings
    /// matching `edgeConcaveWingGeometry.ts` (zero alpha overlap seam).
    fn build_attached_island_geometries(
        &self,
        rect: RectF,
        top_r: f32,
    ) -> windows::core::Result<(ID2D1PathGeometry1, ID2D1PathGeometry1)> {
        let factory = &self.gpu.borrow().d2d_factory;
        let r = top_r
            .min(rect.height - ATTACHED_WING_HEIGHT)
            .min(rect.width * 0.5)
            .max(2.0);
        let w = ATTACHED_WING_WIDTH;
        let h = ATTACHED_WING_HEIGHT;
        let cx = w * 0.62;
        let cy = h * 0.68;

        let x0 = rect.x;
        let x1 = rect.right();
        let y0 = rect.y;
        let y1 = rect.bottom();
        let wing_top_y = y1 - h;

        let fill_geom: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
        let stroke_geom: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };

        unsafe {
            let sink = fill_geom.Open()?;
            sink.BeginFigure(D2D_POINT_2F { x: x0 - w, y: y1 }, D2D1_FIGURE_BEGIN_FILLED);
            // Left concave flare ascending into left vertical wall.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x0 - w + cx,
                    y: y1,
                },
                point2: D2D_POINT_2F {
                    x: x0,
                    y: wing_top_y + cy,
                },
                point3: D2D_POINT_2F {
                    x: x0,
                    y: wing_top_y,
                },
            });
            sink.AddLine(D2D_POINT_2F { x: x0, y: y0 + r });
            // Top-left rounded corner.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x0,
                    y: y0 + r * 0.45,
                },
                point2: D2D_POINT_2F {
                    x: x0 + r * 0.45,
                    y: y0,
                },
                point3: D2D_POINT_2F { x: x0 + r, y: y0 },
            });
            sink.AddLine(D2D_POINT_2F { x: x1 - r, y: y0 });
            // Top-right rounded corner.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x1 - r * 0.45,
                    y: y0,
                },
                point2: D2D_POINT_2F {
                    x: x1,
                    y: y0 + r * 0.45,
                },
                point3: D2D_POINT_2F { x: x1, y: y0 + r },
            });
            sink.AddLine(D2D_POINT_2F {
                x: x1,
                y: wing_top_y,
            });
            // Right concave flare descending to bottom edge.
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x1,
                    y: wing_top_y + cy,
                },
                point2: D2D_POINT_2F {
                    x: x1 + w - cx,
                    y: y1,
                },
                point3: D2D_POINT_2F { x: x1 + w, y: y1 },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;

            // Open stroke along the outer edge (skipping bottom screen edge).
            let s = stroke_geom.Open()?;
            s.BeginFigure(
                D2D_POINT_2F {
                    x: x0 - w,
                    y: y1 - 0.5,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x0 - w + cx,
                    y: y1 - 0.5,
                },
                point2: D2D_POINT_2F {
                    x: x0 + 0.5,
                    y: wing_top_y + cy,
                },
                point3: D2D_POINT_2F {
                    x: x0 + 0.5,
                    y: wing_top_y,
                },
            });
            s.AddLine(D2D_POINT_2F {
                x: x0 + 0.5,
                y: y0 + r,
            });
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x0 + 0.5,
                    y: y0 + r * 0.45,
                },
                point2: D2D_POINT_2F {
                    x: x0 + r * 0.45,
                    y: y0 + 0.5,
                },
                point3: D2D_POINT_2F {
                    x: x0 + r,
                    y: y0 + 0.5,
                },
            });
            s.AddLine(D2D_POINT_2F {
                x: x1 - r,
                y: y0 + 0.5,
            });
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x1 - r * 0.45,
                    y: y0 + 0.5,
                },
                point2: D2D_POINT_2F {
                    x: x1 - 0.5,
                    y: y0 + r * 0.45,
                },
                point3: D2D_POINT_2F {
                    x: x1 - 0.5,
                    y: y0 + r,
                },
            });
            s.AddLine(D2D_POINT_2F {
                x: x1 - 0.5,
                y: wing_top_y,
            });
            s.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: x1 - 0.5,
                    y: wing_top_y + cy,
                },
                point2: D2D_POINT_2F {
                    x: x1 + w - cx,
                    y: y1 - 0.5,
                },
                point3: D2D_POINT_2F {
                    x: x1 + w,
                    y: y1 - 0.5,
                },
            });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            s.Close()?;
        }

        Ok((fill_geom, stroke_geom))
    }

    fn paint_left_island_content(&self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;

        let cpu_val = format!(
            "{:>2}%",
            state.stats.cpu_usage_percent.round().clamp(0.0, 99.0) as u32
        );
        let ram_val = format!(
            "{:>2}%",
            state.stats.memory_usage_percent.round().clamp(0.0, 99.0) as u32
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

        // Subtle vertical divider before weather.
        let div_x = layout.weather_rect.x - 4.0;
        self.draw_vertical_divider(div_x, layout.row_y, layout.row_height, p.divider_zone);

        // Weather icon + tabular temp (honest fallback "--°" when offline/loading).
        let icon_cx = layout.weather_rect.x + 10.0;
        let icon_cy = layout.row_y + layout.row_height * 0.5;
        let weather_tone = if state.weather.is_offline || state.weather.temperature_c.is_none() {
            p.text_muted
        } else {
            match state.weather.icon_kind {
                WeatherIconKind::Sun => p.semantic_amber,
                WeatherIconKind::Moon => p.accent,
                WeatherIconKind::Rain | WeatherIconKind::Storm | WeatherIconKind::Snow => {
                    p.semantic_ice
                }
                WeatherIconKind::Cloud => p.text_secondary,
            }
        };
        self.draw_weather_glyph(icon_cx, icon_cy, state.weather.icon_kind, weather_tone);

        let temp_str = match state.weather.temperature_c {
            Some(c) => format!("{c}\u{00B0}"),
            None => String::from("--\u{00B0}"),
        };
        let temp_rect = RectF {
            x: layout.weather_rect.x + 20.0,
            y: layout.row_y,
            width: layout.weather_rect.width - 20.0,
            height: layout.row_height,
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

        // Privacy indicator dot (only when mic or camera is actually active).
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

        // Caffeine interactive toggle button.
        let caff_r = ThemePalette::small_radius(state.shape);
        let caff_hovered = state.hovered == DockHitTarget::CaffeineButton;
        let caff_pressed = state.pressed == DockHitTarget::CaffeineButton;
        let caff_bg = if state.caffeine.active {
            p.accent_soft
        } else if caff_pressed {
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
                    &to_rounded_rect(layout.caffeine_btn, caff_r),
                    &self.surface.solid_brush,
                );
            }
        }
        let caff_color = if state.caffeine.active {
            p.accent
        } else if caff_hovered {
            p.text_primary
        } else {
            p.text_secondary
        };
        self.draw_caffeine_glyph(
            layout.caffeine_btn.x + layout.caffeine_btn.width * 0.5,
            layout.caffeine_btn.y + layout.caffeine_btn.height * 0.5,
            caff_color,
        );

        Ok(())
    }

    fn paint_center_apps_content(&self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;

        if let Some(sep_x) = layout.separator_x {
            self.draw_vertical_divider(sep_x, layout.row_y, layout.row_height, p.divider_zone);
        }

        let slot_r = ThemePalette::control_radius(state.shape);
        let ctx = &self.surface.d2d_ctx;

        for (idx, slot_rect) in layout.app_slots.iter().enumerate() {
            let Some(app) = state.slots.get(idx) else {
                break;
            };
            let is_hovered = state.hovered == DockHitTarget::AppSlot(idx);
            let is_pressed = state.pressed == DockHitTarget::AppSlot(idx);
            let lift = if is_hovered {
                state.hover_lift * 2.5
            } else {
                0.0
            };
            let scale_bump = if is_pressed {
                -1.0
            } else if is_hovered {
                state.hover_lift * 1.5
            } else {
                0.0
            };

            if is_hovered || is_pressed || app.is_focused {
                let bg = if is_pressed {
                    p.pressed_bg
                } else if is_hovered {
                    p.hover_bg
                } else {
                    p.interactive_bg
                };
                unsafe {
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(*slot_rect, slot_r),
                        &self.surface.solid_brush,
                    );
                }
            }

            let draw_icon_size = (layout.icon_size + scale_bump * 2.0).max(14.0);
            let icon_rect = RectF {
                x: slot_rect.x + (slot_rect.width - draw_icon_size) * 0.5,
                y: slot_rect.y + (slot_rect.height - draw_icon_size) * 0.5 - lift,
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
                        1.0,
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
            if app.is_running() {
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
        Ok(())
    }

    fn paint_right_island_content(&self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let hovered = state.hovered == DockHitTarget::VolumeButton;
        let pressed = state.pressed == DockHitTarget::VolumeButton;

        if hovered || pressed {
            let bg = if pressed { p.pressed_bg } else { p.hover_bg };
            let r = ThemePalette::small_radius(state.shape);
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
        } else if hovered {
            p.text_primary
        } else {
            p.text_secondary
        };
        let spk_cx = layout.volume_btn.x + 12.0;
        let spk_cy = layout.volume_btn.y + layout.volume_btn.height * 0.5;
        self.draw_speaker_glyph(
            spk_cx,
            spk_cy,
            state.volume_muted || state.volume_percent == 0,
            spk_color,
        );

        let pct_text = if state.volume_muted {
            String::from("Mute")
        } else {
            format!("{}%", state.volume_percent.min(100))
        };
        let pct_rect = RectF {
            x: layout.volume_btn.x + 22.0,
            y: layout.volume_btn.y,
            width: layout.volume_btn.width - 26.0,
            height: layout.volume_btn.height,
        };
        self.draw_tabular_text(
            &pct_text,
            &self.formats.volume_pct,
            pct_rect,
            if state.volume_muted {
                p.semantic_crimson
            } else {
                p.text_primary
            },
        )?;

        if let Some(status_rect) = layout.fullwidth_status_rect {
            self.draw_vertical_divider(
                status_rect.x - 4.0,
                layout.row_y,
                layout.row_height,
                p.divider_zone,
            );
            let status_text = match state.battery_percent {
                Some((pct, charging)) => {
                    let chg = if charging { "+" } else { "" };
                    format!("{pct}%{chg}  {}", state.clock_text)
                }
                None => state.clock_text.to_string(),
            };
            self.draw_tabular_text(
                &status_text,
                &self.formats.status_trailing,
                status_rect,
                p.text_primary,
            )?;
        }

        Ok(())
    }

    fn paint_system_weather_flyout(
        &mut self,
        fly: &SystemWeatherFlyoutLayout,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let p = state.palette;
        let alpha = state.flyout_opacity.clamp(0.0, 1.0);
        let card = fly.card;
        let r = 14.0;
        let grad = self.surface_gradient(card, p)?;
        let ctx = &self.surface.d2d_ctx;

        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: to_d2d_rect(card.inflated(6.0, 8.0)),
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

            // CPU metric + progress bar.
            let cpu_pct = state.stats.cpu_usage_percent.clamp(0.0, 100.0);
            let cpu_val = format!("{:.0}%", cpu_pct.round());
            self.draw_plain_text(
                "CPU",
                &self.formats.metric_label,
                fly.cpu_label,
                p.text_secondary,
            )?;
            self.draw_tabular_text(
                &cpu_val,
                &self.formats.metric_val,
                fly.cpu_label,
                p.text_primary,
            )?;
            self.draw_progress_bar(fly.cpu_bar, cpu_pct / 100.0, p.well_bg, p.accent);

            // RAM metric (`used / total GB`) + progress bar.
            let ram_pct = state.stats.memory_usage_percent.clamp(0.0, 100.0);
            let used_gb = state.stats.memory_used_mb as f32 / 1024.0;
            let total_gb = (state.stats.memory_total_mb as f32 / 1024.0).max(0.1);
            let ram_val = format!("{used_gb:.1} / {total_gb:.1} GB ({:.0}%)", ram_pct.round());
            self.draw_plain_text(
                "Memory",
                &self.formats.metric_label,
                fly.ram_label,
                p.text_secondary,
            )?;
            self.draw_tabular_text(
                &ram_val,
                &self.formats.metric_val,
                fly.ram_label,
                p.text_primary,
            )?;
            self.draw_progress_bar(fly.ram_bar, ram_pct / 100.0, p.well_bg, p.semantic_ice);

            self.draw_horizontal_divider(
                card.x + 14.0,
                card.right() - 14.0,
                fly.proc_header.y - 5.0,
                p.divider,
            );

            // Top running processes (polled only while flyout is open).
            self.draw_plain_text(
                "Top Processes",
                &self.formats.metric_label,
                fly.proc_header,
                p.text_secondary,
            )?;
            if state.stats.top_processes.is_empty() {
                if let Some(first_row) = fly.proc_rows.first() {
                    self.draw_plain_text(
                        "Sampling active processes...",
                        &self.formats.metric_label,
                        *first_row,
                        p.text_muted,
                    )?;
                }
            } else {
                for (row_rect, proc_item) in
                    fly.proc_rows.iter().zip(state.stats.top_processes.iter())
                {
                    let name_rect = RectF {
                        x: row_rect.x,
                        y: row_rect.y,
                        width: (row_rect.width - 104.0).max(60.0),
                        height: row_rect.height,
                    };
                    let val_rect = RectF {
                        x: name_rect.right() + 4.0,
                        y: row_rect.y,
                        width: 100.0,
                        height: row_rect.height,
                    };
                    self.draw_plain_text(
                        &proc_item.name,
                        &self.formats.preview_title,
                        name_rect,
                        p.text_body,
                    )?;
                    let stat = format!("{:.1}%  {} MB", proc_item.cpu_percent, proc_item.memory_mb);
                    self.draw_tabular_text(
                        &stat,
                        &self.formats.status_trailing,
                        val_rect,
                        p.text_secondary,
                    )?;
                }
            }

            // Privacy status row (Mic / Camera).
            self.draw_horizontal_divider(
                card.x + 14.0,
                card.right() - 14.0,
                fly.privacy_row.y - 4.0,
                p.divider,
            );
            let mic_str = if state.privacy.mic_active {
                if state.privacy.mic_muted {
                    "Mic Muted"
                } else {
                    "Mic Active"
                }
            } else {
                "Mic Idle"
            };
            let cam_str = if state.privacy.camera_active {
                "Camera Active"
            } else {
                "Camera Idle"
            };
            let priv_text = format!("Privacy: {mic_str} / {cam_str}");
            let priv_col = if state.privacy.camera_active {
                p.semantic_emerald
            } else if state.privacy.mic_active {
                p.semantic_amber
            } else {
                p.text_secondary
            };
            self.draw_plain_text(
                &priv_text,
                &self.formats.metric_label,
                fly.privacy_row,
                priv_col,
            )?;

            // Weather detail + Refresh + Caffeine quick toggle.
            self.draw_horizontal_divider(
                card.x + 14.0,
                card.right() - 14.0,
                fly.weather_section.y - 4.0,
                p.divider,
            );
            let wx_icon_cx = fly.weather_section.x + 9.0;
            let wx_icon_cy = fly.weather_section.y + 18.0;
            let wx_tone = if state.weather.is_offline || state.weather.temperature_c.is_none() {
                p.text_muted
            } else {
                match state.weather.icon_kind {
                    WeatherIconKind::Sun => p.semantic_amber,
                    WeatherIconKind::Moon => p.accent,
                    WeatherIconKind::Rain | WeatherIconKind::Storm | WeatherIconKind::Snow => {
                        p.semantic_ice
                    }
                    WeatherIconKind::Cloud => p.text_secondary,
                }
            };
            self.draw_weather_glyph(wx_icon_cx, wx_icon_cy, state.weather.icon_kind, wx_tone);

            let city_text = if state.weather.city.is_empty() {
                if state.weather.is_offline {
                    "Weather Offline"
                } else {
                    "Locating..."
                }
            } else {
                state.weather.city.as_str()
            };
            let cond_line = match state.weather.temperature_c {
                Some(c) => format!("{c}\u{00B0}  {}", state.weather.condition_label),
                None => String::from("--\u{00B0}  Unavailable"),
            };
            let city_rect = RectF {
                x: fly.weather_section.x + 22.0,
                y: fly.weather_section.y + 1.0,
                width: (fly.weather_section.width - 22.0).max(40.0),
                height: 16.0,
            };
            let cond_rect = RectF {
                x: fly.weather_section.x + 22.0,
                y: fly.weather_section.y + 18.0,
                width: (fly.weather_section.width - 22.0).max(40.0),
                height: 16.0,
            };
            self.draw_plain_text(
                city_text,
                &self.formats.preview_title,
                city_rect,
                p.text_primary,
            )?;
            self.draw_tabular_text(
                &cond_line,
                &self.formats.metric_label,
                cond_rect,
                p.text_secondary,
            )?;

            // Refresh button.
            self.draw_flyout_action_button(
                fly.weather_refresh_btn,
                "Refresh",
                false,
                state.hovered == DockHitTarget::FlyoutWeatherRefreshButton,
                state.pressed == DockHitTarget::FlyoutWeatherRefreshButton,
                p,
            )?;

            // Quick Caffeine button.
            self.draw_flyout_action_button(
                fly.caffeine_btn,
                if state.caffeine.active {
                    "Awake"
                } else {
                    "Sleep"
                },
                state.caffeine.active,
                state.hovered == DockHitTarget::FlyoutCaffeineButton,
                state.pressed == DockHitTarget::FlyoutCaffeineButton,
                p,
            )?;

            Ok(())
        })();

        unsafe {
            ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        draw_res
    }

    fn paint_quick_controls_flyout(
        &mut self,
        fly: &QuickControlsFlyoutLayout,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let p = state.palette;
        let alpha = state.flyout_opacity.clamp(0.0, 1.0);
        let card = fly.card;
        let r = 14.0;
        let grad = self.surface_gradient(card, p)?;
        let ctx = &self.surface.d2d_ctx;

        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: to_d2d_rect(card.inflated(6.0, 8.0)),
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

            // Mute toggle button.
            let mute_hov = state.hovered == DockHitTarget::FlyoutVolumeMuteButton;
            let mute_prs = state.pressed == DockHitTarget::FlyoutVolumeMuteButton;
            let mute_bg = if state.volume_muted {
                p.semantic_crimson_soft
            } else if mute_prs {
                p.pressed_bg
            } else if mute_hov {
                p.hover_bg
            } else {
                p.interactive_bg
            };
            unsafe {
                self.surface.solid_brush.SetColor(&mute_bg.to_d2d());
                ctx.FillRoundedRectangle(
                    &to_rounded_rect(fly.vol_mute_btn, 7.0),
                    &self.surface.solid_brush,
                );
            }
            self.draw_speaker_glyph(
                fly.vol_mute_btn.x + fly.vol_mute_btn.width * 0.5,
                fly.vol_mute_btn.y + fly.vol_mute_btn.height * 0.5,
                state.volume_muted || state.volume_percent == 0,
                if state.volume_muted {
                    p.semantic_crimson
                } else {
                    p.text_primary
                },
            );

            // Volume label, value, and interactive slider.
            self.draw_plain_text(
                "Volume",
                &self.formats.preview_title,
                fly.vol_label,
                p.text_primary,
            )?;
            let vol_str = if state.volume_muted {
                String::from("Muted")
            } else {
                format!("{}%", state.volume_percent.min(100))
            };
            self.draw_tabular_text(
                &vol_str,
                &self.formats.volume_pct,
                fly.vol_value,
                if state.volume_muted {
                    p.semantic_crimson
                } else {
                    p.text_secondary
                },
            )?;
            let vol_ratio = if state.volume_muted {
                0.0
            } else {
                (state.volume_percent.min(100) as f32) / 100.0
            };
            self.draw_slider(
                fly.vol_slider_track,
                vol_ratio,
                p.well_bg,
                if state.volume_muted {
                    p.text_muted
                } else {
                    p.accent
                },
                p.text_primary,
                state.hovered == DockHitTarget::FlyoutVolumeSlider
                    || state.pressed == DockHitTarget::FlyoutVolumeSlider,
            );

            self.draw_horizontal_divider(
                card.x + 14.0,
                card.right() - 14.0,
                fly.bright_label.y - 10.0,
                p.divider,
            );

            // Brightness label, value, and interactive slider.
            self.draw_plain_text(
                "Brightness",
                &self.formats.preview_title,
                fly.bright_label,
                if state.brightness_supported {
                    p.text_primary
                } else {
                    p.text_muted
                },
            )?;
            let bright_str = if state.brightness_supported {
                format!("{}%", state.brightness_percent.min(100))
            } else {
                String::from("N/A")
            };
            self.draw_tabular_text(
                &bright_str,
                &self.formats.volume_pct,
                fly.bright_value,
                p.text_secondary,
            )?;
            let bright_ratio = if state.brightness_supported {
                (state.brightness_percent.min(100) as f32) / 100.0
            } else {
                0.0
            };
            self.draw_slider(
                fly.bright_slider_track,
                bright_ratio,
                p.well_bg,
                if state.brightness_supported {
                    p.semantic_amber
                } else {
                    p.text_muted
                },
                if state.brightness_supported {
                    p.text_primary
                } else {
                    p.text_muted
                },
                state.brightness_supported
                    && (state.hovered == DockHitTarget::FlyoutBrightnessSlider
                        || state.pressed == DockHitTarget::FlyoutBrightnessSlider),
            );

            Ok(())
        })();

        unsafe {
            ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        draw_res
    }

    fn draw_progress_bar(&self, track: RectF, ratio: f32, bg: Rgba, fill: Rgba) {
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

    fn draw_slider(
        &self,
        track: RectF,
        ratio: f32,
        bg: Rgba,
        fill: Rgba,
        thumb_col: Rgba,
        active: bool,
    ) {
        self.draw_progress_bar(track, ratio, bg, fill);
        let thumb_x = track.x + track.width * ratio.clamp(0.0, 1.0);
        let thumb_y = track.y + track.height * 0.5;
        let thumb_r = if active { 6.5 } else { 5.5 };
        unsafe {
            self.surface.solid_brush.SetColor(&thumb_col.to_d2d());
            self.surface.d2d_ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: thumb_x,
                        y: thumb_y,
                    },
                    radiusX: thumb_r,
                    radiusY: thumb_r,
                },
                &self.surface.solid_brush,
            );
        }
    }

    fn draw_horizontal_divider(&self, x0: f32, x1: f32, y: f32, color: Rgba) {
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

    fn draw_flyout_action_button(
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

    fn paint_preview_card(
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
            let cx = preview.close_btn.x + preview.close_btn.width * 0.5;
            let cy = preview.close_btn.y + preview.close_btn.height * 0.5;
            let stroke = &self.gpu.borrow().round_stroke;
            unsafe {
                self.surface.solid_brush.SetColor(&x_col.to_d2d());
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: cx - 3.5,
                        y: cy - 3.5,
                    },
                    D2D_POINT_2F {
                        x: cx + 3.5,
                        y: cy + 3.5,
                    },
                    &self.surface.solid_brush,
                    1.5,
                    stroke,
                );
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: cx + 3.5,
                        y: cy - 3.5,
                    },
                    D2D_POINT_2F {
                        x: cx - 3.5,
                        y: cy + 3.5,
                    },
                    &self.surface.solid_brush,
                    1.5,
                    stroke,
                );
            }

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

    fn draw_metric_pair(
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
            width: 26.0,
            height: rect.height,
        };
        let val_rect = RectF {
            x: rect.x + 26.0,
            y: rect.y,
            width: (rect.width - 26.0).max(24.0),
            height: rect.height,
        };
        self.draw_plain_text(label, &self.formats.metric_label, label_rect, label_col)?;
        self.draw_tabular_text(value, &self.formats.metric_val, val_rect, val_col)
    }

    fn draw_vertical_divider(&self, x: f32, row_y: f32, row_h: f32, color: Rgba) {
        let inset = (row_h * 0.24).clamp(6.0, 12.0);
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x,
                    y: row_y + inset,
                },
                D2D_POINT_2F {
                    x,
                    y: row_y + row_h - inset,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );
        }
    }

    fn draw_weather_glyph(&self, cx: f32, cy: f32, kind: WeatherIconKind, color: Rgba) {
        let ctx = &self.surface.d2d_ctx;
        let stroke = &self.gpu.borrow().round_stroke;
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            match kind {
                WeatherIconKind::Sun => {
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: cx, y: cy },
                            radiusX: 3.4,
                            radiusY: 3.4,
                        },
                        &self.surface.solid_brush,
                    );
                    for (dx, dy) in [(0.0, -5.8), (0.0, 5.8), (-5.8, 0.0), (5.8, 0.0)] {
                        ctx.DrawLine(
                            D2D_POINT_2F {
                                x: cx + dx * 0.72,
                                y: cy + dy * 0.72,
                            },
                            D2D_POINT_2F {
                                x: cx + dx,
                                y: cy + dy,
                            },
                            &self.surface.solid_brush,
                            1.4,
                            stroke,
                        );
                    }
                }
                WeatherIconKind::Moon => {
                    ctx.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: cx, y: cy },
                            radiusX: 4.2,
                            radiusY: 4.2,
                        },
                        &self.surface.solid_brush,
                        1.5,
                        None,
                    );
                }
                WeatherIconKind::Cloud
                | WeatherIconKind::Rain
                | WeatherIconKind::Snow
                | WeatherIconKind::Storm => {
                    let cloud_rr = to_rounded_rect(
                        RectF {
                            x: cx - 5.5,
                            y: cy - 3.5,
                            width: 11.0,
                            height: 6.0,
                        },
                        3.0,
                    );
                    ctx.FillRoundedRectangle(&cloud_rr, &self.surface.solid_brush);
                    if matches!(kind, WeatherIconKind::Rain | WeatherIconKind::Storm) {
                        for dx in [-2.5_f32, 0.5, 3.0] {
                            ctx.DrawLine(
                                D2D_POINT_2F {
                                    x: cx + dx,
                                    y: cy + 3.6,
                                },
                                D2D_POINT_2F {
                                    x: cx + dx - 1.0,
                                    y: cy + 6.2,
                                },
                                &self.surface.solid_brush,
                                1.3,
                                stroke,
                            );
                        }
                    }
                }
            }
        }
    }

    fn draw_caffeine_glyph(&self, cx: f32, cy: f32, color: Rgba) {
        let ctx = &self.surface.d2d_ctx;
        let stroke = &self.gpu.borrow().round_stroke;
        let cup = to_rounded_rect(
            RectF {
                x: cx - 5.0,
                y: cy - 3.5,
                width: 8.5,
                height: 7.5,
            },
            2.0,
        );
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            ctx.DrawRoundedRectangle(&cup, &self.surface.solid_brush, 1.5, stroke);
            ctx.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: cx + 4.4,
                        y: cy - 0.2,
                    },
                    radiusX: 1.8,
                    radiusY: 2.2,
                },
                &self.surface.solid_brush,
                1.3,
                None,
            );
        }
    }

    fn draw_speaker_glyph(&self, cx: f32, cy: f32, muted: bool, color: Rgba) {
        let ctx = &self.surface.d2d_ctx;
        let stroke = &self.gpu.borrow().round_stroke;
        let body = to_rounded_rect(
            RectF {
                x: cx - 5.5,
                y: cy - 3.0,
                width: 4.5,
                height: 6.0,
            },
            1.2,
        );
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            ctx.FillRoundedRectangle(&body, &self.surface.solid_brush);
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx - 1.0,
                    y: cy - 2.5,
                },
                D2D_POINT_2F {
                    x: cx + 2.2,
                    y: cy - 5.0,
                },
                &self.surface.solid_brush,
                1.6,
                stroke,
            );
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx - 1.0,
                    y: cy + 2.5,
                },
                D2D_POINT_2F {
                    x: cx + 2.2,
                    y: cy + 5.0,
                },
                &self.surface.solid_brush,
                1.6,
                stroke,
            );
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx + 2.2,
                    y: cy - 5.0,
                },
                D2D_POINT_2F {
                    x: cx + 2.2,
                    y: cy + 5.0,
                },
                &self.surface.solid_brush,
                1.6,
                stroke,
            );
            if muted {
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: cx - 5.5,
                        y: cy - 5.5,
                    },
                    D2D_POINT_2F {
                        x: cx + 6.0,
                        y: cy + 5.5,
                    },
                    &self.surface.solid_brush,
                    1.6,
                    stroke,
                );
            } else {
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: cx + 4.8,
                        y: cy - 2.6,
                    },
                    D2D_POINT_2F {
                        x: cx + 4.8,
                        y: cy + 2.6,
                    },
                    &self.surface.solid_brush,
                    1.4,
                    stroke,
                );
            }
        }
    }

    fn draw_plain_text(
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

    fn draw_tabular_text(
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

    fn surface_gradient(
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

fn create_dock_formats(dev: &SharedGraphicsDevice) -> Result<DockTextFormats, String> {
    Ok(DockTextFormats {
        metric_label: dev.build_text_format(
            DWRITE_FONT_WEIGHT_MEDIUM,
            10.5,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        metric_val: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            11.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        weather_temp: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            12.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        volume_pct: dev.build_text_format(
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        monogram: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            12.0,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        preview_title: dev.build_text_format(
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        clock_center: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            12.5,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        status_trailing: dev.build_text_format(
            DWRITE_FONT_WEIGHT_NORMAL,
            11.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
    })
}

fn create_bitmap_from_rgba(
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

fn create_bitmap_from_pbgra(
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

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn to_rounded_rect(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}
