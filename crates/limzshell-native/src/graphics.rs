use std::f32::consts::FRAC_PI_2;
use std::mem::ManuallyDrop;

use limzshell_core::events::{HardwareHudEvent, HardwareHudKind};
use limzshell_core::models::{
    BatteryDevice, BatterySourceKind, ClipboardItem, ClipboardItemKind, NotificationsState,
    PomodoroPhase, ShellNotification, ShellShapeProfile, StashItem,
};
use limzshell_core::services::hud::format_hud_label;
use limzshell_core::services::media::MediaThumbnailRgba;
use limzshell_core::services::notifications::NotificationAccessStatus;
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, FALSE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1LinearGradientBrush, ID2D1PathGeometry1, ID2D1RenderTarget, ID2D1SolidColorBrush,
    ID2D1StrokeStyle1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_CUSTOM, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES1, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1_UNIT_MODE_DIPS,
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
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIDevice1, IDXGIDevice3, IDXGIFactory2, IDXGISurface,
    IDXGISwapChain1, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use crate::layout::{
    max_list_scroll_y, AlertLayout, DragOverLayout, ExpandedLayout, HardwareHudLayout, HitTarget,
    IdleLayout, IncomingNotifLayout, RectF, ToastLayout,
};
use crate::pomodoro::{format_duration_secs, PomodoroEngine};
use crate::state_machine::{
    format_byte_size, format_eta_minutes, format_relative_time, ActiveTab, PillToastKind,
    PillToastPayload, PomodoroAlertPayload, StashFilter, TopPillMode, TOP_PILL_NOTCH_WING_HEIGHT,
    TOP_PILL_NOTCH_WING_WIDTH,
};
use crate::theme::{Rgba, ThemePalette};

#[derive(Debug, Clone, Copy)]
pub enum StashListEntry<'a> {
    File(&'a StashItem),
    Clipboard(&'a ClipboardItem),
}

pub struct RenderState<'a> {
    pub palette: ThemePalette,
    pub shape: ShellShapeProfile,
    pub is_notch: bool,
    pub mode: TopPillMode,
    pub active_tab: ActiveTab,
    pub stash_filter: StashFilter,
    pub pill_rect: RectF,
    pub bottom_radius: f32,
    pub expand_progress: f32,
    pub tab_indicator_x: f32,
    pub tab_indicator_w: f32,
    pub tab_content_t: f32,
    pub tab_slide_dir: f32,
    pub hud_display_level: f32,
    pub pomodoro_ring_progress: f32,
    pub hover_t: f32,
    pub clock_text: &'a str,
    pub date_time_text: &'a str,
    pub now_ms: u64,
    pub idle_battery: Option<(u8, bool)>,
    pub media_title: &'a str,
    pub media_artist: &'a str,
    pub source_app: &'a str,
    pub has_session: bool,
    pub is_playing: bool,
    pub can_seek: bool,
    pub is_seeking: bool,
    pub progress_ratio: f32,
    pub time_pos_text: &'a str,
    pub time_dur_text: &'a str,
    pub pomodoro: PomodoroEngine,
    pub batteries: &'a [BatteryDevice],
    pub notifications: &'a NotificationsState,
    pub notification_access: NotificationAccessStatus,
    pub notif_scroll_y: f32,
    pub stash_entries: &'a [StashListEntry<'a>],
    pub stash_scroll_y: f32,
    pub pomodoro_alert: Option<PomodoroAlertPayload>,
    pub incoming_notification: Option<&'a ShellNotification>,
    pub hardware_hud: Option<HardwareHudEvent>,
    pub system_toast: Option<&'a PillToastPayload>,
    pub hovered: HitTarget,
    pub pressed: HitTarget,
    pub idle_layout: &'a IdleLayout,
    pub expanded_layout: &'a ExpandedLayout,
    pub alert_layout: &'a AlertLayout,
    pub incoming_layout: &'a IncomingNotifLayout,
    pub hud_layout: &'a HardwareHudLayout,
    pub drag_over_layout: &'a DragOverLayout,
    pub toast_layout: &'a ToastLayout,
}

struct CachedAlbumArt {
    track_key: String,
    bitmap: ID2D1Bitmap1,
}

struct CachedSurfaceGradient {
    top: Rgba,
    mid: Rgba,
    bottom: Rgba,
    brush: ID2D1LinearGradientBrush,
}

struct CachedGlyphs {
    bell: ID2D1PathGeometry1,
    moon: ID2D1PathGeometry1,
    speaker: ID2D1PathGeometry1,
    timer_hands: ID2D1PathGeometry1,
    coffee_cup: ID2D1PathGeometry1,
    coffee_handle: ID2D1PathGeometry1,
    prev_tri: ID2D1PathGeometry1,
    next_tri: ID2D1PathGeometry1,
    play_tri: ID2D1PathGeometry1,
    chevron_up: ID2D1PathGeometry1,
    charging_bolt: ID2D1PathGeometry1,
}

