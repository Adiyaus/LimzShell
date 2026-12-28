use std::cell::RefCell;
use std::f32::consts::FRAC_PI_2;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use limzshell_core::events::{HardwareHudEvent, HardwareHudKind};
use limzshell_core::models::{
    BatteryDevice, BatterySourceKind, ClipboardItem, ClipboardItemKind, NotificationsState,
    PomodoroPhase, ShellNotification, ShellShapeProfile, StashItem,
};
use limzshell_core::services::hud::format_hud_label;
use limzshell_core::services::media::MediaThumbnailRgba;
use limzshell_core::services::notifications::NotificationAccessStatus;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1, ID2D1LinearGradientBrush, ID2D1PathGeometry1,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1_UNIT_MODE_DIPS,
};
use windows::Win32::Graphics::DirectComposition::{IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, IDWriteTypography, DWRITE_FONT_FEATURE,
    DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN};
use windows::Win32::Graphics::Dxgi::{
    IDXGISurface, IDXGISwapChain1, DXGI_PRESENT, DXGI_SWAP_CHAIN_FLAG,
};

use crate::dock_state::BarPosition;
use crate::gpu::{is_device_lost, SharedGraphicsDevice};
use crate::icons::{draw_lucide_centered, draw_lucide_icon, LucideIcon};
use crate::layout::{
    max_list_scroll_y, AlertLayout, DragOverLayout, ExpandedLayout, HardwareHudLayout, HitTarget,
    IdleLayout, IncomingNotifLayout, RectF, TabScrollEdgeZone, ToastLayout,
};
use crate::pomodoro::{format_duration_secs, PomodoroEngine};
use crate::state_machine::{
    format_byte_size, format_eta_minutes, format_relative_time, ActiveTab, PillToastKind,
    PillToastPayload, PomodoroAlertPayload, StashFilter, TopPillMode,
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
    pub bar_position: BarPosition,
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
    pub hovered_tab_edge: Option<TabScrollEdgeZone>,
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
    dark_tint: Option<Rgba>,
    light_tint: Option<Rgba>,
}

struct CachedSurfaceGradient {
    top: Rgba,
    mid: Rgba,
    bottom: Rgba,
    brush: ID2D1LinearGradientBrush,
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
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    generation: u64,
    hwnd: HWND,
    width_px: u32,
    height_px: u32,
    scale: f32,
    swap_chain: IDXGISwapChain1,
    d2d_factory: ID2D1Factory1,
    d2d_ctx: ID2D1DeviceContext,
    _target_bitmap: Option<ID2D1Bitmap1>,
    dwrite: IDWriteFactory,
    formats: TextFormats,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    round_stroke: ID2D1StrokeStyle1,
    dashed_stroke: ID2D1StrokeStyle1,
    solid_brush: ID2D1SolidColorBrush,
    surface_gradient: Option<CachedSurfaceGradient>,
    sheen_gradient: Option<(bool, ID2D1LinearGradientBrush)>,
    album_art: Option<CachedAlbumArt>,
}

impl GraphicsEngine {
    pub fn new(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) -> Result<Self, String> {
        let (surface, d2d_factory, dwrite, font_family, round_stroke, dashed_stroke, generation) = {
            let dev = gpu.borrow();
            let surface = dev.create_window_surface(hwnd, width_px, height_px, scale)?;
            (
                surface,
                dev.d2d_factory.clone(),
                dev.dwrite.clone(),
                dev.font_family.clone(),
                dev.round_stroke.clone(),
                dev.dashed_stroke.clone(),
                dev.generation(),
            )
        };
        let formats = create_text_formats(&dwrite, &font_family)?;

        Ok(Self {
            gpu,
            generation,
            hwnd,
            width_px: surface.width_px,
            height_px: surface.height_px,
            scale: surface.scale,
            swap_chain: surface.swap_chain,
            d2d_factory,
            d2d_ctx: surface.d2d_ctx,
            _target_bitmap: surface.target_bitmap,
            dwrite,
            formats,
            _dcomp_target: surface._dcomp_target,
            _dcomp_visual: surface._dcomp_visual,
            round_stroke,
            dashed_stroke,
            solid_brush: surface.solid_brush,
            surface_gradient: None,
            sheen_gradient: None,
            album_art: None,
        })
    }

