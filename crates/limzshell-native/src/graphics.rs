use std::mem::ManuallyDrop;

use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, FALSE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1LinearGradientBrush, ID2D1PathGeometry1, ID2D1RenderTarget, ID2D1SolidColorBrush,
    ID2D1StrokeStyle1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    D2D1_UNIT_MODE_DIPS,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTypography,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIDevice3, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use crate::layout::{ExpandedLayout, HitTarget, IdleLayout, RectF};
use crate::theme::{
    Rgba, ACCENT_INDIGO, HAIRLINE_DIVIDER, OBSIDIAN_BOTTOM, OBSIDIAN_MID, OBSIDIAN_TOP,
    PRIMARY_BTN_BG, PRIMARY_BTN_HOVER, PRIMARY_BTN_PRESSED, RIM_BORDER, SHADOW_INNER, SHADOW_OUTER,
    SPECULAR_TOP, SURFACE_HOVER, SURFACE_PRESSED, SURFACE_WELL, TEXT_BODY, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

pub struct RenderState<'a> {
    pub pill_rect: RectF,
    pub pill_radius: f32,
    pub expand_progress: f32,
    pub clock_text: &'a str,
    pub date_time_text: &'a str,
    pub media_title: &'a str,
    pub media_artist: &'a str,
    pub source_app: &'a str,
    pub has_session: bool,
    pub is_playing: bool,
    pub progress_ratio: f32,
    pub time_text: &'a str,
    pub hovered: HitTarget,
    pub pressed: HitTarget,
    pub idle_layout: &'a IdleLayout,
    pub expanded_layout: &'a ExpandedLayout,
}

struct TextFormats {
    clock: IDWriteTextFormat,
    idle_label: IDWriteTextFormat,
    header_time: IDWriteTextFormat,
    source_badge: IDWriteTextFormat,
    title: IDWriteTextFormat,
    artist: IDWriteTextFormat,
    time_label: IDWriteTextFormat,
    tabular: IDWriteTypography,
}

pub struct GraphicsEngine {
    hwnd: HWND,
    width_px: u32,
    height_px: u32,
    scale: f32,
    _d3d_device: ID3D11Device,
    dxgi_device3: Option<IDXGIDevice3>,
    swap_chain: IDXGISwapChain1,
    d2d_factory: ID2D1Factory1,
    _d2d_device: ID2D1Device,
    d2d_ctx: ID2D1DeviceContext,
    _target_bitmap: ID2D1Bitmap1,
    dwrite: IDWriteFactory,
    formats: TextFormats,
    dcomp_device: IDCompositionDevice,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    round_stroke: ID2D1StrokeStyle1,
}

impl GraphicsEngine {
    pub fn new(hwnd: HWND, width_px: u32, height_px: u32, scale: f32) -> Result<Self, String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let safe_scale = if scale.is_finite() && scale > 0.25 {
            scale
        } else {
            1.0
        };

