use std::mem::ManuallyDrop;

use limzshell_core::models::PomodoroPhase;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1DeviceContext, ID2D1LinearGradientBrush, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1_UNIT_MODE_DIPS,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_FEATURE,
    DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGISurface, IDXGISwapChain1};

use crate::layout::RectF;
use crate::pomodoro::PomodoroEngine;
use crate::theme::{Rgba, ThemePalette};

use super::{CachedSurfaceGradient, GraphicsEngine, TextFormats};

impl GraphicsEngine {
    pub(super) fn with_translation<F>(&self, dx: f32, dy: f32, f: F) -> windows::core::Result<()>
    where
        F: FnOnce() -> windows::core::Result<()>,
    {
        if dx.abs() < 0.001 && dy.abs() < 0.001 {
            return f();
        }
        self.with_transform(Matrix3x2::translation(dx, dy), f)
    }

    pub(super) fn with_transform<F>(&self, local: Matrix3x2, f: F) -> windows::core::Result<()>
    where
        F: FnOnce() -> windows::core::Result<()>,
    {
        let mut prev = Matrix3x2::identity();
        unsafe {
            self.d2d_ctx.GetTransform(&mut prev);
            let combined = local * prev;
            self.d2d_ctx.SetTransform(&combined);
        }
        let res = f();
        unsafe {
            self.d2d_ctx.SetTransform(&prev);
        }
        res
    }

    pub(super) fn draw_text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: Rgba,
        tabular: bool,
    ) -> windows::core::Result<()> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            self.dwrite.CreateTextLayout(
                &utf16,
                format,
                rect.width.max(1.0),
                rect.height.max(1.0),
            )?
        };
        if tabular && !utf16.is_empty() {
            unsafe {
                let _ = layout.SetTypography(
                    &self.formats.tabular,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: utf16.len() as u32,
                    },
                );
            }
        }
        let brush = self.solid_brush(color);
        unsafe {
            self.d2d_ctx.DrawTextLayout(
                D2D_POINT_2F {
                    x: rect.x,
                    y: rect.y,
                },
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }

    pub(super) fn fill_rounded(
        &self,
        rect: RectF,
        radius: f32,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let rr = to_rounded_rect(rect, radius);
        unsafe {
            self.d2d_ctx.FillRoundedRectangle(&rr, brush);
        }
        Ok(())
    }

    #[inline]
    pub(super) fn solid_brush(&self, color: Rgba) -> &ID2D1SolidColorBrush {
        unsafe {
            self.solid_brush.SetColor(&color.to_d2d());
        }
        &self.solid_brush
    }

    pub(super) fn cached_surface_gradient(
        &mut self,
        rect: RectF,
        palette: ThemePalette,
    ) -> windows::core::Result<ID2D1LinearGradientBrush> {
        let reuse = self.surface_gradient.as_ref().is_some_and(|c| {
            c.top == palette.surface_top
                && c.mid == palette.surface_mid
                && c.bottom == palette.surface_bottom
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
            let collection = unsafe {
                ID2D1RenderTarget::CreateGradientStopCollection(
                    &self.d2d_ctx,
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?
            };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: rect.x,
                    y: rect.y,
                },
                endPoint: D2D_POINT_2F {
                    x: rect.x,
                    y: rect.bottom(),
                },
            };
            let brush = unsafe {
                self.d2d_ctx
                    .CreateLinearGradientBrush(&props, None, &collection)?
            };
            self.surface_gradient = Some(CachedSurfaceGradient {
                top: palette.surface_top,
                mid: palette.surface_mid,
                bottom: palette.surface_bottom,
                brush,
            });
        }
        let Some(ref cached) = self.surface_gradient else {
            return Err(windows::core::Error::empty());
        };
        unsafe {
            cached.brush.SetStartPoint(D2D_POINT_2F {
                x: rect.x,
                y: rect.y,
            });
            cached.brush.SetEndPoint(D2D_POINT_2F {
                x: rect.x,
                y: rect.bottom(),
            });
        }
        Ok(cached.brush.clone())
    }

    pub(super) fn cached_sheen_gradient(
        &mut self,
        pill: RectF,
        is_light: bool,
    ) -> windows::core::Result<ID2D1LinearGradientBrush> {
        let reuse = self
            .sheen_gradient
            .as_ref()
            .is_some_and(|(light, _)| *light == is_light);
        if !reuse {
            let sheen_top = if is_light {
                Rgba::from_hex(0xFFFFFF, 0.55)
            } else {
                Rgba::from_hex(0xFFFFFF, 0.16)
            };
            let sheen_mid = if is_light {
                Rgba::from_hex(0xFFFFFF, 0.12)
            } else {
                Rgba::from_hex(0xFFFFFF, 0.04)
            };
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: sheen_top.to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.34,
                    color: sheen_mid.to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.65,
                    color: Rgba::from_hex(0xFFFFFF, 0.0).to_d2d(),
                },
            ];
            let col = unsafe {
                ID2D1RenderTarget::CreateGradientStopCollection(
                    &self.d2d_ctx,
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?
            };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: pill.x,
                    y: pill.y,
                },
                endPoint: D2D_POINT_2F {
                    x: pill.x + pill.width * 0.45,
                    y: pill.bottom(),
                },
            };
            let brush = unsafe { self.d2d_ctx.CreateLinearGradientBrush(&props, None, &col)? };
            self.sheen_gradient = Some((is_light, brush));
        }
        let Some((_, ref brush)) = self.sheen_gradient else {
            return Err(windows::core::Error::empty());
        };
        unsafe {
            brush.SetStartPoint(D2D_POINT_2F {
                x: pill.x,
                y: pill.y,
            });
            brush.SetEndPoint(D2D_POINT_2F {
                x: pill.x + pill.width * 0.45,
                y: pill.bottom(),
            });
        }
        Ok(brush.clone())
    }
}