struct TextFormats {
    clock: IDWriteTextFormat,
    idle_label: IDWriteTextFormat,
    idle_battery: IDWriteTextFormat,
    header_time: IDWriteTextFormat,
    tab_label: IDWriteTextFormat,
    source_badge: IDWriteTextFormat,
    title: IDWriteTextFormat,
    artist: IDWriteTextFormat,
    time_leading: IDWriteTextFormat,
    time_trailing: IDWriteTextFormat,
    pomo_countdown: IDWriteTextFormat,
    btn_center: IDWriteTextFormat,
    small_center: IDWriteTextFormat,
    row_title: IDWriteTextFormat,
    row_sub: IDWriteTextFormat,
    row_pct: IDWriteTextFormat,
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
    dashed_stroke: ID2D1StrokeStyle1,
    solid_brush: ID2D1SolidColorBrush,
    surface_gradient: Option<CachedSurfaceGradient>,
    sheen_gradient: Option<(bool, ID2D1LinearGradientBrush)>,
    glyphs: CachedGlyphs,
    album_art: Option<CachedAlbumArt>,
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
        if let Ok(dxgi_device1) = d3d_device.cast::<IDXGIDevice1>() {
            unsafe {
                let _ = dxgi_device1.SetMaximumFrameLatency(1);
            }
        }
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
        let dashed_props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            ..Default::default()
        };
        let dashes = [4.0_f32, 4.0_f32];
        let dashed_stroke = unsafe { d2d_factory.CreateStrokeStyle(&dashed_props, Some(&dashes)) }
            .map_err(|e| format!("CreateStrokeStyle(dashed) failed: {e}"))?;
        let solid_brush = unsafe {
            d2d_ctx.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )
        }
        .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;
        let glyphs = build_cached_glyphs(&d2d_factory)
            .map_err(|e| format!("build_cached_glyphs failed: {e}"))?;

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
            dashed_stroke,
            solid_brush,
            surface_gradient: None,
            sheen_gradient: None,
            glyphs,
            album_art: None,
        })
    }

    /// Syncs cached `ID2D1Bitmap1` album art by track key and drops it when no media session exists.
    pub fn sync_album_art(&mut self, thumb: Option<&MediaThumbnailRgba>) {
        let Some(t) = thumb else {
            self.album_art = None;
            return;
        };
        if self
            .album_art
            .as_ref()
            .is_some_and(|cached| cached.track_key == t.track_key)
        {
            return;
        }
        let expected_len = (t.width as usize)
            .saturating_mul(t.height as usize)
            .saturating_mul(4);
        if t.width == 0 || t.height == 0 || t.bytes.len() < expected_len {
            self.album_art = None;
            return;
        }
        let mut pbgra = vec![0u8; expected_len];
        for (src, dst) in t.bytes[..expected_len]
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
        let created = unsafe {
            self.d2d_ctx.CreateBitmap(
                D2D_SIZE_U {
                    width: t.width,
                    height: t.height,
                },
                Some(pbgra.as_ptr().cast()),
                t.width * 4,
                &props,
            )
        };
        let _ = ManuallyDrop::into_inner(props.colorContext);
        match created {
            Ok(bitmap) => {
                self.album_art = Some(CachedAlbumArt {
                    track_key: t.track_key.clone(),
                    bitmap,
                });
            }
            Err(_) => {
                self.album_art = None;
            }
        }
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
        let res = unsafe {
            self.swap_chain
                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
        };
        if let Err(err) = res {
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

    pub fn render(
        &mut self,
        state: &RenderState<'_>,
        thumb: Option<&MediaThumbnailRgba>,
    ) -> Result<(), String> {
        self.sync_album_art(thumb);
        match self.draw_frame(state) {
            Ok(()) => Ok(()),
            Err(err) if is_device_lost(err.code()) => {
                *self = Self::new(self.hwnd, self.width_px, self.height_px, self.scale)?;
                self.sync_album_art(thumb);
                self.draw_frame(state)
                    .map_err(|e| format!("render retry after device recovery failed: {e:?}"))
            }
            Err(err_code) => Err(format!("render failed: {err_code:?}")),
        }
    }

    fn draw_frame(&mut self, state: &RenderState<'_>) -> windows::core::Result<()> {
        unsafe {
            self.d2d_ctx.BeginDraw();
            self.d2d_ctx.SetTransform(&Matrix3x2::identity());
            self.d2d_ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let draw_res = self.paint_capsule(state);
            self.d2d_ctx.SetTransform(&Matrix3x2::identity());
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

    fn paint_capsule(&mut self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let pill = state.pill_rect;
        let palette = state.palette;
        let bg_brush = self.cached_surface_gradient(pill, palette)?;

        if state.is_notch {
            let br = state
                .bottom_radius
                .min((pill.height - TOP_PILL_NOTCH_WING_HEIGHT).max(0.0))
                .max(1.0);
            let fill_geom = self.build_notch_fill_geometry(pill, br)?;
            let stroke_geom = self.build_notch_stroke_geometry(pill, br)?;

            // Ground shadow directly behind notch body (skip top edge).
            let shadow_pill = RectF {
                x: pill.x - 1.0,
                y: 0.0,
                width: pill.width + 2.0,
                height: pill.height + 4.0,
            };
            let shadow_geom = self.build_notch_fill_geometry(shadow_pill, br + 1.0)?;
            let shadow_brush = self.solid_brush(palette.shadow_outer);
            unsafe {
                self.d2d_ctx.FillGeometry(&shadow_geom, shadow_brush, None);
                self.d2d_ctx.FillGeometry(&fill_geom, &bg_brush, None);
            }

            let clip_bounds = RectF {
                x: pill.x - TOP_PILL_NOTCH_WING_WIDTH,
                y: 0.0,
                width: pill.width + TOP_PILL_NOTCH_WING_WIDTH * 2.0,
                height: pill.height,
            };
            let layer_params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: to_d2d_rect(clip_bounds),
                geometricMask: ManuallyDrop::new(Some(fill_geom.into())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            unsafe {
                self.d2d_ctx.PushLayer(&layer_params, None);
            }
            let decor_res = self.paint_material_overlays(pill, palette);
            let content_res = self.paint_interior(state);
            unsafe {
                self.d2d_ctx.PopLayer();
                let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
                let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
            }
            decor_res?;
            content_res?;

            let rim_brush = self.solid_brush(palette.border);
            unsafe {
                self.d2d_ctx
                    .DrawGeometry(&stroke_geom, rim_brush, 1.0, None);
            }
            return Ok(());
        }

        let radius = state.bottom_radius.min(pill.height * 0.5).max(1.0);
        self.fill_rounded(
            RectF {
                x: pill.x - 1.0,
                y: pill.y + 4.0,
                width: pill.width + 2.0,
                height: pill.height + 2.0,
            },
            radius + 1.0,
            palette.shadow_outer,
        )?;
        self.fill_rounded(
            RectF {
                x: pill.x,
                y: pill.y + 2.0,
                width: pill.width,
                height: pill.height,
            },
            radius,
            palette.shadow_inner,
        )?;

        let pill_rr = to_rounded_rect(pill, radius);
        unsafe {
            self.d2d_ctx.FillRoundedRectangle(&pill_rr, &bg_brush);
        }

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

        let decor_res = self.paint_material_overlays(pill, palette);
        let spec_res = self.paint_floating_rim_highlights(pill, radius, palette);
        let content_res = self.paint_interior(state);
        unsafe {
            self.d2d_ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        decor_res?;
        spec_res?;
        content_res?;

        let rim_rect = RectF {
            x: pill.x + 0.5,
            y: pill.y + 0.5,
            width: (pill.width - 1.0).max(1.0),
            height: (pill.height - 1.0).max(1.0),
        };
        let rim_rr = to_rounded_rect(rim_rect, (radius - 0.5).max(0.5));
        let rim_brush = self.solid_brush(palette.border);
        unsafe {
            self.d2d_ctx
                .DrawRoundedRectangle(&rim_rr, rim_brush, 1.0, None);
        }
        Ok(())
    }

    fn paint_material_overlays(
        &mut self,
        pill: RectF,
        palette: ThemePalette,
    ) -> windows::core::Result<()> {
        if palette.has_liquid_sheen {
            let brush = self.cached_sheen_gradient(pill, palette.is_light)?;
            unsafe {
                self.d2d_ctx.FillRectangle(&to_d2d_rect(pill), &brush);
            }
        }

        if palette.has_cyber_grid {
            let grid_brush = self.solid_brush(Rgba::from_hex(0x94A3B8, 0.055));
            let step = 16.0;
            let mut gx = (pill.x / step).ceil() * step;
            while gx < pill.right() {
                unsafe {
                    self.d2d_ctx.DrawLine(
                        D2D_POINT_2F { x: gx, y: pill.y },
                        D2D_POINT_2F {
                            x: gx,
                            y: pill.bottom(),
                        },
                        grid_brush,
                        1.0,
                        None,
                    );
                }
                gx += step;
            }
            let mut gy = (pill.y / step).ceil() * step;
            while gy < pill.bottom() {
                unsafe {
                    self.d2d_ctx.DrawLine(
                        D2D_POINT_2F { x: pill.x, y: gy },
                        D2D_POINT_2F {
                            x: pill.right(),
                            y: gy,
                        },
                        grid_brush,
                        1.0,
                        None,
                    );
                }
                gy += step;
            }
            let accent_wash = self.solid_brush(palette.accent_soft.with_alpha(0.35));
            let strip = RectF {
                x: pill.x,
                y: pill.y,
                width: pill.width,
                height: (pill.height * 0.22).min(24.0),
            };
            unsafe {
                self.d2d_ctx.FillRectangle(&to_d2d_rect(strip), accent_wash);
            }
        }
        Ok(())
    }

    fn paint_floating_rim_highlights(
        &self,
        pill: RectF,
        radius: f32,
        palette: ThemePalette,
    ) -> windows::core::Result<()> {
        let inset_x = (radius * 0.65).min(pill.width * 0.3);
        let spec_brush = self.solid_brush(palette.specular_top);
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: pill.x + inset_x,
                    y: pill.y + 1.0,
                },
                D2D_POINT_2F {
                    x: pill.right() - inset_x,
                    y: pill.y + 1.0,
                },
                spec_brush,
                1.0,
                None,
            );
        }
        if palette.inner_bottom_rim.a > 0.001 {
            let bot_brush = self.solid_brush(palette.inner_bottom_rim);
            unsafe {
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: pill.x + inset_x,
                        y: pill.bottom() - 1.0,
                    },
                    D2D_POINT_2F {
                        x: pill.right() - inset_x,
                        y: pill.bottom() - 1.0,
                    },
                    bot_brush,
                    1.0,
                    None,
                );
            }
        }
        Ok(())
    }

    /// Unified closed Notch + left/right concave shoulder wings geometry (zero alpha overlap seam).
    fn build_notch_fill_geometry(
        &self,
        pill: RectF,
        bottom_radius: f32,
    ) -> windows::core::Result<ID2D1PathGeometry1> {
        let w = TOP_PILL_NOTCH_WING_WIDTH;
        let h = TOP_PILL_NOTCH_WING_HEIGHT;
        let br = bottom_radius.min((pill.height - h).max(0.0));
        let cx = w * 0.62;
        let cx_inv = w * 0.38;
        let cy = h * 0.32;

        let lx = pill.x;
        let rx = pill.right();
        let by = pill.bottom();

        let geom: ID2D1PathGeometry1 = unsafe { self.d2d_factory.CreatePathGeometry()? };
        let sink = unsafe { geom.Open()? };
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: lx - w, y: 0.0 }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: lx - w + cx,
                    y: 0.0,
                },
                point2: D2D_POINT_2F { x: lx, y: cy },
                point3: D2D_POINT_2F { x: lx, y: h },
            });
            sink.AddLine(D2D_POINT_2F { x: lx, y: by - br });
            if br > 0.5 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: D2D_POINT_2F { x: lx + br, y: by },
                    size: D2D_SIZE_F {
                        width: br,
                        height: br,
                    },
                    rotationAngle: 0.0,
                    sweepDirection:
                        windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(D2D_POINT_2F { x: rx - br, y: by });
            if br > 0.5 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: D2D_POINT_2F { x: rx, y: by - br },
                    size: D2D_SIZE_F {
                        width: br,
                        height: br,
                    },
                    rotationAngle: 0.0,
                    sweepDirection:
                        windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(D2D_POINT_2F { x: rx, y: h });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: rx, y: cy },
                point2: D2D_POINT_2F {
                    x: rx + cx_inv,
                    y: 0.0,
                },
                point3: D2D_POINT_2F { x: rx + w, y: 0.0 },
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
        Ok(geom)
    }

    fn build_notch_stroke_geometry(
        &self,
        pill: RectF,
        bottom_radius: f32,
    ) -> windows::core::Result<ID2D1PathGeometry1> {
        let w = TOP_PILL_NOTCH_WING_WIDTH;
        let h = TOP_PILL_NOTCH_WING_HEIGHT;
        let br = (bottom_radius - 0.5)
            .min((pill.height - h - 0.5).max(0.0))
            .max(0.5);
        let cx = w * 0.62;
        let cx_inv = w * 0.38;
        let cy = h * 0.32;

        let lx = pill.x + 0.5;
        let rx = pill.right() - 0.5;
        let by = pill.bottom() - 0.5;

        let geom: ID2D1PathGeometry1 = unsafe { self.d2d_factory.CreatePathGeometry()? };
        let sink = unsafe { geom.Open()? };
        unsafe {
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: pill.x - w,
                    y: 0.5,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: pill.x - w + cx,
                    y: 0.5,
                },
                point2: D2D_POINT_2F { x: lx, y: cy },
                point3: D2D_POINT_2F { x: lx, y: h },
            });
            sink.AddLine(D2D_POINT_2F { x: lx, y: by - br });
            if br > 0.5 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: D2D_POINT_2F { x: lx + br, y: by },
                    size: D2D_SIZE_F {
                        width: br,
                        height: br,
                    },
                    rotationAngle: 0.0,
                    sweepDirection:
                        windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(D2D_POINT_2F { x: rx - br, y: by });
            if br > 0.5 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: D2D_POINT_2F { x: rx, y: by - br },
                    size: D2D_SIZE_F {
                        width: br,
                        height: br,
                    },
                    rotationAngle: 0.0,
                    sweepDirection:
                        windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(D2D_POINT_2F { x: rx, y: h });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: rx, y: cy },
                point2: D2D_POINT_2F {
                    x: pill.right() + cx_inv,
                    y: 0.5,
                },
                point3: D2D_POINT_2F {
                    x: pill.right() + w,
                    y: 0.5,
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
        }
        Ok(geom)
    }

    fn paint_interior(&self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let p = state.expand_progress.clamp(0.0, 1.0);
        if p < 0.36 {
            let alpha = (1.0 - p / 0.36).clamp(0.0, 1.0);
            let dy = -2.5 * (1.0 - alpha);
            self.with_translation(0.0, dy, || self.paint_idle_content(state, alpha))?;
        }
        if p > 0.30 {
            let alpha = ((p - 0.30) / 0.70).clamp(0.0, 1.0);
            let dy = 5.0 * (1.0 - alpha);
            self.with_translation(0.0, dy, || match state.mode {
                TopPillMode::DragOverActive => self.paint_drag_over(state, alpha),
                TopPillMode::ManualExpanded { .. } => self.paint_expanded_content(state, alpha),
                TopPillMode::PomodoroAlert => self.paint_pomodoro_alert(state, alpha),
                TopPillMode::IncomingNotification => self.paint_incoming_notification(state, alpha),
                TopPillMode::HardwareHud => self.paint_hardware_hud(state, alpha),
                TopPillMode::SystemToast => self.paint_system_toast(state, alpha),
                TopPillMode::Idle => Ok(()),
            })?;
        }
        Ok(())
    }

    fn paint_idle_content(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
        let layout = state.idle_layout;
        let p = state.palette;

        self.draw_text(
            state.clock_text,
            &self.formats.clock,
            layout.clock,
            p.text_primary.with_alpha(alpha),
            true,
        )?;

        if state.has_session {
            if let (Some(sep), Some(art_rect), Some(status_rect)) =
                (layout.sep_media, layout.media_art, layout.media_status_icon)
            {
                self.draw_vertical_hairline(sep, p.divider_zone.with_alpha(alpha))?;
                let art_alpha = if state.is_playing {
                    alpha
                } else {
                    alpha * 0.65
                };
                if let Some(ref art) = self.album_art {
                    self.draw_bitmap_rounded(&art.bitmap, art_rect, 5.0, art_alpha)?;
                } else {
                    self.fill_rounded(art_rect, 5.0, p.well_bg.with_alpha(art_alpha))?;
                    let disc_col = if state.is_playing {
                        p.accent
                    } else {
                        p.text_secondary
                    };
                    self.draw_mini_disc_glyph(art_rect, disc_col.with_alpha(art_alpha))?;
                }
                self.stroke_rounded(art_rect, 5.0, p.border.with_alpha(art_alpha * 0.75))?;

                if state.is_playing {
                    self.draw_mini_equalizer_glyph(status_rect, p.accent.with_alpha(alpha))?;
                } else {
                    self.draw_mini_pause_glyph(status_rect, p.text_secondary.with_alpha(alpha))?;
                }
            }
        }

        if state.pomodoro.is_active_in_idle() {
            if let (Some(sep), Some(dot_rect), Some(label_rect)) =
                (layout.sep_pomo, layout.pomo_dot, layout.pomo_label)
            {
                if layout.sep_pomo_is_dot {
                    self.fill_dot(sep, p.divider_zone.with_alpha(alpha))?;
                } else {
                    self.draw_vertical_hairline(sep, p.divider_zone.with_alpha(alpha))?;
                }

                let (tone, _) = pomodoro_phase_tone(state.pomodoro, p);
                let dot_col = if state.pomodoro.is_paused_mid_session() {
                    tone.with_alpha(alpha * 0.78)
                } else {
                    tone.with_alpha(alpha)
                };
                self.fill_dot(dot_rect, dot_col)?;

                let timer_text = format_duration_secs(state.pomodoro.remaining_secs);
                let text_col = if state.pomodoro.is_running {
                    p.text_primary
                } else {
                    p.text_secondary
                };
                self.draw_text(
                    &timer_text,
                    &self.formats.idle_label,
                    label_rect,
                    text_col.with_alpha(alpha),
                    true,
                )?;
            }
        }

        if let (Some((pct, is_charging)), Some(sep_b), Some(bat_icon), Some(bat_label)) = (
            state.idle_battery,
            layout.sep_battery,
            layout.battery_icon,
            layout.battery_label,
        ) {
            self.draw_vertical_hairline(sep_b, p.divider_zone.with_alpha(alpha))?;
            let tone = battery_tone_color(pct, is_charging, p);
            self.draw_mini_battery_glyph(bat_icon, pct, is_charging, tone.with_alpha(alpha))?;
            let pct_text = format!("{pct}%");
            self.draw_text(
                &pct_text,
                &self.formats.idle_battery,
                bat_label,
                tone.with_alpha(alpha),
                true,
            )?;
        }

        if let Some(ind) = layout.notif_indicator {
            if state.notifications.dnd_enabled {
                self.draw_moon_glyph(ind, p.semantic_amber.with_alpha(alpha))?;
            } else if state.notifications.unread_count > 0 {
                let dot = RectF {
                    x: ind.x + (ind.width - 5.0) * 0.5,
                    y: ind.y + (ind.height - 5.0) * 0.5,
                    width: 5.0,
                    height: 5.0,
                };
                self.fill_dot(dot, p.accent.with_alpha(alpha))?;
            }
        }

        Ok(())
    }

    fn paint_expanded_content(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let layout = state.expanded_layout;
        let p = state.palette;

        self.draw_text(
            state.date_time_text,
            &self.formats.header_time,
            layout.header_date_time,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        let tab_specs = [
            (ActiveTab::Media, HitTarget::TabMedia, layout.tab_media),
            (
                ActiveTab::Pomodoro,
                HitTarget::TabPomodoro,
                layout.tab_pomodoro,
            ),
            (ActiveTab::Stash, HitTarget::TabStash, layout.tab_stash),
            (
                ActiveTab::Battery,
                HitTarget::TabBattery,
                layout.tab_battery,
            ),
            (
                ActiveTab::Notifications,
                HitTarget::TabNotifications,
                layout.tab_notifications,
            ),
        ];
        let tab_r = ThemePalette::small_radius(state.shape);
        let active_rect = layout.tab_rect(state.active_tab);
        let ind_x = if state.tab_indicator_w > 1.0 {
            state.tab_indicator_x
        } else {
            active_rect.x
        };
        let ind_w = if state.tab_indicator_w > 1.0 {
            state.tab_indicator_w
        } else {
            active_rect.width
        };
        let indicator_rect = RectF {
            x: ind_x,
            y: active_rect.y,
            width: ind_w,
            height: active_rect.height,
        };
        self.fill_rounded(indicator_rect, tab_r, p.accent_soft.with_alpha(alpha))?;
        self.stroke_rounded(indicator_rect, tab_r, p.accent_border.with_alpha(alpha))?;
        let glow_bar = RectF {
            x: indicator_rect.x + 12.0,
            y: indicator_rect.bottom() - 2.0,
            width: (indicator_rect.width - 24.0).max(8.0),
            height: 2.0,
        };
        self.fill_rounded(glow_bar, 1.0, p.accent.with_alpha(alpha))?;

        let hover_scale = state.hover_t.clamp(0.0, 1.0);
        for (tab, hit, rect) in tab_specs {
            let is_active = state.active_tab == tab;
            let is_hovered = state.hovered == hit;
            let is_pressed = state.pressed == hit;
            if !is_active {
                if is_pressed {
                    self.fill_rounded(rect, tab_r, p.pressed_bg.with_alpha(alpha))?;
                } else if is_hovered && hover_scale > 0.01 {
                    self.fill_rounded(rect, tab_r, p.hover_bg.with_alpha(alpha * hover_scale))?;
                }
            }

            let fg = if is_active || is_hovered {
                p.text_primary
            } else {
                p.text_secondary
            };

            if is_active {
                let icon_rect = RectF {
                    x: rect.x + 7.0,
                    y: rect.y + (rect.height - 13.0) * 0.5,
                    width: 13.0,
                    height: 13.0,
                };
                self.draw_tab_icon(tab, icon_rect, p.accent.with_alpha(alpha))?;
                let label_rect = RectF {
                    x: icon_rect.right() + 3.0,
                    y: rect.y,
                    width: (rect.right() - icon_rect.right() - 7.0).max(20.0),
                    height: rect.height,
                };
                self.draw_text(
                    tab.label(),
                    &self.formats.tab_label,
                    label_rect,
                    fg.with_alpha(alpha),
                    false,
                )?;
            } else {
                let icon_rect = RectF {
                    x: rect.x + (rect.width - 13.0) * 0.5,
                    y: rect.y + (rect.height - 13.0) * 0.5,
                    width: 13.0,
                    height: 13.0,
                };
                self.draw_tab_icon(tab, icon_rect, fg.with_alpha(alpha))?;
            }

            if tab == ActiveTab::Notifications
                && state.notifications.unread_count > 0
                && !state.notifications.dnd_enabled
            {
                let badge = RectF {
                    x: rect.right() - 7.0,
                    y: rect.y + 3.0,
                    width: 5.0,
                    height: 5.0,
                };
                self.fill_dot(badge, p.accent.with_alpha(alpha))?;
            }
        }

        self.paint_button_bg(
            layout.close_btn,
            HitTarget::Close,
            state.hovered,
            state.pressed,
            None,
            true,
            tab_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_chevron_up(layout.close_btn, p.text_secondary.with_alpha(alpha))?;

        self.draw_horizontal_hairline(layout.header_divider, p.divider.with_alpha(alpha))?;

        let tab_t = state.tab_content_t.clamp(0.0, 1.0);
        let body_alpha = alpha * tab_t;
        let body_dx = state.tab_slide_dir * 6.0 * (1.0 - tab_t);
        self.with_translation(body_dx, 0.0, || match state.active_tab {
            ActiveTab::Media => self.paint_media_tab(state, body_alpha),
            ActiveTab::Pomodoro => self.paint_pomodoro_tab(state, body_alpha),
            ActiveTab::Stash => self.paint_stash_tab(state, body_alpha),
            ActiveTab::Battery => self.paint_battery_tab(state, body_alpha),
            ActiveTab::Notifications => self.paint_notifications_tab(state, body_alpha),
        })
    }

    fn paint_media_tab(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
        let m = &state.expanded_layout.media;
        let p = state.palette;
        let art_r = ThemePalette::control_radius(state.shape);

        self.fill_rounded(m.art, art_r, p.well_bg.with_alpha(alpha))?;
        if state.has_session {
            if let Some(ref art) = self.album_art {
                self.draw_bitmap_rounded(&art.bitmap, m.art, art_r, alpha)?;
            } else {
                let disc_col = if state.is_playing {
                    p.accent
                } else {
                    p.text_secondary
                };
                self.draw_disc_glyph(m.art, disc_col.with_alpha(alpha))?;
            }
        } else {
            self.draw_disc_glyph(m.art, p.text_muted.with_alpha(alpha))?;
        }
        let art_rim = self.solid_brush(p.border.with_alpha(alpha));
        let art_rr = to_rounded_rect(
            RectF {
                x: m.art.x + 0.5,
                y: m.art.y + 0.5,
                width: m.art.width - 1.0,
                height: m.art.height - 1.0,
            },
            (art_r - 0.5).max(1.0),
        );
        unsafe {
            self.d2d_ctx
                .DrawRoundedRectangle(&art_rr, art_rim, 1.0, None);
        }

        let (title_text, artist_text) = if state.has_session {
            let t = if state.media_title.is_empty() {
                "Unknown Track"
            } else {
                state.media_title
            };
            let a = if state.media_artist.is_empty() {
                "Windows Media Session"
            } else {
                state.media_artist
            };
            (t, a)
        } else {
            (
                "No Active Media",
                "Play audio in Spotify, browser, or media player",
            )
        };
        self.draw_text(
            title_text,
            &self.formats.title,
            m.title,
            p.text_primary.with_alpha(alpha),
            false,
        )?;
        if state.has_session && !state.source_app.is_empty() {
            self.draw_text(
                state.source_app,
                &self.formats.source_badge,
                m.source_badge,
                p.text_secondary.with_alpha(alpha),
                false,
            )?;
        }
        self.draw_text(
            artist_text,
            &self.formats.artist,
            m.artist,
            p.text_secondary.with_alpha(alpha),
            false,
        )?;

        let seek_hover =
            state.can_seek && (state.is_seeking || state.hovered == HitTarget::MediaSeekTrack);
        let track_rect = if seek_hover {
            RectF {
                x: m.seek_track.x,
                y: m.seek_track.y - 0.5,
                width: m.seek_track.width,
                height: m.seek_track.height + 1.0,
            }
        } else {
            m.seek_track
        };
        self.fill_rounded(
            track_rect,
            track_rect.height * 0.5,
            p.well_bg.with_alpha(alpha),
        )?;
        let ratio = state.progress_ratio.clamp(0.0, 1.0);
        if state.has_session && ratio > 0.0 {
            let fill_w = (track_rect.width * ratio).max(track_rect.height);
            let fill_col = if state.is_playing || state.is_seeking {
                p.accent
            } else {
                p.text_muted
            };
            self.fill_rounded(
                RectF {
                    width: fill_w.min(track_rect.width),
                    ..track_rect
                },
                track_rect.height * 0.5,
                fill_col.with_alpha(alpha),
            )?;
        }
        if seek_hover && state.has_session {
            let thumb_x = track_rect.x + track_rect.width * ratio;
            let thumb_y = track_rect.y + track_rect.height * 0.5;
            let thumb_r = if state.is_seeking { 5.5 } else { 4.8 };
            let outer_brush = self.solid_brush(p.accent.with_alpha(alpha));
            unsafe {
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: thumb_x,
                            y: thumb_y,
                        },
                        radiusX: thumb_r,
                        radiusY: thumb_r,
                    },
                    outer_brush,
                );
            }
            let inner_brush = self.solid_brush(p.text_primary.with_alpha(alpha));
            unsafe {
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: thumb_x,
                            y: thumb_y,
                        },
                        radiusX: thumb_r - 1.8,
                        radiusY: thumb_r - 1.8,
                    },
                    inner_brush,
                );
            }
        }

        self.draw_text(
            state.time_pos_text,
            &self.formats.time_leading,
            m.time_pos,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;
        self.draw_text(
            state.time_dur_text,
            &self.formats.time_trailing,
            m.time_dur,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        self.draw_horizontal_hairline(m.controls_divider, p.divider.with_alpha(alpha))?;

        let ctrl_r = ThemePalette::small_radius(state.shape);
        let primary_r = ThemePalette::control_radius(state.shape);
        let side_col = if state.has_session {
            p.text_primary.with_alpha(alpha)
        } else {
            p.text_muted.with_alpha(alpha * 0.65)
        };

        self.paint_button_bg(
            m.prev_btn,
            HitTarget::MediaPrev,
            state.hovered,
            state.pressed,
            None,
            state.has_session,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_prev_glyph(m.prev_btn, side_col)?;

        let play_bg = if state.has_session {
            Some(p.text_primary)
        } else {
            Some(p.well_bg)
        };
        self.paint_button_bg(
            m.play_pause_btn,
            HitTarget::MediaPlayPause,
            state.hovered,
            state.pressed,
            play_bg,
            state.has_session,
            primary_r,
            p,
            alpha,
            state.hover_t,
        )?;
        let play_glyph_col = if state.has_session {
            p.text_on_accent.with_alpha(alpha)
        } else {
            p.text_muted.with_alpha(alpha * 0.7)
        };
        if state.is_playing {
            self.draw_pause_glyph(m.play_pause_btn, play_glyph_col)?;
        } else {
            self.draw_play_glyph(m.play_pause_btn, play_glyph_col)?;
        }

        self.paint_button_bg(
            m.next_btn,
            HitTarget::MediaNext,
            state.hovered,
            state.pressed,
            None,
            state.has_session,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_next_glyph(m.next_btn, side_col)?;

        Ok(())
    }

    fn paint_pomodoro_tab(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
        let pm = &state.expanded_layout.pomodoro;
        let p = state.palette;
        let engine = state.pomodoro;
        let (phase_tone, phase_soft) = pomodoro_phase_tone(engine, p);

        // Progress ring with rounded stroke caps and subtle background track.
        let cx = pm.ring_box.x + pm.ring_box.width * 0.5;
        let cy = pm.ring_box.y + pm.ring_box.height * 0.5;
        let radius = (pm.ring_box.width * 0.5) - 5.0;
        let track_alpha = if p.is_light { 0.10 } else { 0.09 };
        let track_brush = self.solid_brush(p.text_primary.with_alpha(track_alpha * alpha));
        unsafe {
            self.d2d_ctx.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                track_brush,
                3.75,
                None,
            );
        }
        let remaining_ratio = state.pomodoro_ring_progress.clamp(0.0, 1.0);
        if remaining_ratio > 0.005 {
            self.draw_progress_arc(
                cx,
                cy,
                radius,
                remaining_ratio,
                3.75,
                phase_tone.with_alpha(alpha),
            )?;
        }

        // Vector phase icon centered inside the ring.
        let icon_col = if engine.is_running || engine.is_paused_mid_session() {
            phase_tone.with_alpha(alpha)
        } else {
            p.text_secondary.with_alpha(alpha)
        };
        if engine.is_paused_mid_session() {
            self.draw_pause_glyph(pm.ring_box, icon_col)?;
        } else if engine.is_break() {
            self.draw_coffee_glyph(pm.ring_box, icon_col)?;
        } else {
            self.draw_timer_glyph(pm.ring_box, icon_col)?;
        }

        // 4-session cycle dots directly beneath the ring.
        let filled_dots = engine.cycle_dots_filled();
        let dot_d = 5.0;
        let dot_gap = 5.0;
        let dots_total_w = dot_d * 4.0 + dot_gap * 3.0;
        let dots_start_x = pm.cycle_dots_box.x + (pm.cycle_dots_box.width - dots_total_w) * 0.5;
        let dots_y = pm.cycle_dots_box.y + (pm.cycle_dots_box.height - dot_d) * 0.5;
        for idx in 0..4u32 {
            let dot_rect = RectF {
                x: dots_start_x + (idx as f32) * (dot_d + dot_gap),
                y: dots_y,
                width: dot_d,
                height: dot_d,
            };
            let dot_col = if idx < filled_dots {
                phase_tone.with_alpha(alpha)
            } else {
                p.divider_zone.with_alpha(alpha)
            };
            self.fill_dot(dot_rect, dot_col)?;
        }

        // Countdown + compact phase pill badge + status label (zero raw pipes).
        let time_str = format_duration_secs(engine.remaining_secs);
        self.draw_text(
            &time_str,
            &self.formats.pomo_countdown,
            pm.countdown,
            p.text_primary.with_alpha(alpha),
            true,
        )?;

        let badge_r = pm.phase_badge.height * 0.5;
        self.fill_rounded(pm.phase_badge, badge_r, phase_soft.with_alpha(alpha))?;
        self.stroke_rounded(pm.phase_badge, badge_r, phase_tone.with_alpha(0.38 * alpha))?;
        self.draw_text(
            engine.phase_label(),
            &self.formats.small_center,
            pm.phase_badge,
            p.text_primary.with_alpha(alpha),
            false,
        )?;

        let (status_text, status_col) = if engine.is_running {
            ("Running", phase_tone)
        } else if engine.is_paused_mid_session() {
            ("Paused", p.semantic_amber)
        } else {
            ("Ready", p.text_secondary)
        };
        self.draw_text(
            status_text,
            &self.formats.artist,
            pm.status_label,
            status_col.with_alpha(alpha),
            false,
        )?;

        // Recessed segmented preset track with concentric active pill.
        let small_r = ThemePalette::small_radius(state.shape);
        let track_r = small_r + 2.0;
        self.fill_rounded(pm.preset_track, track_r, p.well_bg.with_alpha(alpha))?;
        self.stroke_rounded(pm.preset_track, track_r, p.divider.with_alpha(alpha))?;

        let presets = [
            (
                "Focus 25m",
                HitTarget::PomoPresetFocus,
                pm.preset_focus,
                matches!(engine.phase, PomodoroPhase::Idle | PomodoroPhase::Focus),
            ),
            (
                "Short 5m",
                HitTarget::PomoPresetShort,
                pm.preset_short,
                engine.phase == PomodoroPhase::ShortBreak,
            ),
            (
                "Long 15m",
                HitTarget::PomoPresetLong,
                pm.preset_long,
                engine.phase == PomodoroPhase::LongBreak,
            ),
        ];
        for (label, target, rect, active) in presets {
            let is_hovered = state.hovered == target;
            let is_pressed = state.pressed == target;
            if active {
                self.fill_rounded(rect, small_r, phase_soft.with_alpha(alpha))?;
                self.stroke_rounded(rect, small_r, phase_tone.with_alpha(0.42 * alpha))?;
            } else if is_pressed {
                self.fill_rounded(rect, small_r, p.pressed_bg.with_alpha(alpha))?;
            } else if is_hovered {
                self.fill_rounded(rect, small_r, p.hover_bg.with_alpha(alpha))?;
            }
            let col = if active || is_hovered {
                p.text_primary
            } else {
                p.text_secondary
            };
            self.draw_text(
                label,
                &self.formats.small_center,
                rect,
                col.with_alpha(alpha),
                true,
            )?;
        }

        // Translucent primary CTA + uniform 32 DIP secondary buttons.
        let ctrl_r = ThemePalette::control_radius(state.shape);
        let toggle_hovered = state.hovered == HitTarget::PomoToggleRun;
        let toggle_pressed = state.pressed == HitTarget::PomoToggleRun;
        let toggle_rect = if toggle_pressed {
            RectF {
                x: pm.toggle_btn.x + 1.0,
                y: pm.toggle_btn.y + 1.0,
                width: (pm.toggle_btn.width - 2.0).max(1.0),
                height: (pm.toggle_btn.height - 2.0).max(1.0),
            }
        } else {
            pm.toggle_btn
        };
        self.fill_rounded(
            toggle_rect,
            ctrl_r,
            p.pomo_cta_fill(phase_tone, toggle_hovered, toggle_pressed)
                .with_alpha(alpha),
        )?;
        self.stroke_rounded(
            toggle_rect,
            ctrl_r,
            p.pomo_cta_border(phase_tone).with_alpha(alpha),
        )?;
        let toggle_label = if engine.is_running { "Pause" } else { "Start" };
        self.draw_text(
            toggle_label,
            &self.formats.btn_center,
            toggle_rect,
            p.text_primary.with_alpha(alpha),
            false,
        )?;

        self.paint_button_bg(
            pm.reset_btn,
            HitTarget::PomoReset,
            state.hovered,
            state.pressed,
            Some(p.interactive_bg),
            true,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.stroke_rounded(pm.reset_btn, ctrl_r, p.divider.with_alpha(alpha))?;
        self.draw_text(
            "Reset",
            &self.formats.small_center,
            pm.reset_btn,
            p.text_body.with_alpha(alpha),
            false,
        )?;

        self.paint_button_bg(
            pm.skip_btn,
            HitTarget::PomoSkip,
            state.hovered,
            state.pressed,
            Some(p.interactive_bg),
            true,
            ctrl_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.stroke_rounded(pm.skip_btn, ctrl_r, p.divider.with_alpha(alpha))?;
        self.draw_text(
            "Skip",
            &self.formats.small_center,
            pm.skip_btn,
            p.text_body.with_alpha(alpha),
            false,
        )?;

        Ok(())
    }

    fn paint_battery_tab(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
        let bt = &state.expanded_layout.battery;
        let p = state.palette;
        let small_r = ThemePalette::small_radius(state.shape);

        let header = format!("Power & Bluetooth ({})", state.batteries.len());
        self.draw_text(
            &header,
            &self.formats.header_time,
            bt.header_label,
            p.text_secondary.with_alpha(alpha),
            true,
        )?;

        self.paint_button_bg(
            bt.scan_btn,
            HitTarget::BatteryScan,
            state.hovered,
            state.pressed,
            Some(p.interactive_bg),
            true,
            small_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_text(
            "Scan",
            &self.formats.small_center,
            bt.scan_btn,
            p.text_primary.with_alpha(alpha),
            false,
        )?;

        self.draw_horizontal_hairline(bt.divider, p.divider.with_alpha(alpha))?;

        if state.batteries.is_empty() {
            let empty_title = RectF {
                x: bt.empty_box.x,
                y: bt.empty_box.y + 24.0,
                width: bt.empty_box.width,
                height: 20.0,
            };
            let empty_sub = RectF {
                x: bt.empty_box.x,
                y: empty_title.bottom() + 4.0,
                width: bt.empty_box.width,
                height: 18.0,
            };
            self.draw_text(
                "No battery sensors detected",
                &self.formats.btn_center,
                empty_title,
                p.text_primary.with_alpha(alpha),
                false,
            )?;
            self.draw_text(
                "Connect a Bluetooth device or laptop power telemetry",
                &self.formats.small_center,
                empty_sub,
                p.text_secondary.with_alpha(alpha),
                false,
            )?;
            return Ok(());
        }

        for (device, row) in state.batteries.iter().zip(bt.rows.iter()) {
            let tone = battery_tone_color(device.percentage, device.is_charging, p);
            self.draw_mini_battery_glyph(
                row.icon,
                device.percentage,
                device.is_charging,
                tone.with_alpha(alpha),
            )?;

            self.draw_text(
                &device.name,
                &self.formats.row_title,
                row.name,
                p.text_primary.with_alpha(alpha),
                false,
            )?;

            let sub = match device.source {
                BatterySourceKind::Laptop => {
                    if device.is_charging {
                        String::from("AC Charging")
                    } else {
                        format_eta_minutes(device.estimated_minutes_remaining)
                            .unwrap_or_else(|| String::from("On Battery"))
                    }
                }
                BatterySourceKind::BluetoothLe => String::from("Bluetooth LE"),
                BatterySourceKind::BluetoothClassic => String::from("Bluetooth"),
            };
            self.draw_text(
                &sub,
                &self.formats.row_sub,
                row.subtitle,
                p.text_secondary.with_alpha(alpha),
                true,
            )?;

            let pct_str = format!("{}%", device.percentage);
            self.draw_text(
                &pct_str,
                &self.formats.row_pct,
                row.pct_label,
                p.text_primary.with_alpha(alpha),
                true,
            )?;

            self.fill_rounded(row.bar_track, 1.5, p.well_bg.with_alpha(alpha))?;
            let frac = (device.percentage.min(100) as f32) / 100.0;
            if frac > 0.0 {
                let fill_w = (row.bar_track.width * frac).max(3.0);
                self.fill_rounded(
                    RectF {
                        width: fill_w.min(row.bar_track.width),
                        ..row.bar_track
                    },
                    1.5,
                    tone.with_alpha(alpha),
                )?;
            }
        }

        Ok(())
    }

    fn paint_pomodoro_alert(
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

    fn paint_notifications_tab(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
        let n = &state.expanded_layout.notifications;
        let p = state.palette;
        let btn_r = ThemePalette::small_radius(state.shape);

        let status_text = if state.notifications.dnd_enabled {
            String::from("Do Not Disturb")
        } else if state.notifications.unread_count > 0 {
            format!("{} unread", state.notifications.unread_count)
        } else {
            String::from("Notifications")
        };
        let status_col = if state.notifications.dnd_enabled {
            p.semantic_amber
        } else {
            p.text_secondary
        };
        self.draw_text(
            &status_text,
            &self.formats.row_sub,
            n.status_label,
            status_col.with_alpha(alpha),
            true,
        )?;

        let dnd_tone = if state.notifications.dnd_enabled {
            Some(p.semantic_amber)
        } else {
            None
        };
        self.paint_button_bg(
            n.dnd_btn,
            HitTarget::NotifToggleDnd,
            state.hovered,
            state.pressed,
            dnd_tone,
            true,
            btn_r,
            p,
            alpha,
            state.hover_t,
        )?;
        let dnd_fg = if state.notifications.dnd_enabled {
            p.semantic_amber
        } else {
            p.text_secondary
        };
        self.draw_text(
            "DND",
            &self.formats.small_center,
            n.dnd_btn,
            dnd_fg.with_alpha(alpha),
            false,
        )?;

        let has_items = !state.notifications.items.is_empty();
        self.paint_button_bg(
            n.clear_btn,
            HitTarget::NotifClearAll,
            state.hovered,
            state.pressed,
            None,
            has_items,
            btn_r,
            p,
            alpha,
            state.hover_t,
        )?;
        let clear_fg = if has_items {
            p.text_secondary
        } else {
            p.text_muted
        };
        self.draw_text(
            "Clear All",
            &self.formats.small_center,
            n.clear_btn,
            clear_fg.with_alpha(alpha),
            false,
        )?;

        self.draw_horizontal_hairline(n.divider, p.divider.with_alpha(alpha))?;

        if state.notifications.items.is_empty() {
            let empty_msg = match state.notification_access {
                NotificationAccessStatus::Denied => {
                    "Notification access denied in Windows Settings"
                }
                NotificationAccessStatus::Unavailable => "Windows notification feed unavailable",
                NotificationAccessStatus::Allowed | NotificationAccessStatus::DatabaseFallback => {
                    "No notifications yet"
                }
            };
            self.draw_text(
                empty_msg,
                &self.formats.small_center,
                n.empty_box,
                p.text_secondary.with_alpha(alpha),
                false,
            )?;
            return Ok(());
        }

        let total = state.notifications.items.len();
        let max_scroll = max_list_scroll_y(total, n.row_height, n.row_gap, n.list_rect.height);
        let scroll_y = state.notif_scroll_y.clamp(0.0, max_scroll);
        let hover_scale = state.hover_t.clamp(0.0, 1.0);

        unsafe {
            self.d2d_ctx
                .PushAxisAlignedClip(&to_d2d_rect(n.list_rect), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        let list_res = self.with_translation(0.0, -scroll_y, || {
            for (idx, row_layout) in n.rows.iter().enumerate() {
                let vis_top = row_layout.row.y - scroll_y;
                let vis_bot = row_layout.row.bottom() - scroll_y;
                if vis_bot < n.list_rect.y || vis_top > n.list_rect.bottom() {
                    continue;
                }
                let Some(item) = state.notifications.items.get(idx) else {
                    break;
                };
                if state.hovered == HitTarget::NotifDismissRow(idx) && hover_scale > 0.01 {
                    self.fill_rounded(
                        row_layout.row,
                        btn_r,
                        p.hover_bg.with_alpha(alpha * hover_scale),
                    )?;
                }

                if !item.is_read {
                    self.fill_dot(row_layout.unread_dot, p.accent.with_alpha(alpha))?;
                }
                let rel = format_relative_time(item.timestamp_ms, state.now_ms);
                let meta = format!("{}  {}", item.app_name, rel);
                self.draw_text(
                    &meta,
                    &self.formats.row_sub,
                    row_layout.app_time,
                    p.text_secondary.with_alpha(alpha),
                    true,
                )?;
                self.draw_text(
                    &item.title,
                    &self.formats.row_title,
                    row_layout.title,
                    p.text_primary.with_alpha(alpha),
                    false,
                )?;
                if !item.body.is_empty() {
                    self.draw_text(
                        &item.body,
                        &self.formats.row_sub,
                        row_layout.body,
                        p.text_body.with_alpha(alpha * 0.88),
                        false,
                    )?;
                }

                self.paint_button_bg(
                    row_layout.dismiss_btn,
                    HitTarget::NotifDismissRow(idx),
                    state.hovered,
                    state.pressed,
                    None,
                    true,
                    5.0,
                    p,
                    alpha,
                    state.hover_t,
                )?;
                self.draw_close_x(row_layout.dismiss_btn, p.text_secondary.with_alpha(alpha))?;
            }
            Ok(())
        });
        unsafe {
            self.d2d_ctx.PopAxisAlignedClip();
        }
        list_res?;

        if max_scroll > 0.5 {
            self.paint_scrollbar(
                n.scrollbar_track,
                scroll_y,
                max_scroll,
                n.list_rect.height,
                p,
                alpha,
            )?;
        }
        Ok(())
    }

    fn paint_stash_tab(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
        let s = &state.expanded_layout.stash;
        let p = state.palette;
        let btn_r = ThemePalette::small_radius(state.shape);

        self.fill_rounded(s.filter_track, btn_r, p.well_bg.with_alpha(alpha))?;
        let segs = [
            (
                StashFilter::All,
                "All",
                HitTarget::StashFilterAll,
                s.filter_all,
            ),
            (
                StashFilter::Clipboard,
                "Clipboard",
                HitTarget::StashFilterClipboard,
                s.filter_clipboard,
            ),
            (
                StashFilter::Files,
                "Files",
                HitTarget::StashFilterFiles,
                s.filter_files,
            ),
        ];
        let hover_scale = state.hover_t.clamp(0.0, 1.0);
        let seg_r = (btn_r - 2.0).max(3.0);
        for (filter, label, hit, rect) in segs {
            let active = state.stash_filter == filter;
            if active {
                self.fill_rounded(rect, seg_r, p.accent_soft.with_alpha(alpha))?;
                self.stroke_rounded(rect, seg_r, p.accent_border.with_alpha(alpha))?;
            } else if state.hovered == hit && hover_scale > 0.01 {
                self.fill_rounded(rect, seg_r, p.hover_bg.with_alpha(alpha * hover_scale))?;
            }
            let fg = if active || state.hovered == hit {
                p.text_primary
            } else {
                p.text_secondary
            };
            self.draw_text(
                label,
                &self.formats.small_center,
                rect,
                fg.with_alpha(alpha),
                false,
            )?;
        }

        let has_entries = !state.stash_entries.is_empty();
        self.paint_button_bg(
            s.clear_btn,
            HitTarget::StashClearUnpinned,
            state.hovered,
            state.pressed,
            None,
            has_entries,
            btn_r,
            p,
            alpha,
            state.hover_t,
        )?;
        self.draw_text(
            "Clear",
            &self.formats.small_center,
            s.clear_btn,
            if has_entries {
                p.text_secondary.with_alpha(alpha)
            } else {
                p.text_muted.with_alpha(alpha)
            },
            false,
        )?;

        self.draw_horizontal_hairline(s.divider, p.divider.with_alpha(alpha))?;

        if state.stash_entries.is_empty() {
            let msg = match state.stash_filter {
                StashFilter::All => "Drop files onto the pill or copy text to begin",
                StashFilter::Clipboard => "Clipboard history is empty",
                StashFilter::Files => "Drop files onto the pill for quick zip or PNG convert",
            };
            self.draw_text(
                msg,
                &self.formats.small_center,
                s.empty_box,
                p.text_secondary.with_alpha(alpha),
                false,
            )?;
            return Ok(());
        }

        let total = state.stash_entries.len();
        let max_scroll = max_list_scroll_y(total, s.row_height, s.row_gap, s.list_rect.height);
        let scroll_y = state.stash_scroll_y.clamp(0.0, max_scroll);

        unsafe {
            self.d2d_ctx
                .PushAxisAlignedClip(&to_d2d_rect(s.list_rect), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        let list_res = self.with_translation(0.0, -scroll_y, || {
            for (idx, row_layout) in s.rows.iter().enumerate() {
                let vis_top = row_layout.row.y - scroll_y;
                let vis_bot = row_layout.row.bottom() - scroll_y;
                if vis_bot < s.list_rect.y || vis_top > s.list_rect.bottom() {
                    continue;
                }
                let Some(entry) = state.stash_entries.get(idx) else {
                    break;
                };
                let row_hover = matches!(
                    state.hovered,
                    HitTarget::StashRowCopy(i)
                        | HitTarget::StashRowPin(i)
                        | HitTarget::StashRowZip(i)
                        | HitTarget::StashRowConvertPng(i)
                        | HitTarget::StashRowReveal(i)
                        | HitTarget::StashRowDelete(i) if i == idx
                );
                if row_hover && hover_scale > 0.01 {
                    self.fill_rounded(
                        row_layout.row,
                        btn_r,
                        p.hover_bg.with_alpha(alpha * hover_scale),
                    )?;
                }

                match *entry {
                    StashListEntry::File(file) => {
                        self.draw_stash_item_glyph(
                            row_layout.icon,
                            true,
                            false,
                            p.accent.with_alpha(alpha),
                        )?;
                        self.draw_text(
                            &file.name,
                            &self.formats.row_title,
                            row_layout.title,
                            p.text_primary.with_alpha(alpha),
                            false,
                        )?;
                        let sub = if file.is_dir {
                            String::from("Folder  click to copy")
                        } else {
                            format!("{}  click to copy", format_byte_size(file.size_bytes))
                        };
                        self.draw_text(
                            &sub,
                            &self.formats.row_sub,
                            row_layout.subtitle,
                            p.text_secondary.with_alpha(alpha),
                            true,
                        )?;

                        if row_layout.is_image_file {
                            self.paint_button_bg(
                                row_layout.convert_btn,
                                HitTarget::StashRowConvertPng(idx),
                                state.hovered,
                                state.pressed,
                                None,
                                true,
                                5.0,
                                p,
                                alpha,
                                state.hover_t,
                            )?;
                            self.draw_text(
                                "PNG",
                                &self.formats.small_center,
                                row_layout.convert_btn,
                                p.text_primary.with_alpha(alpha),
                                false,
                            )?;
                        }
                        self.paint_button_bg(
                            row_layout.zip_btn,
                            HitTarget::StashRowZip(idx),
                            state.hovered,
                            state.pressed,
                            None,
                            true,
                            5.0,
                            p,
                            alpha,
                            state.hover_t,
                        )?;
                        self.draw_text(
                            "Zip",
                            &self.formats.small_center,
                            row_layout.zip_btn,
                            p.text_primary.with_alpha(alpha),
                            false,
                        )?;
                        self.paint_button_bg(
                            row_layout.reveal_btn,
                            HitTarget::StashRowReveal(idx),
                            state.hovered,
                            state.pressed,
                            None,
                            true,
                            5.0,
                            p,
                            alpha,
                            state.hover_t,
                        )?;
                        self.draw_text(
                            "Show",
                            &self.formats.small_center,
                            row_layout.reveal_btn,
                            p.text_secondary.with_alpha(alpha),
                            false,
                        )?;
                    }
                    StashListEntry::Clipboard(clip) => {
                        let is_img = clip.kind == ClipboardItemKind::Image;
                        let is_files = clip.kind == ClipboardItemKind::Files;
                        let icon_col = if clip.pinned {
                            p.semantic_amber
                        } else {
                            p.text_secondary
                        };
                        self.draw_stash_item_glyph(
                            row_layout.icon,
                            is_files,
                            is_img,
                            icon_col.with_alpha(alpha),
                        )?;
                        self.draw_text(
                            &clip.preview_text,
                            &self.formats.row_title,
                            row_layout.title,
                            p.text_primary.with_alpha(alpha),
                            false,
                        )?;
                        let kind_label = match clip.kind {
                            ClipboardItemKind::Text => "Text",
                            ClipboardItemKind::Image => "Image",
                            ClipboardItemKind::Files => "Files",
                        };
                        let sub = if clip.pinned {
                            format!("{kind_label}  Pinned  click to copy")
                        } else {
                            format!("{kind_label}  click to copy")
                        };
                        self.draw_text(
                            &sub,
                            &self.formats.row_sub,
                            row_layout.subtitle,
                            p.text_secondary.with_alpha(alpha),
                            false,
                        )?;

                        let pin_tone = if clip.pinned {
                            Some(p.semantic_amber)
                        } else {
                            None
                        };
                        self.paint_button_bg(
                            row_layout.pin_btn,
                            HitTarget::StashRowPin(idx),
                            state.hovered,
                            state.pressed,
                            pin_tone,
                            true,
                            5.0,
                            p,
                            alpha,
                            state.hover_t,
                        )?;
                        self.draw_pin_glyph(
                            row_layout.pin_btn,
                            clip.pinned,
                            if clip.pinned {
                                p.semantic_amber.with_alpha(alpha)
                            } else {
                                p.text_secondary.with_alpha(alpha)
                            },
                        )?;
                    }
                }

                self.paint_button_bg(
                    row_layout.delete_btn,
                    HitTarget::StashRowDelete(idx),
                    state.hovered,
                    state.pressed,
                    None,
                    true,
                    5.0,
                    p,
                    alpha,
                    state.hover_t,
                )?;
                self.draw_close_x(row_layout.delete_btn, p.text_secondary.with_alpha(alpha))?;
            }
            Ok(())
        });
        unsafe {
            self.d2d_ctx.PopAxisAlignedClip();
        }
        list_res?;

        if max_scroll > 0.5 {
            self.paint_scrollbar(
                s.scrollbar_track,
                scroll_y,
                max_scroll,
                s.list_rect.height,
                p,
                alpha,
            )?;
        }
        Ok(())
    }

    fn paint_scrollbar(
        &self,
        track: RectF,
        scroll_y: f32,
        max_scroll: f32,
        viewport_h: f32,
        p: ThemePalette,
        alpha: f32,
    ) -> windows::core::Result<()> {
        self.fill_rounded(track, 1.5, p.well_bg.with_alpha(alpha))?;
        let content_h = (viewport_h + max_scroll).max(1.0);
        let thumb_h = (track.height * (viewport_h / content_h)).clamp(16.0, track.height);
        let travel = (track.height - thumb_h).max(0.0);
        let ratio = if max_scroll > 0.0 {
            (scroll_y / max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let thumb_y = track.y + travel * ratio;
        self.fill_rounded(
            RectF {
                x: track.x,
                y: thumb_y,
                width: track.width,
                height: thumb_h,
            },
            1.5,
            p.text_muted.with_alpha(alpha * 0.85),
        )
    }

    fn paint_incoming_notification(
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

    fn paint_hardware_hud(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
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

    fn paint_drag_over(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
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

    fn draw_tab_icon(&self, tab: ActiveTab, r: RectF, color: Rgba) -> windows::core::Result<()> {
        match tab {
            ActiveTab::Media => self.draw_mini_disc_glyph(r, color),
            ActiveTab::Pomodoro => {
                let brush = self.solid_brush(color);
                let cx = r.x + r.width * 0.5;
                let cy = r.y + r.height * 0.54;
                let rad = (r.width.min(r.height) * 0.36).max(3.5);
                unsafe {
                    self.d2d_ctx.DrawEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: cx, y: cy },
                            radiusX: rad,
                            radiusY: rad,
                        },
                        brush,
                        1.4,
                        &self.round_stroke,
                    );
                    self.d2d_ctx.DrawLine(
                        D2D_POINT_2F { x: cx, y: cy },
                        D2D_POINT_2F {
                            x: cx,
                            y: cy - rad * 0.55,
                        },
                        brush,
                        1.4,
                        &self.round_stroke,
                    );
                    self.d2d_ctx.DrawLine(
                        D2D_POINT_2F { x: cx, y: cy },
                        D2D_POINT_2F {
                            x: cx + rad * 0.45,
                            y: cy + rad * 0.15,
                        },
                        brush,
                        1.4,
                        &self.round_stroke,
                    );
                }
                Ok(())
            }
            ActiveTab::Stash => self.draw_stash_item_glyph(r, true, false, color),
            ActiveTab::Battery => self.draw_mini_battery_glyph(r, 75, false, color),
            ActiveTab::Notifications => self.draw_bell_glyph(r, color),
        }
    }

    fn draw_bell_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        let sx = r.width / 14.0;
        let sy = r.height / 14.0;
        let stroke_w = 1.35 / sx.min(sy).max(0.5);
        let mat = Matrix3x2 {
            M11: sx,
            M12: 0.0,
            M21: 0.0,
            M22: sy,
            M31: r.x,
            M32: r.y,
        };
        let brush = self.solid_brush(color);
        self.with_transform(mat, || {
            unsafe {
                self.d2d_ctx
                    .DrawGeometry(&self.glyphs.bell, brush, stroke_w, &self.round_stroke);
            }
            Ok(())
        })?;
        let cx = r.x + r.width * 0.5;
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx - 1.5,
                    y: r.y + r.height * 0.88,
                },
                D2D_POINT_2F {
                    x: cx + 1.5,
                    y: r.y + r.height * 0.88,
                },
                brush,
                1.5,
                &self.round_stroke,
            );
        }
        Ok(())
    }

    fn draw_moon_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        let sx = r.width / 10.0;
        let sy = r.height / 10.0;
        let stroke_w = 1.5 / sx.min(sy).max(0.5);
        let mat = Matrix3x2 {
            M11: sx,
            M12: 0.0,
            M21: 0.0,
            M22: sy,
            M31: r.x,
            M32: r.y,
        };
        let brush = self.solid_brush(color);
        self.with_transform(mat, || {
            unsafe {
                self.d2d_ctx
                    .DrawGeometry(&self.glyphs.moon, brush, stroke_w, &self.round_stroke);
            }
            Ok(())
        })
    }

    fn draw_stash_item_glyph(
        &self,
        r: RectF,
        is_file: bool,
        is_image: bool,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let box_r = RectF {
            x: r.x + 1.5,
            y: r.y + 1.5,
            width: (r.width - 3.0).max(4.0),
            height: (r.height - 3.0).max(4.0),
        };
        let rr = to_rounded_rect(box_r, 2.5);
        unsafe {
            self.d2d_ctx
                .DrawRoundedRectangle(&rr, brush, 1.35, &self.round_stroke);
            if is_image {
                let cx = box_r.x + box_r.width * 0.34;
                let cy = box_r.y + box_r.height * 0.36;
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: cx, y: cy },
                        radiusX: 1.4,
                        radiusY: 1.4,
                    },
                    brush,
                );
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: box_r.x + 2.0,
                        y: box_r.bottom() - 2.0,
                    },
                    D2D_POINT_2F {
                        x: box_r.x + box_r.width * 0.65,
                        y: box_r.y + box_r.height * 0.52,
                    },
                    brush,
                    1.2,
                    &self.round_stroke,
                );
            } else if is_file {
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: box_r.x + 2.5,
                        y: box_r.y + box_r.height * 0.36,
                    },
                    D2D_POINT_2F {
                        x: box_r.right() - 2.5,
                        y: box_r.y + box_r.height * 0.36,
                    },
                    brush,
                    1.2,
                    &self.round_stroke,
                );
            } else {
                let y1 = box_r.y + box_r.height * 0.38;
                let y2 = box_r.y + box_r.height * 0.66;
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: box_r.x + 2.5,
                        y: y1,
                    },
                    D2D_POINT_2F {
                        x: box_r.right() - 2.5,
                        y: y1,
                    },
                    brush,
                    1.2,
                    &self.round_stroke,
                );
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: box_r.x + 2.5,
                        y: y2,
                    },
                    D2D_POINT_2F {
                        x: box_r.right() - 4.0,
                        y: y2,
                    },
                    brush,
                    1.2,
                    &self.round_stroke,
                );
            }
        }
        Ok(())
    }

    fn draw_pin_glyph(&self, r: RectF, pinned: bool, color: Rgba) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let cx = r.x + r.width * 0.5;
        let cy = r.y + r.height * 0.44;
        unsafe {
            let ell = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: 2.8,
                radiusY: 2.8,
            };
            if pinned {
                self.d2d_ctx.FillEllipse(&ell, brush);
            } else {
                self.d2d_ctx
                    .DrawEllipse(&ell, brush, 1.3, &self.round_stroke);
            }
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F { x: cx, y: cy + 2.8 },
                D2D_POINT_2F { x: cx, y: cy + 6.2 },
                brush,
                1.3,
                &self.round_stroke,
            );
        }
        Ok(())
    }

    fn draw_volume_glyph(
        &self,
        r: RectF,
        level: u8,
        muted: bool,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let cy = r.y + r.height * 0.5;
        let brush = self.solid_brush(color);
        self.with_translation(r.x, cy, || {
            unsafe {
                self.d2d_ctx.FillGeometry(&self.glyphs.speaker, brush, None);
            }
            Ok(())
        })?;
        unsafe {
            if muted || level == 0 {
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: r.x + 12.0,
                        y: cy - 3.2,
                    },
                    D2D_POINT_2F {
                        x: r.x + 16.5,
                        y: cy + 3.2,
                    },
                    brush,
                    1.6,
                    &self.round_stroke,
                );
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: r.x + 16.5,
                        y: cy - 3.2,
                    },
                    D2D_POINT_2F {
                        x: r.x + 12.0,
                        y: cy + 3.2,
                    },
                    brush,
                    1.6,
                    &self.round_stroke,
                );
            } else {
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: r.x + 12.5,
                        y: cy - 3.0,
                    },
                    D2D_POINT_2F {
                        x: r.x + 12.5,
                        y: cy + 3.0,
                    },
                    brush,
                    1.5,
                    &self.round_stroke,
                );
                if level >= 50 {
                    self.d2d_ctx.DrawLine(
                        D2D_POINT_2F {
                            x: r.x + 15.8,
                            y: cy - 5.2,
                        },
                        D2D_POINT_2F {
                            x: r.x + 15.8,
                            y: cy + 5.2,
                        },
                        brush,
                        1.5,
                        &self.round_stroke,
                    );
                }
            }
        }
        Ok(())
    }

    fn draw_sun_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let cx = r.x + r.width * 0.5;
        let cy = r.y + r.height * 0.5;
        unsafe {
            self.d2d_ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: 3.4,
                    radiusY: 3.4,
                },
                brush,
            );
            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (s, c) = angle.sin_cos();
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: cx + c * 5.6,
                        y: cy + s * 5.6,
                    },
                    D2D_POINT_2F {
                        x: cx + c * 7.6,
                        y: cy + s * 7.6,
                    },
                    brush,
                    1.4,
                    &self.round_stroke,
                );
            }
        }
        Ok(())
    }

    fn draw_drop_arrow_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn paint_system_toast(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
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
        self.draw_mini_battery_glyph(
            RectF {
                x: layout.icon_badge.x + 10.0,
                y: layout.icon_badge.y + 11.0,
                width: 14.0,
                height: 12.0,
            },
            toast.percentage.unwrap_or(50),
            false,
            tone.with_alpha(alpha),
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

    #[allow(clippy::too_many_arguments)]
    fn paint_button_bg(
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

    fn draw_bitmap_rounded(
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

    fn draw_progress_arc(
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

    fn draw_mini_disc_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_mini_equalizer_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_mini_pause_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_timer_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5 + 1.5;
        let r = 8.0;
        let dial = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        let fill = self.solid_brush(color.with_alpha(0.14));
        unsafe {
            self.d2d_ctx.FillEllipse(&dial, fill);
        }
        let brush = self.solid_brush(color);
        unsafe {
            self.d2d_ctx.DrawEllipse(&dial, brush, 1.7, None);
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx - 3.0,
                    y: cy - r - 2.6,
                },
                D2D_POINT_2F {
                    x: cx + 3.0,
                    y: cy - r - 2.6,
                },
                brush,
                1.7,
                &self.round_stroke,
            );
        }
        self.with_translation(cx, cy, || {
            unsafe {
                self.d2d_ctx
                    .DrawGeometry(&self.glyphs.timer_hands, brush, 1.7, &self.round_stroke);
            }
            Ok(())
        })
    }

    fn draw_coffee_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5 - 1.0;
        let cy = rect.y + rect.height * 0.5 + 1.5;
        self.with_translation(cx, cy, || {
            let fill = self.solid_brush(color.with_alpha(0.14));
            unsafe {
                self.d2d_ctx
                    .FillGeometry(&self.glyphs.coffee_cup, fill, None);
            }
            let brush = self.solid_brush(color);
            unsafe {
                self.d2d_ctx
                    .DrawGeometry(&self.glyphs.coffee_cup, brush, 1.6, &self.round_stroke);
                self.d2d_ctx.DrawGeometry(
                    &self.glyphs.coffee_handle,
                    brush,
                    1.6,
                    &self.round_stroke,
                );
            }
            Ok(())
        })?;
        let brush = self.solid_brush(color);
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx - 2.5,
                    y: cy - 7.5,
                },
                D2D_POINT_2F {
                    x: cx - 2.5,
                    y: cy - 9.8,
                },
                brush,
                1.4,
                &self.round_stroke,
            );
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx + 1.5,
                    y: cy - 7.5,
                },
                D2D_POINT_2F {
                    x: cx + 1.5,
                    y: cy - 9.8,
                },
                brush,
                1.4,
                &self.round_stroke,
            );
        }
        Ok(())
    }

    fn stroke_rounded(&self, rect: RectF, radius: f32, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_disc_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_mini_battery_glyph(
        &self,
        rect: RectF,
        percentage: u8,
        is_charging: bool,
        color: Rgba,
    ) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let body = RectF {
            x: cx - 6.5,
            y: cy - 4.0,
            width: 11.5,
            height: 8.0,
        };
        let brush = self.solid_brush(color);
        let rr = to_rounded_rect(body, 2.0);
        unsafe {
            self.d2d_ctx.DrawRoundedRectangle(&rr, brush, 1.2, None);
        }
        let tip = RectF {
            x: body.right() + 0.8,
            y: cy - 1.8,
            width: 1.4,
            height: 3.6,
        };
        self.fill_rounded(tip, 0.6, color)?;

        let fill_w = ((body.width - 3.6) * (percentage.min(100) as f32 / 100.0)).max(1.5);
        self.fill_rounded(
            RectF {
                x: body.x + 1.8,
                y: body.y + 1.8,
                width: fill_w,
                height: body.height - 3.6,
            },
            0.8,
            color,
        )?;

        if is_charging {
            let bolt_brush = self.solid_brush(Rgba::from_hex(0xFFFFFF, 0.92));
            self.with_translation(cx, cy, || {
                unsafe {
                    self.d2d_ctx
                        .FillGeometry(&self.glyphs.charging_bolt, bolt_brush, None);
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    fn draw_vertical_hairline(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_horizontal_hairline(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn fill_dot(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_prev_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        self.fill_rounded(
            RectF {
                x: cx - 5.5,
                y: cy - 4.5,
                width: 1.8,
                height: 9.0,
            },
            0.9,
            color,
        )?;
        let brush = self.solid_brush(color);
        self.with_translation(cx, cy, || {
            unsafe {
                self.d2d_ctx
                    .FillGeometry(&self.glyphs.prev_tri, brush, None);
            }
            Ok(())
        })
    }

    fn draw_next_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let brush = self.solid_brush(color);
        self.with_translation(cx, cy, || {
            unsafe {
                self.d2d_ctx
                    .FillGeometry(&self.glyphs.next_tri, brush, None);
            }
            Ok(())
        })?;
        self.fill_rounded(
            RectF {
                x: cx + 3.7,
                y: cy - 4.5,
                width: 1.8,
                height: 9.0,
            },
            0.9,
            color,
        )
    }

    fn draw_play_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5 + 0.8;
        let cy = rect.y + rect.height * 0.5;
        let brush = self.solid_brush(color);
        self.with_translation(cx, cy, || {
            unsafe {
                self.d2d_ctx
                    .FillGeometry(&self.glyphs.play_tri, brush, None);
            }
            Ok(())
        })
    }

    fn draw_pause_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        self.fill_rounded(
            RectF {
                x: cx - 4.4,
                y: cy - 5.4,
                width: 3.0,
                height: 10.8,
            },
            1.2,
            color,
        )?;
        self.fill_rounded(
            RectF {
                x: cx + 1.4,
                y: cy - 5.4,
                width: 3.0,
                height: 10.8,
            },
            1.2,
            color,
        )
    }

    fn draw_chevron_up(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let brush = self.solid_brush(color);
        self.with_translation(cx, cy, || {
            unsafe {
                self.d2d_ctx
                    .DrawGeometry(&self.glyphs.chevron_up, brush, 1.6, &self.round_stroke);
            }
            Ok(())
        })
    }

    fn draw_close_x(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let brush = self.solid_brush(color);
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx - 3.5,
                    y: cy - 3.5,
                },
                D2D_POINT_2F {
                    x: cx + 3.5,
                    y: cy + 3.5,
                },
                brush,
                1.5,
                &self.round_stroke,
            );
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: cx + 3.5,
                    y: cy - 3.5,
                },
                D2D_POINT_2F {
                    x: cx - 3.5,
                    y: cy + 3.5,
                },
                brush,
                1.5,
                &self.round_stroke,
            );
        }
        Ok(())
    }

    fn with_translation<F>(&self, dx: f32, dy: f32, f: F) -> windows::core::Result<()>
    where
        F: FnOnce() -> windows::core::Result<()>,
    {
        if dx.abs() < 0.001 && dy.abs() < 0.001 {
            return f();
        }
        self.with_transform(Matrix3x2::translation(dx, dy), f)
    }

    fn with_transform<F>(&self, local: Matrix3x2, f: F) -> windows::core::Result<()>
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

    fn fill_rounded(&self, rect: RectF, radius: f32, color: Rgba) -> windows::core::Result<()> {
        let brush = self.solid_brush(color);
        let rr = to_rounded_rect(rect, radius);
        unsafe {
            self.d2d_ctx.FillRoundedRectangle(&rr, brush);
        }
        Ok(())
    }

    #[inline]
    fn solid_brush(&self, color: Rgba) -> &ID2D1SolidColorBrush {
        unsafe {
            self.solid_brush.SetColor(&color.to_d2d());
        }
        &self.solid_brush
    }

    fn cached_surface_gradient(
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

    fn cached_sheen_gradient(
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

fn build_cached_glyphs(factory: &ID2D1Factory1) -> windows::core::Result<CachedGlyphs> {
    let make_tri = |p0: D2D_POINT_2F,
                    p1: D2D_POINT_2F,
                    p2: D2D_POINT_2F|
     -> windows::core::Result<ID2D1PathGeometry1> {
        let g: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
        let sink = unsafe { g.Open()? };
        unsafe {
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(p1);
            sink.AddLine(p2);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
        Ok(g)
    };

    // Bell in 14x14 reference space.
    let bell: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
    {
        let sink = unsafe { bell.Open()? };
        let cx = 7.0_f32;
        let top = 14.0 * 0.14;
        let bot = 14.0 * 0.74;
        let hw = 14.0 * 0.34;
        unsafe {
            sink.BeginFigure(
                D2D_POINT_2F { x: cx - hw, y: bot },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddLine(D2D_POINT_2F {
                x: cx - hw * 0.78,
                y: top + 14.0 * 0.24,
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F {
                    x: cx - hw * 0.78,
                    y: top,
                },
                point2: D2D_POINT_2F {
                    x: cx + hw * 0.78,
                    y: top,
                },
                point3: D2D_POINT_2F {
                    x: cx + hw * 0.78,
                    y: top + 14.0 * 0.24,
                },
            });
            sink.AddLine(D2D_POINT_2F { x: cx + hw, y: bot });
            sink.AddLine(D2D_POINT_2F { x: cx - hw, y: bot });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
    }

    // Moon in 10x10 reference space.
    let moon: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
    {
        let sink = unsafe { moon.Open()? };
        let cx = 5.0_f32;
        let cy = 5.0_f32;
        let rad = 4.2_f32;
        unsafe {
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: cx + rad * 0.15,
                    y: cy - rad,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F {
                    x: cx + rad * 0.85,
                    y: cy + rad * 0.45,
                },
                size: D2D_SIZE_F {
                    width: rad,
                    height: rad,
                },
                rotationAngle: 0.0,
                sweepDirection:
                    windows::Win32::Graphics::Direct2D::D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_LARGE,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
        }
    }

    // Speaker cone with origin at (r.x, cy).
    let speaker: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
    {
        let sink = unsafe { speaker.Open()? };
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: 1.5, y: -3.0 }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: 5.0, y: -3.0 });
            sink.AddLine(D2D_POINT_2F { x: 9.2, y: -6.5 });
            sink.AddLine(D2D_POINT_2F { x: 9.2, y: 6.5 });
            sink.AddLine(D2D_POINT_2F { x: 5.0, y: 3.0 });
            sink.AddLine(D2D_POINT_2F { x: 1.5, y: 3.0 });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
    }

    let timer_hands: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
    {
        let sink = unsafe { timer_hands.Open()? };
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: 0.0, y: -4.2 }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLine(D2D_POINT_2F { x: 0.0, y: 0.0 });
            sink.AddLine(D2D_POINT_2F { x: 3.2, y: 1.8 });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
        }
    }

    let coffee_cup: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
    {
        let sink = unsafe { coffee_cup.Open()? };
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: -6.5, y: -4.5 }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: 5.5, y: -4.5 });
            sink.AddLine(D2D_POINT_2F { x: 4.5, y: 4.5 });
            sink.AddLine(D2D_POINT_2F { x: -5.5, y: 4.5 });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
    }

    let coffee_handle: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
    {
        let sink = unsafe { coffee_handle.Open()? };
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: 5.5, y: -3.0 }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: 5.0, y: 2.6 },
                size: D2D_SIZE_F {
                    width: 3.2,
                    height: 2.8,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
        }
    }

    let chevron_up: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry()? };
    {
        let sink = unsafe { chevron_up.Open()? };
        unsafe {
            sink.BeginFigure(D2D_POINT_2F { x: -4.0, y: 1.8 }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLine(D2D_POINT_2F { x: 0.0, y: -2.2 });
            sink.AddLine(D2D_POINT_2F { x: 4.0, y: 1.8 });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
        }
    }

    Ok(CachedGlyphs {
        bell,
        moon,
        speaker,
        timer_hands,
        coffee_cup,
        coffee_handle,
        prev_tri: make_tri(
            D2D_POINT_2F { x: -2.6, y: 0.0 },
            D2D_POINT_2F { x: 5.0, y: -4.6 },
            D2D_POINT_2F { x: 5.0, y: 4.6 },
        )?,
        next_tri: make_tri(
            D2D_POINT_2F { x: 2.6, y: 0.0 },
            D2D_POINT_2F { x: -5.0, y: -4.6 },
            D2D_POINT_2F { x: -5.0, y: 4.6 },
        )?,
        play_tri: make_tri(
            D2D_POINT_2F { x: -4.5, y: -5.6 },
            D2D_POINT_2F { x: 5.4, y: 0.0 },
            D2D_POINT_2F { x: -4.5, y: 5.6 },
        )?,
        chevron_up,
        charging_bolt: make_tri(
            D2D_POINT_2F { x: 1.0, y: -3.0 },
            D2D_POINT_2F { x: -2.0, y: 0.5 },
            D2D_POINT_2F { x: 1.5, y: 3.0 },
        )?,
    })
}