    fn rebuild_for_current_device(&mut self) -> Result<(), String> {
        let gpu = Rc::clone(&self.gpu);
        *self = Self::new(gpu, self.hwnd, self.width_px, self.height_px, self.scale)?;
        Ok(())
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
                let dark_tint = extract_ambient_album_tint(&t.bytes, t.width, t.height, false);
                let light_tint = extract_ambient_album_tint(&t.bytes, t.width, t.height, true);
                self.album_art = Some(CachedAlbumArt {
                    track_key: t.track_key.clone(),
                    bitmap,
                    dark_tint,
                    light_tint,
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
        if self.width_px == w
            && self.height_px == h
            && (self.scale - safe_scale).abs() < 1e-4
            && self._target_bitmap.is_some()
        {
            return Ok(());
        }
        self.width_px = w;
        self.height_px = h;
        self.scale = safe_scale;

        // Release both D2D target binding and owned bitmap COM ref before DXGI ResizeBuffers.
        unsafe {
            self.d2d_ctx.SetTarget(None);
        }
        self._target_bitmap = None;
        let res = unsafe {
            self.swap_chain
                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
        };
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                self.gpu.borrow_mut().recreate()?;
            }
            self.rebuild_for_current_device()?;
            return Ok(());
        }

        self._target_bitmap = Some(bind_swapchain_target(
            &self.d2d_ctx,
            &self.swap_chain,
            safe_scale,
        )?);
        let _ = self.gpu.borrow().commit();
        Ok(())
    }