pub(super) fn pomodoro_phase_tone(engine: PomodoroEngine, palette: ThemePalette) -> (Rgba, Rgba) {
    if engine.is_paused_mid_session() {
        return (palette.semantic_amber, palette.semantic_amber_soft);
    }
    match engine.phase {
        PomodoroPhase::ShortBreak => (palette.semantic_emerald, palette.semantic_emerald_soft),
        PomodoroPhase::LongBreak => (palette.semantic_ice, palette.semantic_ice_soft),
        PomodoroPhase::Idle | PomodoroPhase::Focus => (palette.accent, palette.accent_soft),
    }
}

pub(super) fn battery_tone_color(percentage: u8, is_charging: bool, palette: ThemePalette) -> Rgba {
    if is_charging {
        palette.semantic_emerald
    } else if percentage <= 20 {
        palette.semantic_crimson
    } else if percentage <= 45 {
        palette.semantic_amber
    } else {
        palette.semantic_emerald
    }
}

pub(super) fn bind_swapchain_target(
    d2d_ctx: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
    scale: f32,
) -> Result<ID2D1Bitmap1, String> {
    let surface: IDXGISurface = unsafe { swap_chain.GetBuffer(0) }
        .map_err(|e| format!("SwapChain GetBuffer(0) failed: {e}"))?;
    let dpi = 96.0 * scale;
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: ManuallyDrop::new(None),
    };
    let bitmap = unsafe { d2d_ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props)) }
        .map_err(|e| format!("CreateBitmapFromDxgiSurface failed: {e}"))?;
    unsafe {
        let _ = ManuallyDrop::into_inner(props.colorContext);
        d2d_ctx.SetTarget(&bitmap);
        d2d_ctx.SetUnitMode(D2D1_UNIT_MODE_DIPS);
        d2d_ctx.SetDpi(dpi, dpi);
        d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        d2d_ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    Ok(bitmap)
}