        let d3d_device = create_d3d_device()?;
        let dxgi_device: IDXGIDevice = d3d_device
            .cast()
            .map_err(|e| format!("IDXGIDevice cast failed: {e}"))?;
        let dxgi_device3: Option<IDXGIDevice3> = d3d_device.cast().ok();
        let dxgi_adapter: IDXGIAdapter =
            unsafe { dxgi_device.GetAdapter() }.map_err(|e| format!("GetAdapter failed: {e}"))?;
        let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_adapter.GetParent() }
            .map_err(|e| format!("IDXGIFactory2 GetParent failed: {e}"))?;

        let swap_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: FALSE,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain =
            unsafe { dxgi_factory.CreateSwapChainForComposition(&dxgi_device, &swap_desc, None) }
                .map_err(|e| format!("CreateSwapChainForComposition failed: {e}"))?;

        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device) }
            .map_err(|e| format!("D2D1 CreateDevice failed: {e}"))?;
        let d2d_ctx = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }
            .map_err(|e| format!("D2D1 CreateDeviceContext failed: {e}"))?;

        let target_bitmap = bind_swapchain_target(&d2d_ctx, &swap_chain, safe_scale)?;

        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;
        let formats = create_text_formats(&dwrite)?;

        let dcomp_device: IDCompositionDevice =
            unsafe { DCompositionCreateDevice(&dxgi_device) }
                .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?;
        let dcomp_target = unsafe { dcomp_device.CreateTargetForHwnd(hwnd, true) }
            .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
        let dcomp_visual = unsafe { dcomp_device.CreateVisual() }
            .map_err(|e| format!("CreateVisual failed: {e}"))?;
        unsafe {
            dcomp_visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("Visual SetContent failed: {e}"))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("Target SetRoot failed: {e}"))?;
            dcomp_device
                .Commit()
                .map_err(|e| format!("DComp Commit failed: {e}"))?;
        }

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let round_stroke = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None) }
            .map_err(|e| format!("CreateStrokeStyle failed: {e}"))?;

        Ok(Self {
            hwnd,
            width_px: w,
            height_px: h,
            scale: safe_scale,
            _d3d_device: d3d_device,
            dxgi_device3,
            swap_chain,
            d2d_factory,
            _d2d_device: d2d_device,
            d2d_ctx,
            _target_bitmap: target_bitmap,
            dwrite,
            formats,
            dcomp_device,
            _dcomp_target: dcomp_target,
            _dcomp_visual: dcomp_visual,
            round_stroke,
        })
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, scale: f32) -> Result<(), String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let safe_scale = if scale.is_finite() && scale > 0.25 {
            scale
        } else {
            self.scale
        };
        self.width_px = w;
        self.height_px = h;
        self.scale = safe_scale;

        unsafe {
            self.d2d_ctx.SetTarget(None);
        }
        let empty_surface = unsafe {
            self.swap_chain
                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
        };
        if let Err(err) = empty_surface {
            if is_device_lost(err.code()) {
                *self = Self::new(self.hwnd, w, h, safe_scale)?;
                return Ok(());
            }
            return Err(format!("ResizeBuffers failed: {err}"));
        }

        self._target_bitmap = bind_swapchain_target(&self.d2d_ctx, &self.swap_chain, safe_scale)?;
        unsafe {
            self.dcomp_device
                .Commit()
                .map_err(|e| format!("DComp Commit after resize failed: {e}"))?;
        }
        Ok(())
    }

    pub fn trim_gpu_memory(&self) {
        if let Some(ref dev3) = self.dxgi_device3 {
            unsafe {
                dev3.Trim();
            }
        }
    }

    pub fn render(&mut self, state: &RenderState<'_>) -> Result<(), String> {
        match self.draw_frame(state) {
            Ok(()) => Ok(()),
            Err(err) if is_device_lost(err.code()) => {
                *self = Self::new(self.hwnd, self.width_px, self.height_px, self.scale)?;
                self.draw_frame(state)
                    .map_err(|e| format!("render retry after device recovery failed: {e:?}"))
            }
            Err(err_code) => Err(format!("render failed: {err_code:?}")),
        }
    }

    fn draw_frame(&self, state: &RenderState<'_>) -> windows::core::Result<()> {
        unsafe {
            self.d2d_ctx.BeginDraw();
            self.d2d_ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let draw_res = self.paint_capsule(state);
            let end_res = self.d2d_ctx.EndDraw(None, None);
            draw_res?;
            end_res?;

            let present_hr = self.swap_chain.Present(0, DXGI_PRESENT(0));
            if present_hr.is_err() {
                return Err(windows::core::Error::from(present_hr));
            }
            self.dcomp_device.Commit()?;
        }
        Ok(())
    }

    fn paint_capsule(&self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let pill = state.pill_rect;
        let radius = state.pill_radius.min(pill.height * 0.5).max(1.0);

        // Ground shadow layers directly beneath the capsule for subtle depth on light wallpapers.
        self.fill_rounded(
            RectF {
                x: pill.x - 1.0,
                y: pill.y + 4.0,
                width: pill.width + 2.0,
                height: pill.height + 2.0,
            },
            radius + 1.0,
            SHADOW_OUTER,
        )?;
        self.fill_rounded(
            RectF {
                x: pill.x,
                y: pill.y + 2.0,
                width: pill.width,
                height: pill.height,
            },
            radius,
            SHADOW_INNER,
        )?;

        let pill_rr = to_rounded_rect(pill, radius);
        let bg_brush = self.create_obsidian_gradient(pill)?;
        unsafe {
            self.d2d_ctx.FillRoundedRectangle(&pill_rr, &bg_brush);
        }

        // Clip all interior layers to the active morphing rounded capsule.
        let clip_geom = unsafe { self.d2d_factory.CreateRoundedRectangleGeometry(&pill_rr)? };
        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: to_d2d_rect(pill),
            geometricMask: ManuallyDrop::new(Some(clip_geom.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            self.d2d_ctx.PushLayer(&layer_params, None);
        }

        // Subtle specular top rim inside the capsule top edge.
        let spec_brush = self.solid_brush(SPECULAR_TOP)?;
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: pill.x + radius * 0.6,
                    y: pill.y + 1.0,
                },
                D2D_POINT_2F {
                    x: pill.right() - radius * 0.6,
                    y: pill.y + 1.0,
                },
                &spec_brush,
                1.0,
                None,
            );
        }

        let content_res = self.paint_interior(state);
        unsafe {
            self.d2d_ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        content_res?;

        // Inset 0.5 DIP so the 1px rim sits cleanly on opaque Obsidian with zero alpha fringe.
        let rim_rect = RectF {
            x: pill.x + 0.5,
            y: pill.y + 0.5,
            width: (pill.width - 1.0).max(1.0),
            height: (pill.height - 1.0).max(1.0),
        };
        let rim_rr = to_rounded_rect(rim_rect, (radius - 0.5).max(0.5));
        let rim_brush = self.solid_brush(RIM_BORDER)?;
        unsafe {
            self.d2d_ctx
                .DrawRoundedRectangle(&rim_rr, &rim_brush, 1.0, None);
        }

        Ok(())
    }

    fn paint_interior(&self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let p = state.expand_progress.clamp(0.0, 1.0);

        if p < 0.45 {
            let alpha = (1.0 - p / 0.45).clamp(0.0, 1.0);
            self.paint_idle_content(state, alpha)?;
        }
        if p > 0.25 {
            let alpha = ((p - 0.25) / 0.75).clamp(0.0, 1.0);
            self.paint_expanded_content(state, alpha)?;
        }
        Ok(())
    }

    fn paint_idle_content(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
        let layout = state.idle_layout;

        self.draw_text(
            state.clock_text,
            &self.formats.clock,
            layout.clock,
            TEXT_PRIMARY.with_alpha(alpha),
            true,
        )?;

        let sep_brush = self.solid_brush(HAIRLINE_DIVIDER.with_alpha(alpha))?;
        let sx = layout.separator.x + 0.5;
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: sx,
                    y: layout.separator.y,
                },
                D2D_POINT_2F {
                    x: sx,
                    y: layout.separator.bottom(),
                },
                &sep_brush,
                1.0,
                None,
            );
        }

        let dot_color = if state.has_session && state.is_playing {
            ACCENT_INDIGO.with_alpha(alpha)
        } else {
            TEXT_MUTED.with_alpha(alpha)
        };
        let dot_brush = self.solid_brush(dot_color)?;
        let dot_ellipse = D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: layout.media_dot.x + layout.media_dot.width * 0.5,
                y: layout.media_dot.y + layout.media_dot.height * 0.5,
            },
            radiusX: layout.media_dot.width * 0.5,
            radiusY: layout.media_dot.height * 0.5,
        };
        unsafe {
            self.d2d_ctx.FillEllipse(&dot_ellipse, &dot_brush);
        }

        let idle_text = if state.has_session && !state.media_title.is_empty() {
            state.media_title
        } else {
            "No Media"
        };
        let label_color = if state.has_session {
            TEXT_BODY.with_alpha(alpha)
        } else {
            TEXT_SECONDARY.with_alpha(alpha)
        };
        self.draw_text(
            idle_text,
            &self.formats.idle_label,
            layout.media_label,
            label_color,
            false,
        )?;

        Ok(())
    }

    fn paint_expanded_content(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let layout = state.expanded_layout;

        self.draw_text(
            state.date_time_text,
            &self.formats.header_time,
            layout.header_time,
            TEXT_SECONDARY.with_alpha(alpha),
            true,
        )?;

        let source_text = if state.has_session && !state.source_app.is_empty() {
            state.source_app
        } else {
            "Idle"
        };
        self.draw_text(
            source_text,
            &self.formats.source_badge,
            layout.source_badge,
            TEXT_SECONDARY.with_alpha(alpha),
            false,
        )?;

        self.paint_icon_button(
            layout.close_btn,
            HitTarget::Close,
            state.hovered,
            state.pressed,
            false,
            true,
            alpha,
        )?;
        self.draw_chevron_up(layout.close_btn, TEXT_SECONDARY.with_alpha(alpha))?;

        let div_brush = self.solid_brush(HAIRLINE_DIVIDER.with_alpha(alpha))?;
        let dy = layout.divider.y + 0.5;
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: layout.divider.x,
                    y: dy,
                },
                D2D_POINT_2F {
                    x: layout.divider.right(),
                    y: dy,
                },
                &div_brush,
                1.0,
                None,
            );
        }

        let (title_text, artist_text) = if state.has_session {
            let t = if state.media_title.is_empty() {
                "Unknown Track"
            } else {
                state.media_title
            };
            let a = if state.media_artist.is_empty() {
                "Unknown Artist"
            } else {
                state.media_artist
            };
            (t, a)
        } else {
            (
                "No Media Playing",
                "Start audio in any app to control playback",
            )
        };

        self.draw_text(
            title_text,
            &self.formats.title,
            layout.title,
            TEXT_PRIMARY.with_alpha(alpha),
            false,
        )?;
        self.draw_text(
            artist_text,
            &self.formats.artist,
            layout.artist,
            TEXT_SECONDARY.with_alpha(alpha),
            false,
        )?;

        // Recessed progress track and Indigo active fill.
        self.fill_rounded(layout.progress_track, 2.0, SURFACE_WELL.with_alpha(alpha))?;
        let ratio = state.progress_ratio.clamp(0.0, 1.0);
        if state.has_session && ratio > 0.0 {
            let fill_w = (layout.progress_track.width * ratio).max(4.0);
            self.fill_rounded(
                RectF {
                    width: fill_w.min(layout.progress_track.width),
                    ..layout.progress_track
                },
                2.0,
                ACCENT_INDIGO.with_alpha(alpha),
            )?;
        }

        self.draw_text(
            state.time_text,
            &self.formats.time_label,
            layout.time_label,
            TEXT_MUTED.with_alpha(alpha),
            true,
        )?;

        let glyph_color = if state.has_session {
            TEXT_PRIMARY.with_alpha(alpha)
        } else {
            TEXT_MUTED.with_alpha(alpha)
        };

        self.paint_icon_button(
            layout.prev_btn,
            HitTarget::Prev,
            state.hovered,
            state.pressed,
            false,
            state.has_session,
            alpha,
        )?;
        self.draw_prev_glyph(layout.prev_btn, glyph_color)?;

        self.paint_icon_button(
            layout.play_pause_btn,
            HitTarget::PlayPause,
            state.hovered,
            state.pressed,
            true,
            state.has_session,
            alpha,
        )?;
        let play_color = if state.has_session {
            TEXT_PRIMARY.with_alpha(alpha)
        } else {
            TEXT_SECONDARY.with_alpha(alpha)
        };
        if state.is_playing {
            self.draw_pause_glyph(layout.play_pause_btn, play_color)?;
        } else {
            self.draw_play_glyph(layout.play_pause_btn, play_color)?;
        }

        self.paint_icon_button(
            layout.next_btn,
            HitTarget::Next,
            state.hovered,
            state.pressed,
            false,
            state.has_session,
            alpha,
        )?;
        self.draw_next_glyph(layout.next_btn, glyph_color)?;

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_icon_button(
        &self,
        rect: RectF,
        target: HitTarget,
        hovered: HitTarget,
        pressed: HitTarget,
        primary: bool,
        enabled: bool,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let is_pressed = enabled && pressed == target;
        let is_hovered = enabled && hovered == target;

        let bg = if !enabled {
            if primary {
                Some(SURFACE_WELL)
            } else {
                None
            }
        } else if primary {
            if is_pressed {
                Some(PRIMARY_BTN_PRESSED)
            } else if is_hovered {
                Some(PRIMARY_BTN_HOVER)
            } else {
                Some(PRIMARY_BTN_BG)
            }
        } else if is_pressed {
            Some(SURFACE_PRESSED)
        } else if is_hovered {
            Some(SURFACE_HOVER)
        } else {
            None
        };

        if let Some(color) = bg {
            // Subtle 1px inset on press gives tactile scale-down feedback without extra layout work.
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
            self.fill_rounded(draw_rect, draw_rect.height * 0.5, color.with_alpha(alpha))?;
        }
        Ok(())
    }

    fn draw_prev_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let brush = self.solid_brush(color)?;

        let bar = RectF {
            x: cx - 5.5,
            y: cy - 4.5,
            width: 1.8,
            height: 9.0,
        };
        self.fill_rounded(bar, 0.9, color)?;

        let tri = self.create_triangle(
            D2D_POINT_2F { x: cx - 2.6, y: cy },
            D2D_POINT_2F {
                x: cx + 5.0,
                y: cy - 4.6,
            },
            D2D_POINT_2F {
                x: cx + 5.0,
                y: cy + 4.6,
            },
        )?;
        unsafe {
            self.d2d_ctx.FillGeometry(&tri, &brush, None);
        }
        Ok(())
    }

    fn draw_next_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let brush = self.solid_brush(color)?;

        let tri = self.create_triangle(
            D2D_POINT_2F { x: cx + 2.6, y: cy },
            D2D_POINT_2F {
                x: cx - 5.0,
                y: cy - 4.6,
            },
            D2D_POINT_2F {
                x: cx - 5.0,
                y: cy + 4.6,
            },
        )?;
        unsafe {
            self.d2d_ctx.FillGeometry(&tri, &brush, None);
        }

        let bar = RectF {
            x: cx + 3.7,
            y: cy - 4.5,
            width: 1.8,
            height: 9.0,
        };
        self.fill_rounded(bar, 0.9, color)
    }

    fn draw_play_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5 + 0.9;
        let cy = rect.y + rect.height * 0.5;
        let brush = self.solid_brush(color)?;

        let tri = self.create_triangle(
            D2D_POINT_2F {
                x: cx - 4.5,
                y: cy - 5.8,
            },
            D2D_POINT_2F { x: cx + 5.5, y: cy },
            D2D_POINT_2F {
                x: cx - 4.5,
                y: cy + 5.8,
            },
        )?;
        unsafe {
            self.d2d_ctx.FillGeometry(&tri, &brush, None);
        }
        Ok(())
    }

    fn draw_pause_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let left_bar = RectF {
            x: cx - 4.4,
            y: cy - 5.4,
            width: 3.0,
            height: 10.8,
        };
        let right_bar = RectF {
            x: cx + 1.4,
            y: cy - 5.4,
            width: 3.0,
            height: 10.8,
        };
        self.fill_rounded(left_bar, 1.2, color)?;
        self.fill_rounded(right_bar, 1.2, color)
    }

    fn draw_chevron_up(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let geom: ID2D1PathGeometry1 = unsafe { self.d2d_factory.CreatePathGeometry()? };
        let sink = unsafe { geom.Open()? };
        unsafe {
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: cx - 4.0,
                    y: cy + 1.8,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddLine(D2D_POINT_2F { x: cx, y: cy - 2.2 });
            sink.AddLine(D2D_POINT_2F {
                x: cx + 4.0,
                y: cy + 1.8,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
        }
        let brush = self.solid_brush(color)?;
        unsafe {
            self.d2d_ctx
                .DrawGeometry(&geom, &brush, 1.6, &self.round_stroke);
        }
        Ok(())
    }

    fn create_triangle(
        &self,
        p0: D2D_POINT_2F,
        p1: D2D_POINT_2F,
        p2: D2D_POINT_2F,
    ) -> windows::core::Result<ID2D1PathGeometry1> {
        let geom: ID2D1PathGeometry1 = unsafe { self.d2d_factory.CreatePathGeometry()? };
        let sink = unsafe { geom.Open()? };
        unsafe {
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(p1);
            sink.AddLine(p2);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
        Ok(geom)
    }

    fn draw_text(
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
        let brush = self.solid_brush(color)?;
        unsafe {
            self.d2d_ctx.DrawTextLayout(
                D2D_POINT_2F {
                    x: rect.x,
                    y: rect.y,
                },
                &layout,
                &brush,
                windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }

    fn fill_rounded(&self, rect: RectF, radius: f32, color: Rgba) -> windows::core::Result<()> {
        let brush = self.solid_brush(color)?;
        let rr = to_rounded_rect(rect, radius);
        unsafe {
            self.d2d_ctx.FillRoundedRectangle(&rr, &brush);
        }
        Ok(())
    }

    fn solid_brush(&self, color: Rgba) -> windows::core::Result<ID2D1SolidColorBrush> {
        unsafe { self.d2d_ctx.CreateSolidColorBrush(&color.to_d2d(), None) }
    }

    fn create_obsidian_gradient(
        &self,
        rect: RectF,
    ) -> windows::core::Result<ID2D1LinearGradientBrush> {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: OBSIDIAN_TOP.to_d2d(),
            },
            D2D1_GRADIENT_STOP {
                position: 0.55,
                color: OBSIDIAN_MID.to_d2d(),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: OBSIDIAN_BOTTOM.to_d2d(),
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
        unsafe {
            self.d2d_ctx
                .CreateLinearGradientBrush(&props, None, &collection)
        }
    }
}

fn create_d3d_device() -> Result<ID3D11Device, String> {
    let feature_levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let mut device: Option<ID3D11Device> = None;
        let res = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        if res.is_ok() {
            if let Some(dev) = device {
                return Ok(dev);
            }
        }
    }
    Err(String::from(
        "D3D11CreateDevice failed on both Hardware and WARP",
    ))
}

fn bind_swapchain_target(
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
        // Grayscale AA prevents colored subpixel fringes on premultiplied transparent surfaces.
        d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        d2d_ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    Ok(bitmap)
}

fn create_text_formats(dwrite: &IDWriteFactory) -> Result<TextFormats, String> {
    let font_family = resolve_ui_font_family(dwrite);
    let clock = build_format(
        dwrite,
        &font_family,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        13.0,
        DWRITE_TEXT_ALIGNMENT_LEADING,
    )?;
    let idle_label = build_format(
        dwrite,
        &font_family,
        DWRITE_FONT_WEIGHT_NORMAL,
        12.5,
        DWRITE_TEXT_ALIGNMENT_LEADING,
    )?;
    let header_time = build_format(
        dwrite,
        &font_family,
        DWRITE_FONT_WEIGHT_MEDIUM,
        11.5,
        DWRITE_TEXT_ALIGNMENT_LEADING,
    )?;
    let source_badge = build_format(
        dwrite,
        &font_family,
        DWRITE_FONT_WEIGHT_MEDIUM,
        11.0,
        DWRITE_TEXT_ALIGNMENT_TRAILING,
    )?;
    let title = build_format(
        dwrite,
        &font_family,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        14.0,
        DWRITE_TEXT_ALIGNMENT_LEADING,
    )?;
    let artist = build_format(
        dwrite,
        &font_family,
        DWRITE_FONT_WEIGHT_NORMAL,
        12.0,
        DWRITE_TEXT_ALIGNMENT_LEADING,
    )?;
    let time_label = build_format(
        dwrite,
        &font_family,
        DWRITE_FONT_WEIGHT_NORMAL,
        11.0,
        DWRITE_TEXT_ALIGNMENT_LEADING,
    )?;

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
        clock,
        idle_label,
        header_time,
        source_badge,
        title,
        artist,
        time_label,
        tabular,
    })
}

fn resolve_ui_font_family(dwrite: &IDWriteFactory) -> HSTRING {
    let candidate = HSTRING::from("Segoe UI Variable");
    let mut collection = None;
    if unsafe { dwrite.GetSystemFontCollection(&mut collection, false) }.is_ok() {
        if let Some(col) = collection {
            let mut idx = 0u32;
            let mut exists = FALSE;
            if unsafe { col.FindFamilyName(PCWSTR(candidate.as_ptr()), &mut idx, &mut exists) }
                .is_ok()
                && exists.as_bool()
            {
                return candidate;
            }
        }
    }
    HSTRING::from("Segoe UI")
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

fn is_device_lost(code: windows::core::HRESULT) -> bool {
    code == DXGI_ERROR_DEVICE_REMOVED
        || code == DXGI_ERROR_DEVICE_RESET
        || code == D2DERR_RECREATE_TARGET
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