fn pomodoro_phase_tone(engine: PomodoroEngine, palette: ThemePalette) -> (Rgba, Rgba) {
    if engine.is_paused_mid_session() {
        return (palette.semantic_amber, palette.semantic_amber_soft);
    }
    match engine.phase {
        PomodoroPhase::ShortBreak => (palette.semantic_emerald, palette.semantic_emerald_soft),
        PomodoroPhase::LongBreak => (palette.semantic_ice, palette.semantic_ice_soft),
        PomodoroPhase::Idle | PomodoroPhase::Focus => (palette.accent, palette.accent_soft),
    }
}

fn battery_tone_color(percentage: u8, is_charging: bool, palette: ThemePalette) -> Rgba {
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
        d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        d2d_ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    Ok(bitmap)
}

fn create_text_formats(dwrite: &IDWriteFactory) -> Result<TextFormats, String> {
    let font_family = resolve_ui_font_family(dwrite);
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
            &font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            13.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        idle_label: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            12.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        idle_battery: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        header_time: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        tab_label: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        source_badge: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        title: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            14.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        artist: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            12.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        time_leading: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            11.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        time_trailing: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            11.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        pomo_countdown: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            28.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        btn_center: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            12.0,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        small_center: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
        row_title: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_MEDIUM,
            12.5,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        row_sub: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_NORMAL,
            11.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        row_pct: build_format(
            dwrite,
            &font_family,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            12.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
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