pub(super) fn create_text_formats(
    dwrite: &IDWriteFactory,
    font_family: &HSTRING,
) -> Result<TextFormats, String> {
    let tabular = unsafe { dwrite.CreateTypography() }
        .map_err(|e| format!("CreateTypography failed: {e}"))?;
    unsafe {
        tabular
            .AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })
            .map_err(|e| format!("AddFontFeature tabular failed: {e}"))?;
    }

    Ok(TextFormats {
        clock: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            13.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        idle_label: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            12.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        idle_battery: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        header_time: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        tab_label: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        source_badge: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        title: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            14.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        artist: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            12.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        time_leading: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            11.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        time_trailing: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            11.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        pomo_countdown: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            28.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        btn_center: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            12.0,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        small_center: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        row_title: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            12.5,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        row_sub: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            11.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        row_pct: build_format(
            dwrite,
            font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            12.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        tabular,
    })
}

fn build_format(
    dwrite: &IDWriteFactory,
    font_family: &HSTRING,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    size: f32,
    alignment: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
) -> Result<IDWriteTextFormat, String> {
    let locale = HSTRING::from("en-US");
    let format = unsafe {
        dwrite.CreateTextFormat(
            font_family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            &locale,
        )
    }
    .map_err(|e| format!("CreateTextFormat failed: {e}"))?;

    unsafe {
        let _ = format.SetTextAlignment(alignment);
        let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        if let Ok(ellipsis) = dwrite.CreateEllipsisTrimmingSign(&format) {
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            let _ = format.SetTrimming(&trimming, &ellipsis);
        }
    }
    Ok(format)
}

pub(super) fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn extract_dominant_rgb(rgba: &[u8], width: u32, height: u32) -> Option<(f32, f32, f32)> {
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let expected = pixel_count.checked_mul(4)?;
    if pixel_count == 0 || rgba.len() < expected {
        return None;
    }
    let stride = (pixel_count / 256).max(1);
    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    let mut weight_sum = 0.0_f64;

    for idx in (0..pixel_count).step_by(stride) {
        let base = idx * 4;
        let a = rgba[base + 3];
        if a < 128 {
            continue;
        }
        let r = rgba[base] as f32 / 255.0;
        let g = rgba[base + 1] as f32 / 255.0;
        let b = rgba[base + 2] as f32 / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let chroma = max_c - min_c;
        if chroma < 0.08 || max_c < 0.08 || min_c > 0.92 {
            continue;
        }
        let w = (chroma * chroma) as f64;
        sum_r += (r as f64) * w;
        sum_g += (g as f64) * w;
        sum_b += (b as f64) * w;
        weight_sum += w;
    }

    if weight_sum <= 1e-6 {
        return None;
    }
    Some((
        (sum_r / weight_sum) as f32,
        (sum_g / weight_sum) as f32,
        (sum_b / weight_sum) as f32,
    ))
}

fn clamp_ambient_tint((r, g, b): (f32, f32, f32), is_light: bool) -> Rgba {
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let (target_min, target_max, sat_cap, alpha) = if is_light {
        (0.28_f32, 0.52_f32, 0.65_f32, 0.11_f32)
    } else {
        (0.40_f32, 0.68_f32, 0.72_f32, 0.13_f32)
    };
    let clamped_luma = luma.clamp(target_min, target_max);
    let scale = if luma > 0.01 {
        (clamped_luma / luma).clamp(0.5, 1.8)
    } else {
        1.0
    };
    let nr = (r * scale).clamp(0.0, 1.0);
    let ng = (g * scale).clamp(0.0, 1.0);
    let nb = (b * scale).clamp(0.0, 1.0);
    // Blend gently toward luma to prevent neon oversaturation.
    let avg = (nr + ng + nb) / 3.0;
    Rgba {
        r: (avg + (nr - avg) * sat_cap).clamp(0.0, 1.0),
        g: (avg + (ng - avg) * sat_cap).clamp(0.0, 1.0),
        b: (avg + (nb - avg) * sat_cap).clamp(0.0, 1.0),
        a: alpha,
    }
}

pub fn extract_ambient_album_tint(
    rgba: &[u8],
    width: u32,
    height: u32,
    is_light: bool,
) -> Option<Rgba> {
    extract_dominant_rgb(rgba, width, height).map(|rgb| clamp_ambient_tint(rgb, is_light))
}

pub(super) fn to_rounded_rect(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}