    pub fn render(
        &mut self,
        state: &RenderState<'_>,
        thumb: Option<&MediaThumbnailRgba>,
    ) -> Result<(), String> {
        if self.generation != self.gpu.borrow().generation() {
            self.rebuild_for_current_device()?;
        }
        self.sync_album_art(thumb);
        match self.draw_frame(state) {
            Ok(()) => Ok(()),
            Err(err) if is_device_lost(err.code()) => {
                self.gpu.borrow_mut().recreate()?;
                self.rebuild_for_current_device()?;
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
        }
        Ok(())
    }

    fn paint_capsule(&mut self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let pill = state.pill_rect;
        let palette = state.palette;
        let bg_brush = self.cached_surface_gradient(pill, palette)?;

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

    fn paint_interior(&self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let p = state.expand_progress.clamp(0.0, 1.0);
        let settle_dir = if state.bar_position.unfolds_downward() {
            -1.0
        } else {
            1.0
        };
        if p < 0.36 {
            let alpha = (1.0 - p / 0.36).clamp(0.0, 1.0);
            let dy = 2.5 * settle_dir * (1.0 - alpha);
            self.with_translation(0.0, dy, || self.paint_idle_content(state, alpha))?;
        }
        if p > 0.30 {
            let alpha = ((p - 0.30) / 0.70).clamp(0.0, 1.0);
            let dy = 5.0 * settle_dir * (1.0 - alpha);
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
            self.draw_mini_battery_glyph(
                bat_icon,
                pct,
                is_charging,
                tone.with_alpha(alpha),
                p.text_primary.with_alpha(0.16 * alpha),
            )?;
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
        self.draw_collapse_chevron(
            layout.close_btn,
            state.bar_position,
            p.text_secondary.with_alpha(alpha),
        )?;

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
        })?;

        if let Some(edge) = state.hovered_tab_edge {
            let body_top = layout.header_divider.bottom();
            let cy = body_top + (layout.pill.bottom() - body_top) * 0.5;
            let (cx, icon) = match edge {
                TabScrollEdgeZone::Left => (layout.pill.x + 8.0, LucideIcon::ChevronLeft),
                TabScrollEdgeZone::Right => (layout.pill.right() - 8.0, LucideIcon::ChevronRight),
            };
            let gpu = self.gpu.borrow();
            draw_lucide_centered(
                &self.d2d_ctx,
                &gpu,
                &self.solid_brush,
                icon,
                cx,
                cy,
                12.0,
                p.text_secondary.with_alpha(alpha * 0.42),
            );
        }
        Ok(())
    }

    fn paint_media_tab(&self, state: &RenderState<'_>, alpha: f32) -> windows::core::Result<()> {
        let m = &state.expanded_layout.media;
        let p = state.palette;
        let art_r = ThemePalette::control_radius(state.shape);
        let ambient_tint = if state.has_session {
            self.album_art.as_ref().and_then(|a| {
                if p.is_light {
                    a.light_tint
                } else {
                    a.dark_tint
                }
            })
        } else {
            None
        };

        if let Some(tint) = ambient_tint {
            let pill = state.expanded_layout.pill;
            let body_top = state.expanded_layout.header_divider.bottom();
            let wash_rect = RectF {
                x: pill.x,
                y: body_top,
                width: pill.width,
                height: (pill.bottom() - body_top).max(1.0),
            };
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: tint.with_alpha(alpha).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.58,
                    color: tint.with_alpha(alpha * 0.35).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba { a: 0.0, ..tint }.to_d2d(),
                },
            ];
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: wash_rect.x,
                    y: wash_rect.y,
                },
                endPoint: D2D_POINT_2F {
                    x: wash_rect.right(),
                    y: wash_rect.bottom(),
                },
            };
            unsafe {
                if let Ok(col) = ID2D1RenderTarget::CreateGradientStopCollection(
                    &self.d2d_ctx,
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) {
                    if let Ok(brush) = self.d2d_ctx.CreateLinearGradientBrush(&props, None, &col) {
                        self.d2d_ctx.FillRectangle(&to_d2d_rect(wash_rect), &brush);
                    }
                }
            }
        }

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
        let art_rim_color = ambient_tint
            .map(|t| Rgba {
                a: 0.44 * alpha,
                ..t
            })
            .unwrap_or_else(|| p.border.with_alpha(alpha));
        let art_rim = self.solid_brush(art_rim_color);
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
            let halo_brush = self.solid_brush(p.accent.with_alpha(0.22 * alpha));
            unsafe {
                self.d2d_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: thumb_x,
                            y: thumb_y,
                        },
                        radiusX: thumb_r + 3.0,
                        radiusY: thumb_r + 3.0,
                    },
                    halo_brush,
                );
            }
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
                p.text_primary.with_alpha(0.16 * alpha),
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

    fn draw_lucide(&self, icon: LucideIcon, r: RectF, color: Rgba, stroke_width: f32) {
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

    fn draw_tab_icon(&self, tab: ActiveTab, r: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_bell_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Bell, r, color, 1.85);
        Ok(())
    }

    fn draw_moon_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Moon, r, color, 1.85);
        Ok(())
    }

    fn draw_stash_item_glyph(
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

    fn draw_pin_glyph(&self, r: RectF, _pinned: bool, color: Rgba) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Pin, r, color, 1.85);
        Ok(())
    }

    fn draw_volume_glyph(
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

    fn draw_sun_glyph(&self, r: RectF, color: Rgba) -> windows::core::Result<()> {
        self.draw_lucide(LucideIcon::Sun, r, color, 1.85);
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
        let ring_dim = 16.0;
        self.draw_mini_battery_glyph(
            RectF {
                x: layout.icon_badge.x + (layout.icon_badge.width - ring_dim) * 0.5,
                y: layout.icon_badge.y + (layout.icon_badge.height - ring_dim) * 0.5,
                width: ring_dim,
                height: ring_dim,
            },
            toast.percentage.unwrap_or(50),
            false,
            tone.with_alpha(alpha),
            p.text_primary.with_alpha(0.16 * alpha),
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

    fn draw_coffee_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_next_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_play_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_pause_glyph(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

    fn draw_collapse_chevron(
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

    fn draw_close_x(&self, rect: RectF, color: Rgba) -> windows::core::Result<()> {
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

fn create_text_formats(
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

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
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

fn to_rounded_rect(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_album_tint_handles_empty_black_white_and_clamps_chromatic_colors() {
        assert!(extract_ambient_album_tint(&[], 0, 0, false).is_none());
        assert!(extract_ambient_album_tint(&[0, 0, 0, 255], 0, 1, false).is_none());

        // Pure black and pure white have zero chroma -> None.
        let black = [0u8, 0, 0, 255].repeat(16);
        assert!(extract_ambient_album_tint(&black, 4, 4, false).is_none());
        let white = [255u8, 255, 255, 255].repeat(16);
        assert!(extract_ambient_album_tint(&white, 4, 4, true).is_none());

        // Saturated crimson image produces a clamped ambient tint for both Dark and Light themes.
        let crimson = [235u8, 35, 65, 255].repeat(16);
        let dark_tint = extract_ambient_album_tint(&crimson, 4, 4, false).expect("dark tint");
        let light_tint = extract_ambient_album_tint(&crimson, 4, 4, true).expect("light tint");

        assert!(dark_tint.r > dark_tint.g && dark_tint.r > dark_tint.b);
        assert!(dark_tint.a >= 0.08 && dark_tint.a <= 0.16);
        assert!(light_tint.a >= 0.08 && light_tint.a <= 0.16);
        // Light theme tint stays slightly deeper (lower max channel) than dark theme tint.
        assert!(light_tint.r <= dark_tint.r + 0.05);
    }
}
