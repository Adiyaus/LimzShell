use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::mem::ManuallyDrop;
use std::rc::Rc;

use limzshell_core::events::{WeatherIconKind, WeatherSnapshot};
use limzshell_core::models::{
    AudioOutputDevice, AudioOutputKind, AudioSessionVolume, BluetoothDeviceInfo, CaffeineStatus,
    MicrophoneStatus, PrivacyIndicatorState, QuickControlsState, ShellShapeProfile, SystemStats,
    WifiNetwork,
};
use limzshell_core::os::wic::image_bytes_to_rgba;
use limzshell_core::services::controls::format_audio_output_label;
use limzshell_core::services::preview::RawWindowPreviewBgra;
use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1LinearGradientBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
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
    DockHitTarget, DockLayout, DockTooltipSpec, LeftSystemPanelLayout, LeftWeatherPanelLayout,
    PreviewCardLayout, RightControlsPanelLayout,
};
use crate::dock_state::{
    build_month_grid, format_full_date, format_month_year, format_short_date, ControlCenterSubView,
    DockAppSlot, LocalDate, PendingPowerConfirm, CALENDAR_WEEKDAY_SHORT,
};
use crate::gpu::{is_device_lost, SharedGraphicsDevice, WindowRenderSurface};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

const MAX_GPU_ICON_CACHE: usize = 64;

pub struct DockRenderState<'a> {
    pub palette: ThemePalette,
    pub shape: ShellShapeProfile,
    pub layout: &'a DockLayout,
    pub stats: &'a SystemStats,
    pub weather: &'a WeatherSnapshot,
    pub today: LocalDate,
    pub calendar_view_year: i32,
    pub calendar_view_month: u32,
    pub privacy: &'a PrivacyIndicatorState,
    pub caffeine: CaffeineStatus,
    pub slots: &'a [DockAppSlot],
    pub volume_percent: u8,
    pub volume_muted: bool,
    pub brightness_supported: bool,
    pub brightness_percent: u8,
    pub network: &'a QuickControlsState,
    pub mic: &'a MicrophoneStatus,
    pub audio_sessions: &'a [AudioSessionVolume],
    pub audio_outputs: &'a [AudioOutputDevice],
    pub mixer_scroll: usize,
    pub wifi_networks: &'a [WifiNetwork],
    pub bt_devices: &'a [BluetoothDeviceInfo],
    pub subview_scroll: usize,
    pub power_confirm: PendingPowerConfirm,
    pub hovered: DockHitTarget,
    pub pressed: DockHitTarget,
    pub hover_lift: f32,
    pub preview_opacity: f32,
    pub preview_title: &'a str,
    pub preview_minimized: bool,
    pub preview_hwnd: Option<isize>,
    pub search_open: bool,
    pub idle_indicator_opacity: f32,
    /// Active pinned-app drag-reorder visual state: `(from_idx, target_idx, drag_offset_x_dip)`.
    pub pin_drag: Option<(usize, usize, f32)>,
    pub tooltip: Option<DockTooltipSpec>,
}

struct DockTextFormats {
    metric_label: IDWriteTextFormat,
    metric_val: IDWriteTextFormat,
    weather_temp: IDWriteTextFormat,
    weather_hero: IDWriteTextFormat,
    stat_hero: IDWriteTextFormat,
    panel_title: IDWriteTextFormat,
    section_caps: IDWriteTextFormat,
    small_label: IDWriteTextFormat,
    volume_pct: IDWriteTextFormat,
    monogram: IDWriteTextFormat,
    preview_title: IDWriteTextFormat,
    clock_center: IDWriteTextFormat,
    status_trailing: IDWriteTextFormat,
    tooltip: IDWriteTextFormat,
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

        self.paint_island_shell(layout.left_stats_island, layout.left_stats_radius, palette)?;
        self.paint_island_shell(
            layout.left_weather_island,
            layout.left_weather_radius,
            palette,
        )?;
        self.paint_island_shell(layout.center_island, layout.center_radius, palette)?;
        self.paint_island_shell(
            layout.right_controls_island,
            layout.right_controls_radius,
            palette,
        )?;
        self.paint_island_shell(
            layout.right_settings_island,
            layout.right_settings_radius,
            palette,
        )?;

        // Left Stats capsule: clipped cross-fade between resting metrics and expanded System panel.
        let stats_rest_alpha = (1.0 - layout.left_stats_expand_progress * 2.8).clamp(0.0, 1.0);
        let stats_exp_alpha = ((layout.left_stats_expand_progress - 0.22) / 0.78).clamp(0.0, 1.0);
        if stats_rest_alpha > 0.02 {
            self.with_clipped_layer(
                layout.left_stats_island,
                layout.left_stats_radius,
                stats_rest_alpha,
                |this| this.paint_left_stats_capsule(state),
            )?;
        }
        if stats_exp_alpha > 0.02 {
            if let Some(ref sys) = layout.left_system_panel {
                self.with_clipped_layer(
                    layout.left_stats_island,
                    layout.left_stats_radius,
                    stats_exp_alpha,
                    |this| this.paint_left_system_panel(sys, state),
                )?;
            }
        }

        // Left Weather capsule: clipped cross-fade between resting temp and expanded Weather panel.
        let weather_rest_alpha = (1.0 - layout.left_weather_expand_progress * 2.8).clamp(0.0, 1.0);
        let weather_exp_alpha =
            ((layout.left_weather_expand_progress - 0.22) / 0.78).clamp(0.0, 1.0);
        if weather_rest_alpha > 0.02 {
            self.with_clipped_layer(
                layout.left_weather_island,
                layout.left_weather_radius,
                weather_rest_alpha,
                |this| this.paint_left_weather_capsule(state),
            )?;
        }
        if weather_exp_alpha > 0.02 {
            if let Some(ref wx) = layout.left_weather_panel {
                self.with_clipped_layer(
                    layout.left_weather_island,
                    layout.left_weather_radius,
                    weather_exp_alpha,
                    |this| this.paint_left_weather_panel(wx, state),
                )?;
            }
        }

        self.paint_center_apps_content(state)?;

        // Right Controls capsule: clipped cross-fade between resting quick strip and Control Center.
        let right_rest_alpha = (1.0 - layout.right_controls_expand_progress * 2.8).clamp(0.0, 1.0);
        let right_exp_alpha =
            ((layout.right_controls_expand_progress - 0.22) / 0.78).clamp(0.0, 1.0);
        if right_rest_alpha > 0.02 {
            self.with_clipped_layer(
                layout.right_controls_island,
                layout.right_controls_radius,
                right_rest_alpha,
                |this| this.paint_right_controls_capsule(state),
            )?;
        }
        if right_exp_alpha > 0.02 {
            if let Some(ref ctrl) = layout.right_controls_panel {
                self.with_clipped_layer(
                    layout.right_controls_island,
                    layout.right_controls_radius,
                    right_exp_alpha,
                    |this| this.paint_right_controls_panel(ctrl, state),
                )?;
            }
        }

        self.paint_right_settings_capsule(state)?;

        if let Some(ref preview) = layout.preview_card {
            if state.preview_opacity > 0.02 {
                self.paint_preview_card(preview, state)?;
            }
        } else if let Some(tooltip) = state.tooltip {
            self.paint_resting_tooltip(tooltip, state.palette, state.shape)?;
        }

        if state.idle_indicator_opacity > 0.01 {
            self.paint_idle_hide_indicator(state);
        }

        Ok(())
    }

    fn paint_idle_hide_indicator(&self, state: &DockRenderState<'_>) {
        let p = state.palette;
        let alpha = state.idle_indicator_opacity.clamp(0.0, 1.0);
        let rect = state.layout.idle_indicator_rect;
        let r = rect.height * 0.5;
        let hovered = state.hovered == DockHitTarget::IdleEdgeReveal;
        let fill = if hovered {
            p.text_primary.with_alpha(0.72 * alpha)
        } else if p.is_light {
            p.text_secondary.with_alpha(0.50 * alpha)
        } else {
            p.text_muted.with_alpha(0.62 * alpha)
        };
        let border = if hovered {
            p.accent.with_alpha(0.75 * alpha)
        } else {
            p.border.with_alpha(0.85 * alpha)
        };
        let rr = to_rounded_rect(rect, r);
        unsafe {
            self.surface.solid_brush.SetColor(&fill.to_d2d());
            self.surface
                .d2d_ctx
                .FillRoundedRectangle(&rr, &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&border.to_d2d());
            self.surface
                .d2d_ctx
                .DrawRoundedRectangle(&rr, &self.surface.solid_brush, 0.75, None);
        }
    }

    fn with_clipped_layer<F>(
        &mut self,
        bounds: RectF,
        radius: f32,
        opacity: f32,
        paint: F,
    ) -> windows::core::Result<()>
    where
        F: FnOnce(&mut Self) -> windows::core::Result<()>,
    {
        let r = radius
            .min(bounds.width * 0.5)
            .min(bounds.height * 0.5)
            .max(1.0);
        let clip_geom = unsafe {
            self.gpu
                .borrow()
                .d2d_factory
                .CreateRoundedRectangleGeometry(&to_rounded_rect(bounds, r))?
        };
        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: to_d2d_rect(bounds),
            geometricMask: ManuallyDrop::new(Some(clip_geom.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity.clamp(0.0, 1.0),
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            self.surface.d2d_ctx.PushLayer(&layer_params, None);
        }
        let res = paint(self);
        unsafe {
            self.surface.d2d_ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        res
    }

    fn paint_island_shell(
        &mut self,
        rect: RectF,
        radius: f32,
        palette: ThemePalette,
    ) -> windows::core::Result<()> {
        let grad = self.surface_gradient(rect, palette)?;
        let r = radius.min(rect.height * 0.5).max(1.0);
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

            // Specular top rim and optional bottom rim matching Top Pill material tokens.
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
            if palette.inner_bottom_rim.a > 0.001 {
                self.surface
                    .solid_brush
                    .SetColor(&palette.inner_bottom_rim.to_d2d());
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: rect.x + r,
                        y: rect.bottom() - 1.0,
                    },
                    D2D_POINT_2F {
                        x: rect.right() - r,
                        y: rect.bottom() - 1.0,
                    },
                    &self.surface.solid_brush,
                    1.0,
                    None,
                );
            }

            self.surface.solid_brush.SetColor(&palette.border.to_d2d());
            ctx.DrawRoundedRectangle(&rr, &self.surface.solid_brush, 1.0, None);
        }
        Ok(())
    }

    fn paint_left_stats_capsule(&self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let seg_r = ThemePalette::small_radius(state.shape);

        if state.hovered == DockHitTarget::LeftCpuRamHit
            || state.pressed == DockHitTarget::LeftCpuRamHit
        {
            let bg = if state.pressed == DockHitTarget::LeftCpuRamHit {
                p.pressed_bg
            } else {
                p.hover_bg
            };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.left_cpu_ram_hit, seg_r),
                    &self.surface.solid_brush,
                );
            }
        }

        let cpu_val = format!(
            "{}%",
            state.stats.cpu_usage_percent.round().clamp(0.0, 100.0) as u32
        );
        let ram_val = format!(
            "{}%",
            state.stats.memory_usage_percent.round().clamp(0.0, 100.0) as u32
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

        let caff_hovered = state.hovered == DockHitTarget::LeftCaffeineHit;
        let caff_pressed = state.pressed == DockHitTarget::LeftCaffeineHit;
        let caff_bg = if caff_pressed {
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
                    &to_rounded_rect(layout.caffeine_btn, seg_r),
                    &self.surface.solid_brush,
                );
            }
        }
        let caff_color = if state.caffeine.active {
            p.semantic_amber
        } else if caff_hovered {
            p.text_primary
        } else {
            p.text_secondary
        };
        self.draw_icon(
            LucideIcon::Coffee,
            layout.caffeine_btn.x + layout.caffeine_btn.width * 0.5,
            layout.caffeine_btn.y + layout.caffeine_btn.height * 0.5,
            13.5,
            caff_color,
        );

        Ok(())
    }

    fn paint_left_weather_capsule(&self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let seg_r = ThemePalette::small_radius(state.shape);

        if state.hovered == DockHitTarget::LeftWeatherHit
            || state.pressed == DockHitTarget::LeftWeatherHit
        {
            let bg = if state.pressed == DockHitTarget::LeftWeatherHit {
                p.pressed_bg
            } else {
                p.hover_bg
            };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.weather_rect, seg_r),
                    &self.surface.solid_brush,
                );
            }
        }

        let icon_cx = layout.weather_rect.x + 11.0;
        let icon_cy = layout.weather_rect.y + layout.weather_rect.height * 0.5;
        let weather_tone = if state.weather.is_offline || state.weather.temperature_c.is_none() {
            p.text_muted
        } else {
            match state.weather.icon_kind {
                WeatherIconKind::Sun => p.semantic_amber,
                WeatherIconKind::Cloud
                | WeatherIconKind::Rain
                | WeatherIconKind::Storm
                | WeatherIconKind::Snow
                | WeatherIconKind::Moon => p.semantic_ice,
            }
        };
        self.draw_icon(
            weather_lucide_icon(state.weather.icon_kind),
            icon_cx,
            icon_cy,
            13.5,
            weather_tone,
        );

        let temp_str = match state.weather.temperature_c {
            Some(c) => format!("{c}\u{00B0}"),
            None => String::from("--\u{00B0}"),
        };
        let temp_rect = RectF {
            x: layout.weather_rect.x + 21.0,
            y: layout.weather_rect.y,
            width: 30.0,
            height: layout.weather_rect.height,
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

        let dot_rect = RectF {
            x: temp_rect.right(),
            y: layout.weather_rect.y,
            width: 10.0,
            height: layout.weather_rect.height,
        };
        self.draw_plain_text("\u{00B7}", &self.formats.monogram, dot_rect, p.text_muted)?;

        let short_date = format_short_date(state.today);
        let date_rect = RectF {
            x: dot_rect.right(),
            y: layout.weather_rect.y,
            width: (layout.weather_rect.right() - dot_rect.right() - 2.0).max(40.0),
            height: layout.weather_rect.height,
        };
        self.draw_tabular_text(
            &short_date,
            &self.formats.weather_temp,
            date_rect,
            p.text_secondary,
        )?;

        Ok(())
    }

    fn paint_center_apps_content(&self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let slot_r = ThemePalette::control_radius(state.shape);
        let ctx = &self.surface.d2d_ctx;

        // Permanent WinSearch launcher button at the left edge of center_island.
        let search_hov = state.hovered == DockHitTarget::WinSearchButton;
        let search_prs = state.pressed == DockHitTarget::WinSearchButton;
        if state.search_open || search_hov || search_prs {
            let bg = if search_prs {
                p.pressed_bg
            } else if state.search_open {
                p.accent_soft
            } else {
                p.hover_bg
            };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.win_search_btn, slot_r),
                    &self.surface.solid_brush,
                );
            }
        }
        let search_icon_col = if state.search_open {
            p.accent
        } else if search_hov || search_prs {
            p.text_primary
        } else {
            p.text_secondary
        };
        self.draw_icon(
            LucideIcon::Search,
            layout.win_search_btn.x + layout.win_search_btn.width * 0.5,
            layout.win_search_btn.y + layout.win_search_btn.height * 0.5,
            14.5,
            search_icon_col,
        );
        self.draw_vertical_divider(
            layout.win_search_divider_x,
            layout.row_y,
            layout.row_height,
            p.divider,
        );

        if let Some(sep_x) = layout.separator_x {
            self.draw_vertical_divider(sep_x, layout.row_y, layout.row_height, p.divider_zone);
        }

        for (idx, slot_rect) in layout.app_slots.iter().enumerate() {
            let Some(app) = state.slots.get(idx) else {
                break;
            };
            let drag_offset_x = match state.pin_drag {
                Some((from_idx, _, offset_x)) if from_idx == idx => offset_x,
                _ => 0.0,
            };
            let is_dragged = state
                .pin_drag
                .is_some_and(|(from_idx, _, _)| from_idx == idx);
            let shifted_slot = RectF {
                x: slot_rect.x + drag_offset_x,
                y: slot_rect.y,
                width: slot_rect.width,
                height: slot_rect.height,
            };
            let is_hovered = !is_dragged && state.hovered == DockHitTarget::AppSlot(idx);
            let is_pressed = state.pressed == DockHitTarget::AppSlot(idx);
            let lift = if is_dragged {
                2.0
            } else if is_hovered {
                state.hover_lift * 2.5
            } else {
                0.0
            };
            let scale_bump = if is_pressed && !is_dragged {
                -1.0
            } else if is_hovered || is_dragged {
                if is_dragged {
                    1.0
                } else {
                    state.hover_lift * 1.5
                }
            } else {
                0.0
            };

            if is_hovered || is_pressed || is_dragged || app.is_focused {
                let bg = if is_dragged {
                    p.accent_soft
                } else if is_pressed {
                    p.pressed_bg
                } else if is_hovered {
                    p.hover_bg
                } else {
                    p.interactive_bg
                };
                unsafe {
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(shifted_slot, slot_r),
                        &self.surface.solid_brush,
                    );
                }
            }

            let draw_icon_size = (layout.icon_size + scale_bump * 2.0).max(14.0);
            let icon_rect = RectF {
                x: shifted_slot.x + (shifted_slot.width - draw_icon_size) * 0.5,
                y: shifted_slot.y + (shifted_slot.height - draw_icon_size) * 0.5 - lift,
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
                        if is_dragged { 0.85 } else { 1.0 },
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
            if app.is_running() && !is_dragged {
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

        // Crisp vertical insertion bar during pinned-app drag-reorder.
        if let Some((from_idx, target_idx, _)) = state.pin_drag {
            if from_idx != target_idx {
                if let Some(target_rect) = layout.app_slots.get(target_idx) {
                    let bar_x = if target_idx > from_idx {
                        target_rect.right() + 1.0
                    } else {
                        target_rect.x - 3.0
                    };
                    let bar = RectF {
                        x: bar_x,
                        y: layout.row_y + 7.0,
                        width: 2.0,
                        height: (layout.row_height - 14.0).max(12.0),
                    };
                    unsafe {
                        self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                        ctx.FillRoundedRectangle(
                            &to_rounded_rect(bar, 1.0),
                            &self.surface.solid_brush,
                        );
                    }
                }
            }
        }

        if let Some((x1, y1, x2, y2)) = layout.center_divider_line {
            if layout.center_expand_progress > 0.08 {
                let div_col = p
                    .divider
                    .with_alpha(layout.center_expand_progress.clamp(0.0, 1.0));
                unsafe {
                    self.surface.solid_brush.SetColor(&div_col.to_d2d());
                    ctx.DrawLine(
                        D2D_POINT_2F { x: x1, y: y1 },
                        D2D_POINT_2F { x: x2, y: y2 },
                        &self.surface.solid_brush,
                        1.0,
                        None,
                    );
                }
            }
        }
        Ok(())
    }

    fn paint_right_controls_capsule(
        &self,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let layout = state.layout;
        let p = state.palette;
        let r = ThemePalette::small_radius(state.shape);

        // Volume segment (icon + %).
        let vol_hov = state.hovered == DockHitTarget::RightVolumeHit;
        let vol_prs = state.pressed == DockHitTarget::RightVolumeHit;
        if vol_hov || vol_prs {
            let bg = if vol_prs { p.pressed_bg } else { p.hover_bg };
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
        } else {
            p.semantic_ice
        };
        self.draw_icon(
            volume_lucide_icon(state.volume_percent, state.volume_muted),
            layout.volume_btn.x + 10.0,
            layout.volume_btn.y + layout.volume_btn.height * 0.5,
            13.5,
            spk_color,
        );
        let vol_text = if state.volume_muted {
            String::from("Mute")
        } else {
            format!("{}%", state.volume_percent.min(100))
        };
        let vol_rect = RectF {
            x: layout.volume_btn.x + 20.0,
            y: layout.volume_btn.y,
            width: layout.volume_btn.width - 23.0,
            height: layout.volume_btn.height,
        };
        self.draw_tabular_text(
            &vol_text,
            &self.formats.volume_pct,
            vol_rect,
            if state.volume_muted {
                p.semantic_crimson
            } else {
                p.text_primary
            },
        )?;

        // Brightness segment (sun icon + %).
        let br_hov = state.hovered == DockHitTarget::RightBrightnessHit;
        let br_prs = state.pressed == DockHitTarget::RightBrightnessHit;
        if br_hov || br_prs {
            let bg = if br_prs { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.brightness_btn, r),
                    &self.surface.solid_brush,
                );
            }
        }
        let sun_color = if !state.brightness_supported {
            p.text_muted
        } else {
            p.semantic_amber
        };
        self.draw_icon(
            LucideIcon::Sun,
            layout.brightness_btn.x + 10.0,
            layout.brightness_btn.y + layout.brightness_btn.height * 0.5,
            13.5,
            sun_color,
        );
        let br_text = if state.brightness_supported {
            format!("{}%", state.brightness_percent.min(100))
        } else {
            String::from("--%")
        };
        let br_rect = RectF {
            x: layout.brightness_btn.x + 19.0,
            y: layout.brightness_btn.y,
            width: layout.brightness_btn.width - 22.0,
            height: layout.brightness_btn.height,
        };
        self.draw_tabular_text(
            &br_text,
            &self.formats.volume_pct,
            br_rect,
            if state.brightness_supported {
                p.text_primary
            } else {
                p.text_muted
            },
        )?;

        // Micro-hairline divider before connectivity indicators (12 DIP tall).
        self.draw_vertical_divider(
            layout.right_status_btn.x - 3.0,
            layout.row_y,
            layout.row_height,
            p.divider_zone,
        );

        // Compact Wi-Fi + Bluetooth status indicators (uniform calm monochrome).
        let st_hov = state.hovered == DockHitTarget::RightStatusHit;
        let st_prs = state.pressed == DockHitTarget::RightStatusHit;
        if st_hov || st_prs {
            let bg = if st_prs { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(layout.right_status_btn, r),
                    &self.surface.solid_brush,
                );
            }
        }
        let icon_cy = layout.right_status_btn.y + layout.right_status_btn.height * 0.5;
        let wifi_icon = if state.network.wifi_enabled {
            LucideIcon::Wifi
        } else {
            LucideIcon::WifiOff
        };
        let bt_icon = if state.network.bluetooth_enabled {
            LucideIcon::Bluetooth
        } else {
            LucideIcon::BluetoothOff
        };
        self.draw_icon(
            wifi_icon,
            layout.right_status_btn.x + 11.0,
            icon_cy,
            13.5,
            if state.network.wifi_enabled {
                p.semantic_ice
            } else {
                p.text_muted
            },
        );
        self.draw_icon(
            bt_icon,
            layout.right_status_btn.x + 28.0,
            icon_cy,
            13.5,
            if state.network.bluetooth_enabled {
                p.semantic_ice
            } else {
                p.text_muted
            },
        );

        Ok(())
    }

    fn paint_right_settings_capsule(
        &self,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let rest_alpha = (1.0 - state.layout.right_settings_expand_progress * 3.0).clamp(0.0, 1.0);
        if rest_alpha <= 0.02 {
            return Ok(());
        }
        let rect = state.layout.right_settings_island;
        let p = state.palette;
        let hov = state.hovered == DockHitTarget::OpenSettings;
        let prs = state.pressed == DockHitTarget::OpenSettings;

        if hov || prs {
            let bg = if prs { p.pressed_bg } else { p.hover_bg }.with_alpha(rest_alpha);
            let inner = RectF {
                x: rect.x + 3.0,
                y: rect.y + 3.0,
                width: (rect.width - 6.0).max(12.0),
                height: (rect.height - 6.0).max(12.0),
            };
            let inner_r = (state.layout.right_settings_radius - 3.0).max(4.0);
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                self.surface.d2d_ctx.FillRoundedRectangle(
                    &to_rounded_rect(inner, inner_r),
                    &self.surface.solid_brush,
                );
            }
        }

        let icon_color = if hov || prs {
            p.text_primary
        } else {
            p.text_secondary
        }
        .with_alpha(rest_alpha);
        let rest_cy = if state.layout.bar_position.unfolds_downward() {
            rect.y + state.layout.row_height * 0.5
        } else {
            rect.bottom() - state.layout.row_height * 0.5
        };
        self.draw_icon(
            LucideIcon::Settings,
            rect.x + rect.width * 0.5,
            rest_cy,
            15.0,
            icon_color,
        );
        Ok(())
    }

    fn draw_icon(&self, icon: LucideIcon, cx: f32, cy: f32, size: f32, color: Rgba) {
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

    fn paint_resting_tooltip(
        &self,
        tooltip: DockTooltipSpec,
        p: ThemePalette,
        shape: ShellShapeProfile,
    ) -> windows::core::Result<()> {
        let r = ThemePalette::control_radius(shape).min(8.0);
        let bg = p
            .surface_mid
            .with_alpha(if p.is_light { 0.96 } else { 0.94 });
        let rr = to_rounded_rect(tooltip.rect, r);
        unsafe {
            self.surface.solid_brush.SetColor(&bg.to_d2d());
            self.surface
                .d2d_ctx
                .FillRoundedRectangle(&rr, &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.border.to_d2d());
            self.surface
                .d2d_ctx
                .DrawRoundedRectangle(&rr, &self.surface.solid_brush, 1.0, None);
        }
        self.draw_plain_text(
            tooltip.text,
            &self.formats.tooltip,
            tooltip.rect,
            p.text_primary,
        )
    }

    fn paint_left_system_panel(
        &self,
        sys: &LeftSystemPanelLayout,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let p = state.palette;
        let ctx = &self.surface.d2d_ctx;
        let bounds = sys.bounds;
        let unfold_down = state.layout.bar_position.unfolds_downward();

        // Unified Header Bar: CPU icon + "System Monitor" | Weather switch pill + Collapse button.
        let hdr_cy = sys.header_title.y + sys.header_title.height * 0.5;
        self.draw_icon(LucideIcon::Cpu, bounds.x + 21.0, hdr_cy, 14.0, p.accent);
        self.draw_plain_text(
            "System Monitor",
            &self.formats.panel_title,
            sys.header_title,
            p.text_primary,
        )?;
        self.draw_flyout_action_button(
            sys.tab_weather_btn,
            "Weather",
            false,
            state.hovered == DockHitTarget::LeftTabWeather,
            state.pressed == DockHitTarget::LeftTabWeather,
            p,
        )?;
        self.draw_collapse_button(
            sys.collapse_btn,
            unfold_down,
            state.hovered == DockHitTarget::PanelCollapseButton,
            state.pressed == DockHitTarget::PanelCollapseButton,
            p,
        );
        self.draw_horizontal_divider(
            bounds.x + 14.0,
            bounds.right() - 14.0,
            sys.header_title.bottom() + 5.0,
            p.divider,
        );

        // 2 side-by-side recessed stat cards (CPU & Memory).
        let cpu_pct = state.stats.cpu_usage_percent.clamp(0.0, 100.0);
        let ram_pct = state.stats.memory_usage_percent.clamp(0.0, 100.0);
        let used_gb = state.stats.memory_used_mb as f32 / 1024.0;
        let total_gb = (state.stats.memory_total_mb as f32 / 1024.0).max(0.1);

        for (card, bar, is_cpu) in [
            (sys.cpu_card, sys.cpu_bar, true),
            (sys.ram_card, sys.ram_bar, false),
        ] {
            let rr = to_rounded_rect(card, 10.0);
            unsafe {
                self.surface.solid_brush.SetColor(&p.card_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr, &self.surface.solid_brush);
                self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                ctx.DrawRoundedRectangle(&rr, &self.surface.solid_brush, 1.0, None);
            }
            let top_y = card.y + 8.0;
            let pct = if is_cpu { cpu_pct } else { ram_pct };
            let fill_col = p.load_fill(pct);
            if is_cpu {
                self.draw_icon(LucideIcon::Cpu, card.x + 16.0, top_y + 6.0, 13.0, fill_col);
                self.draw_plain_text(
                    "CPU",
                    &self.formats.metric_label,
                    RectF {
                        x: card.x + 26.0,
                        y: top_y - 1.0,
                        width: 48.0,
                        height: 14.0,
                    },
                    p.text_secondary,
                )?;
                self.draw_tabular_text(
                    "Load",
                    &self.formats.small_label,
                    RectF {
                        x: card.right() - 56.0,
                        y: top_y - 1.0,
                        width: 46.0,
                        height: 14.0,
                    },
                    p.text_muted,
                )?;
            } else {
                self.draw_icon(
                    LucideIcon::MemoryStick,
                    card.x + 16.0,
                    top_y + 6.0,
                    13.0,
                    fill_col,
                );
                self.draw_plain_text(
                    "Memory",
                    &self.formats.metric_label,
                    RectF {
                        x: card.x + 26.0,
                        y: top_y - 1.0,
                        width: 56.0,
                        height: 14.0,
                    },
                    p.text_secondary,
                )?;
                let gb_str = format!("{used_gb:.1}/{total_gb:.0}G");
                self.draw_tabular_text(
                    &gb_str,
                    &self.formats.small_label,
                    RectF {
                        x: card.right() - 72.0,
                        y: top_y - 1.0,
                        width: 62.0,
                        height: 14.0,
                    },
                    p.text_secondary,
                )?;
            }

            let val_str = format!("{:.0}%", pct.round());
            self.draw_tabular_text(
                &val_str,
                &self.formats.stat_hero,
                RectF {
                    x: card.x + 10.0,
                    y: card.y + 23.0,
                    width: card.width - 20.0,
                    height: 22.0,
                },
                p.text_primary,
            )?;
            self.draw_progress_bar(bar, pct / 100.0, p.well_bg, fill_col);
        }

        self.draw_horizontal_divider(
            bounds.x + 14.0,
            bounds.right() - 14.0,
            sys.proc_header.y - 5.0,
            p.divider,
        );

        // Top Processes header opposite compact Task Manager launch pill.
        self.draw_plain_text(
            "TOP PROCESSES",
            &self.formats.section_caps,
            sys.proc_header,
            p.text_muted,
        )?;
        let tm_hov = state.hovered == DockHitTarget::LeftSystemTaskManagerButton;
        let tm_prs = state.pressed == DockHitTarget::LeftSystemTaskManagerButton;
        let tm_bg = if tm_prs {
            p.pressed_bg
        } else if tm_hov {
            p.hover_bg
        } else {
            p.interactive_bg
        };
        let tm_border = if tm_hov || tm_prs {
            p.accent_border
        } else {
            p.card_border
        };
        let tm_fg = if tm_hov || tm_prs {
            p.text_primary
        } else {
            p.text_secondary
        };
        let tm_rr = to_rounded_rect(sys.task_manager_btn, 6.0);
        unsafe {
            self.surface.solid_brush.SetColor(&tm_bg.to_d2d());
            ctx.FillRoundedRectangle(&tm_rr, &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&tm_border.to_d2d());
            ctx.DrawRoundedRectangle(&tm_rr, &self.surface.solid_brush, 0.75, None);
        }
        self.draw_plain_text(
            "Task Manager",
            &self.formats.metric_label,
            RectF {
                x: sys.task_manager_btn.x + 7.0,
                y: sys.task_manager_btn.y,
                width: (sys.task_manager_btn.width - 21.0).max(40.0),
                height: sys.task_manager_btn.height,
            },
            tm_fg,
        )?;
        self.draw_icon(
            LucideIcon::ExternalLink,
            sys.task_manager_btn.right() - 9.0,
            sys.task_manager_btn.y + sys.task_manager_btn.height * 0.5,
            10.5,
            if tm_hov || tm_prs {
                p.accent
            } else {
                p.text_muted
            },
        );

        if state.stats.top_processes.is_empty() {
            if let Some(first_row) = sys.proc_rows.first() {
                self.draw_plain_text(
                    "Sampling active processes...",
                    &self.formats.metric_label,
                    *first_row,
                    p.text_muted,
                )?;
            }
        } else {
            for (idx, (row_rect, proc_item)) in sys
                .proc_rows
                .iter()
                .zip(state.stats.top_processes.iter())
                .enumerate()
            {
                if idx % 2 == 1 {
                    unsafe {
                        self.surface.solid_brush.SetColor(&p.card_bg.to_d2d());
                        ctx.FillRoundedRectangle(
                            &to_rounded_rect(*row_rect, 5.0),
                            &self.surface.solid_brush,
                        );
                    }
                }
                let name_rect = RectF {
                    x: row_rect.x + 4.0,
                    y: row_rect.y,
                    width: (row_rect.width - 110.0).max(60.0),
                    height: row_rect.height,
                };
                let cpu_col_rect = RectF {
                    x: row_rect.right() - 102.0,
                    y: row_rect.y,
                    width: 42.0,
                    height: row_rect.height,
                };
                let mem_col_rect = RectF {
                    x: row_rect.right() - 56.0,
                    y: row_rect.y,
                    width: 54.0,
                    height: row_rect.height,
                };
                self.draw_plain_text(
                    &proc_item.name,
                    &self.formats.preview_title,
                    name_rect,
                    p.text_body,
                )?;
                let cpu_s = format!("{:.1}%", proc_item.cpu_percent);
                let mem_s = format!("{} MB", proc_item.memory_mb);
                self.draw_tabular_text(
                    &cpu_s,
                    &self.formats.status_trailing,
                    cpu_col_rect,
                    p.text_secondary,
                )?;
                self.draw_tabular_text(
                    &mem_s,
                    &self.formats.status_trailing,
                    mem_col_rect,
                    p.text_primary,
                )?;
            }
        }

        // Hairline footer: Mic chip + Cam chip + Keep Awake button with coffee icon.
        self.draw_horizontal_divider(
            bounds.x + 14.0,
            bounds.right() - 14.0,
            sys.caffeine_btn.y - 6.0,
            p.divider,
        );

        let (mic_label, mic_bg, mic_fg) = if state.privacy.mic_active {
            if state.privacy.mic_muted {
                ("Muted", p.semantic_crimson_soft, p.semantic_crimson)
            } else {
                ("Active", p.semantic_amber_soft, p.semantic_amber)
            }
        } else {
            ("Mic Idle", p.card_bg, p.text_secondary)
        };
        unsafe {
            self.surface.solid_brush.SetColor(&mic_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(sys.mic_chip, 7.0),
                &self.surface.solid_brush,
            );
        }
        self.draw_icon(
            if state.privacy.mic_muted {
                LucideIcon::MicOff
            } else {
                LucideIcon::Mic
            },
            sys.mic_chip.x + 12.0,
            sys.mic_chip.y + sys.mic_chip.height * 0.5,
            12.5,
            mic_fg,
        );
        self.draw_plain_text(
            mic_label,
            &self.formats.metric_label,
            RectF {
                x: sys.mic_chip.x + 22.0,
                y: sys.mic_chip.y,
                width: sys.mic_chip.width - 26.0,
                height: sys.mic_chip.height,
            },
            mic_fg,
        )?;

        let (cam_label, cam_bg, cam_fg) = if state.privacy.camera_active {
            ("Active", p.semantic_emerald_soft, p.semantic_emerald)
        } else {
            ("Cam Idle", p.card_bg, p.text_secondary)
        };
        unsafe {
            self.surface.solid_brush.SetColor(&cam_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(sys.cam_chip, 7.0),
                &self.surface.solid_brush,
            );
        }
        self.draw_icon(
            LucideIcon::Camera,
            sys.cam_chip.x + 12.0,
            sys.cam_chip.y + sys.cam_chip.height * 0.5,
            12.5,
            cam_fg,
        );
        self.draw_plain_text(
            cam_label,
            &self.formats.metric_label,
            RectF {
                x: sys.cam_chip.x + 22.0,
                y: sys.cam_chip.y,
                width: sys.cam_chip.width - 26.0,
                height: sys.cam_chip.height,
            },
            cam_fg,
        )?;

        // Keep Awake button with coffee icon.
        let caff_hov = state.hovered == DockHitTarget::LeftSystemCaffeineButton;
        let caff_prs = state.pressed == DockHitTarget::LeftSystemCaffeineButton;
        let caff_bg = if state.caffeine.active {
            p.accent_soft
        } else if caff_prs {
            p.pressed_bg
        } else if caff_hov {
            p.hover_bg
        } else {
            p.interactive_bg
        };
        let caff_border = if state.caffeine.active {
            p.accent_border
        } else {
            p.card_border
        };
        let caff_fg = if state.caffeine.active {
            p.accent
        } else {
            p.text_primary
        };
        unsafe {
            self.surface.solid_brush.SetColor(&caff_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(sys.caffeine_btn, 7.0),
                &self.surface.solid_brush,
            );
            self.surface.solid_brush.SetColor(&caff_border.to_d2d());
            ctx.DrawRoundedRectangle(
                &to_rounded_rect(sys.caffeine_btn, 7.0),
                &self.surface.solid_brush,
                1.0,
                None,
            );
        }
        self.draw_icon(
            LucideIcon::Coffee,
            sys.caffeine_btn.x + 14.0,
            sys.caffeine_btn.y + sys.caffeine_btn.height * 0.5,
            13.0,
            caff_fg,
        );
        self.draw_plain_text(
            if state.caffeine.active {
                "Awake On"
            } else {
                "Awake"
            },
            &self.formats.metric_label,
            RectF {
                x: sys.caffeine_btn.x + 25.0,
                y: sys.caffeine_btn.y,
                width: sys.caffeine_btn.width - 28.0,
                height: sys.caffeine_btn.height,
            },
            caff_fg,
        )?;
        Ok(())
    }

    fn paint_left_weather_panel(
        &self,
        wx: &LeftWeatherPanelLayout,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let p = state.palette;
        let ctx = &self.surface.d2d_ctx;
        let unfold_down = state.layout.bar_position.unfolds_downward();

        // Unified Header Bar: map-pin + city | System pill + Refresh icon + Collapse button.
        let hdr_cy = wx.header_city.y + wx.header_city.height * 0.5;
        self.draw_icon(
            LucideIcon::MapPin,
            wx.bounds.x + 21.0,
            hdr_cy,
            14.0,
            p.accent,
        );
        let city_text = if state.weather.city.is_empty() {
            if state.weather.is_offline {
                "Weather Offline"
            } else {
                "Locating..."
            }
        } else {
            state.weather.city.as_str()
        };
        self.draw_plain_text(
            city_text,
            &self.formats.panel_title,
            wx.header_city,
            p.text_primary,
        )?;
        self.draw_flyout_action_button(
            wx.tab_system_btn,
            "System",
            false,
            state.hovered == DockHitTarget::LeftTabSystem,
            state.pressed == DockHitTarget::LeftTabSystem,
            p,
        )?;

        // Refresh icon button.
        let ref_hov = state.hovered == DockHitTarget::LeftWeatherRefreshButton;
        let ref_prs = state.pressed == DockHitTarget::LeftWeatherRefreshButton;
        if ref_hov || ref_prs {
            let bg = if ref_prs { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                ctx.FillRoundedRectangle(
                    &to_rounded_rect(wx.refresh_btn, 7.0),
                    &self.surface.solid_brush,
                );
            }
        }
        self.draw_icon(
            LucideIcon::RefreshCw,
            wx.refresh_btn.x + wx.refresh_btn.width * 0.5,
            wx.refresh_btn.y + wx.refresh_btn.height * 0.5,
            13.0,
            if ref_hov {
                p.text_primary
            } else {
                p.text_secondary
            },
        );

        self.draw_collapse_button(
            wx.collapse_btn,
            unfold_down,
            state.hovered == DockHitTarget::PanelCollapseButton,
            state.pressed == DockHitTarget::PanelCollapseButton,
            p,
        );
        self.draw_horizontal_divider(
            wx.bounds.x + 14.0,
            wx.bounds.right() - 14.0,
            wx.header_city.bottom() + 6.0,
            p.divider,
        );

        // Hero temperature + condition on left, recessed weather vector icon on right.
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
        let temp_str = match state.weather.temperature_c {
            Some(c) => format!("{c}\u{00B0}C"),
            None => String::from("--\u{00B0}C"),
        };
        self.draw_tabular_text(
            &temp_str,
            &self.formats.weather_hero,
            wx.temp_rect,
            p.text_primary,
        )?;

        let cond_text = if state.weather.condition_label.is_empty() {
            if state.weather.is_offline {
                "Offline"
            } else {
                "Updating forecast..."
            }
        } else {
            state.weather.condition_label.as_str()
        };
        self.draw_plain_text(
            cond_text,
            &self.formats.preview_title,
            wx.condition_rect,
            p.text_secondary,
        )?;

        let icon_rr = to_rounded_rect(wx.icon_rect, 10.0);
        unsafe {
            self.surface.solid_brush.SetColor(&p.card_bg.to_d2d());
            ctx.FillRoundedRectangle(&icon_rr, &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&icon_rr, &self.surface.solid_brush, 1.0, None);
        }
        self.draw_icon(
            weather_lucide_icon(state.weather.icon_kind),
            wx.icon_rect.x + wx.icon_rect.width * 0.5,
            wx.icon_rect.y + wx.icon_rect.height * 0.5,
            22.0,
            wx_tone,
        );

        // Compact weather metadata line (no redundant nested boxes).
        let phase_text = if state.weather.is_day {
            "Daytime"
        } else {
            "Nighttime"
        };
        let source_detail = if state.weather.is_offline {
            format!("{phase_text}  \u{00B7}  Offline cache")
        } else if let Some(code) = state.weather.weather_code {
            format!("{phase_text}  \u{00B7}  Open-Meteo WMO {code}")
        } else {
            format!("{phase_text}  \u{00B7}  Open-Meteo Live")
        };
        self.draw_plain_text(
            &source_detail,
            &self.formats.metric_label,
            wx.detail_rect,
            p.text_muted,
        )?;

        // 1px hairline divider separating Weather Compact Hero from Interactive Mini Calendar.
        self.draw_horizontal_divider(
            wx.bounds.x + 14.0,
            wx.bounds.right() - 14.0,
            wx.calendar_divider_y,
            p.divider,
        );

        // Today full date header (e.g. "Sunday, 27 December 2026").
        let full_today = format_full_date(state.today);
        self.draw_plain_text(
            &full_today,
            &self.formats.panel_title,
            wx.calendar_today_header,
            p.text_primary,
        )?;

        // Month navigation row: "December 2026" on left, optional [Today] + [<] [>] on right.
        let month_label = format_month_year(state.calendar_view_year, state.calendar_view_month);
        self.draw_plain_text(
            &month_label,
            &self.formats.preview_title,
            wx.calendar_month_label,
            p.text_secondary,
        )?;

        if let Some(today_btn) = wx.calendar_today_btn {
            self.draw_flyout_action_button(
                today_btn,
                "Today",
                false,
                state.hovered == DockHitTarget::CalendarToday,
                state.pressed == DockHitTarget::CalendarToday,
                p,
            )?;
        }

        for (btn_rect, target, icon) in [
            (
                wx.calendar_prev_btn,
                DockHitTarget::CalendarPrevMonth,
                LucideIcon::ChevronLeft,
            ),
            (
                wx.calendar_next_btn,
                DockHitTarget::CalendarNextMonth,
                LucideIcon::ChevronRight,
            ),
        ] {
            let hov = state.hovered == target;
            let prs = state.pressed == target;
            if hov || prs {
                let bg = if prs { p.pressed_bg } else { p.hover_bg };
                unsafe {
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(btn_rect, 7.0),
                        &self.surface.solid_brush,
                    );
                }
            }
            self.draw_icon(
                icon,
                btn_rect.x + btn_rect.width * 0.5,
                btn_rect.y + btn_rect.height * 0.5,
                13.5,
                if hov || prs {
                    p.text_primary
                } else {
                    p.text_secondary
                },
            );
        }

        // Weekday header row ("Mo Tu We Th Fr Sa Su").
        for (wd_rect, label) in wx
            .calendar_weekday_rects
            .iter()
            .zip(CALENDAR_WEEKDAY_SHORT.iter())
        {
            self.draw_plain_text(label, &self.formats.monogram, *wd_rect, p.text_muted)?;
        }

        // 7 x 6 Gregorian month grid with solid accent pill on today and subtle hover feedback.
        let cells = build_month_grid(state.calendar_view_year, state.calendar_view_month);
        for (idx, (cell_rect, cell)) in wx.calendar_day_rects.iter().zip(cells.iter()).enumerate() {
            let is_today = cell.year == state.today.year
                && cell.month == state.today.month
                && cell.day == state.today.day;
            let is_hov = state.hovered == DockHitTarget::CalendarDay(idx);

            let pill_rect = RectF {
                x: cell_rect.x + (cell_rect.width - 26.0).max(0.0) * 0.5,
                y: cell_rect.y + (cell_rect.height - 22.0).max(0.0) * 0.5,
                width: cell_rect.width.min(26.0),
                height: cell_rect.height.min(22.0),
            };
            if is_today {
                unsafe {
                    self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(pill_rect, 7.0),
                        &self.surface.solid_brush,
                    );
                }
            } else if is_hov {
                unsafe {
                    self.surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(pill_rect, 7.0),
                        &self.surface.solid_brush,
                    );
                }
            }

            let fg = if is_today {
                p.text_on_accent
            } else if cell.in_current_month {
                p.text_primary
            } else {
                p.text_muted.with_alpha(0.55)
            };
            let day_s = cell.day.to_string();
            self.draw_tabular_text(&day_s, &self.formats.monogram, *cell_rect, fg)?;
        }
        Ok(())
    }

    fn paint_right_controls_panel(
        &self,
        ctrl: &RightControlsPanelLayout,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let p = state.palette;
        let ctx = &self.surface.d2d_ctx;
        let unfold_down = state.layout.bar_position.unfolds_downward();

        if ctrl.subview != ControlCenterSubView::Main {
            return self.paint_right_controls_subview(ctrl, state);
        }

        // Unified Header Bar: icon + "Control Center" | Mic Mute pill + Settings gear + Collapse.
        let hdr_cy = ctrl.header_title.y + ctrl.header_title.height * 0.5;
        self.draw_icon(
            LucideIcon::SlidersHorizontal,
            ctrl.bounds.x + 21.0,
            hdr_cy,
            14.0,
            p.text_secondary,
        );
        self.draw_plain_text(
            "Control Center",
            &self.formats.panel_title,
            ctrl.header_title,
            p.text_primary,
        )?;

        // Mic Mute pill in header with crisp vector icon.
        let mic_muted = state.mic.available && state.mic.muted;
        let mic_hov = state.hovered == DockHitTarget::CcMicToggle;
        let mic_bg = if mic_muted {
            p.semantic_crimson_soft
        } else if mic_hov {
            p.hover_bg
        } else {
            p.interactive_bg
        };
        let mic_fg = if !state.mic.available {
            p.text_muted
        } else if mic_muted {
            p.semantic_crimson
        } else {
            p.text_body
        };
        unsafe {
            self.surface.solid_brush.SetColor(&mic_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(ctrl.mic_toggle, 7.0),
                &self.surface.solid_brush,
            );
        }
        self.draw_icon(
            if mic_muted {
                LucideIcon::MicOff
            } else {
                LucideIcon::Mic
            },
            ctrl.mic_toggle.x + 12.0,
            ctrl.mic_toggle.y + ctrl.mic_toggle.height * 0.5,
            13.0,
            mic_fg,
        );
        self.draw_plain_text(
            if mic_muted { "Muted" } else { "Mic" },
            &self.formats.metric_label,
            RectF {
                x: ctrl.mic_toggle.x + 22.0,
                y: ctrl.mic_toggle.y,
                width: ctrl.mic_toggle.width - 25.0,
                height: ctrl.mic_toggle.height,
            },
            mic_fg,
        )?;

        // Settings gear button.
        let set_hov = state.hovered == DockHitTarget::CcSettingsButton;
        let set_prs = state.pressed == DockHitTarget::CcSettingsButton;
        if set_hov || set_prs {
            let bg = if set_prs { p.pressed_bg } else { p.hover_bg };
            unsafe {
                self.surface.solid_brush.SetColor(&bg.to_d2d());
                ctx.FillRoundedRectangle(
                    &to_rounded_rect(ctrl.settings_btn, 7.0),
                    &self.surface.solid_brush,
                );
            }
        }
        self.draw_icon(
            LucideIcon::Settings,
            ctrl.settings_btn.x + ctrl.settings_btn.width * 0.5,
            ctrl.settings_btn.y + ctrl.settings_btn.height * 0.5,
            14.0,
            if set_hov {
                p.text_primary
            } else {
                p.text_secondary
            },
        );

        self.draw_collapse_button(
            ctrl.collapse_btn,
            unfold_down,
            state.hovered == DockHitTarget::PanelCollapseButton,
            state.pressed == DockHitTarget::PanelCollapseButton,
            p,
        );
        self.draw_horizontal_divider(
            ctrl.bounds.x + 14.0,
            ctrl.bounds.right() - 14.0,
            ctrl.header_title.bottom() + 5.0,
            p.divider,
        );

        // Row 1: Two spacious Quick Setting Tiles (Wi-Fi + Bluetooth).
        let wifi_sub = if state.network.wifi_connected && !state.network.network_label.is_empty() {
            state.network.network_label.as_str()
        } else if state.network.wifi_enabled {
            "On"
        } else {
            "Off"
        };
        self.draw_quick_setting_tile(
            ctrl.wifi_toggle,
            ctrl.wifi_expand,
            "Wi-Fi",
            wifi_sub,
            true,
            state.network.wifi_enabled,
            state.hovered == DockHitTarget::CcWifiToggle,
            state.hovered == DockHitTarget::CcWifiExpand,
            p,
        )?;

        let bt_sub = if state.network.bluetooth_enabled {
            "On"
        } else {
            "Off"
        };
        self.draw_quick_setting_tile(
            ctrl.bt_toggle,
            ctrl.bt_expand,
            "Bluetooth",
            bt_sub,
            false,
            state.network.bluetooth_enabled,
            state.hovered == DockHitTarget::CcBtToggle,
            state.hovered == DockHitTarget::CcBtExpand,
            p,
        )?;

        // Row 2: Master Volume slider.
        let mute_hov = state.hovered == DockHitTarget::RightControlsMuteButton;
        let mute_prs = state.pressed == DockHitTarget::RightControlsMuteButton;
        let vol_muted_or_zero = state.volume_muted || state.volume_percent == 0;
        let mute_bg = if vol_muted_or_zero {
            p.semantic_crimson_soft
        } else if mute_prs {
            p.pressed_bg
        } else if mute_hov {
            p.semantic_ice
                .with_alpha(if p.is_light { 0.20 } else { 0.24 })
        } else {
            p.semantic_ice_soft
        };
        unsafe {
            self.surface.solid_brush.SetColor(&mute_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(ctrl.vol_mute_btn, 7.0),
                &self.surface.solid_brush,
            );
        }
        self.draw_icon(
            volume_lucide_icon(state.volume_percent, state.volume_muted),
            ctrl.vol_mute_btn.x + ctrl.vol_mute_btn.width * 0.5,
            ctrl.vol_mute_btn.y + ctrl.vol_mute_btn.height * 0.5,
            14.0,
            if vol_muted_or_zero {
                p.semantic_crimson
            } else {
                p.semantic_ice
            },
        );
        self.draw_plain_text(
            "Volume",
            &self.formats.preview_title,
            ctrl.vol_label,
            p.text_primary,
        )?;

        // Clickable active audio output chip aligned cleanly between "Volume" and "%".
        let active_out = state
            .audio_outputs
            .iter()
            .find(|d| d.is_default)
            .or_else(|| state.audio_outputs.first());
        let out_kind = active_out
            .map(|d| d.kind)
            .unwrap_or(AudioOutputKind::Speakers);
        let out_label = active_out
            .map(|d| format_audio_output_label(&d.name))
            .unwrap_or_else(|| String::from("System Output"));
        let out_hov = state.hovered == DockHitTarget::CcAudioOutputChip;
        let out_prs = state.pressed == DockHitTarget::CcAudioOutputChip;
        let out_bg = if out_prs {
            p.pressed_bg
        } else if out_hov {
            p.hover_bg
        } else {
            p.card_bg
        };
        let out_border = if out_hov || out_prs {
            p.accent_border
        } else {
            p.card_border
        };
        unsafe {
            self.surface.solid_brush.SetColor(&out_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(ctrl.vol_output_chip, 6.0),
                &self.surface.solid_brush,
            );
            self.surface.solid_brush.SetColor(&out_border.to_d2d());
            ctx.DrawRoundedRectangle(
                &to_rounded_rect(ctrl.vol_output_chip, 6.0),
                &self.surface.solid_brush,
                0.75,
                None,
            );
        }
        let out_cy = ctrl.vol_output_chip.y + ctrl.vol_output_chip.height * 0.5;
        let out_badge = RectF {
            x: ctrl.vol_output_chip.x + 3.0,
            y: out_cy - 7.5,
            width: 15.0,
            height: 15.0,
        };
        let out_has_dev = active_out.is_some();
        let out_badge_bg = if out_has_dev {
            p.semantic_ice_soft
        } else {
            p.interactive_bg
        };
        unsafe {
            self.surface.solid_brush.SetColor(&out_badge_bg.to_d2d());
            ctx.FillRoundedRectangle(&to_rounded_rect(out_badge, 4.5), &self.surface.solid_brush);
        }
        self.draw_icon(
            audio_output_lucide_icon(out_kind),
            out_badge.x + out_badge.width * 0.5,
            out_cy,
            10.5,
            if out_has_dev {
                p.semantic_ice
            } else {
                p.text_muted
            },
        );
        self.draw_plain_text(
            &out_label,
            &self.formats.metric_label,
            RectF {
                x: ctrl.vol_output_chip.x + 21.0,
                y: ctrl.vol_output_chip.y,
                width: (ctrl.vol_output_chip.width - 35.0).max(24.0),
                height: ctrl.vol_output_chip.height,
            },
            if out_hov || out_prs {
                p.text_primary
            } else {
                p.text_secondary
            },
        )?;
        self.draw_icon(
            LucideIcon::ChevronRight,
            ctrl.vol_output_chip.right() - 8.0,
            out_cy,
            10.5,
            if out_hov || out_prs {
                p.text_primary
            } else {
                p.text_muted
            },
        );

        let vol_str = if state.volume_muted {
            String::from("Muted")
        } else {
            format!("{}%", state.volume_percent.min(100))
        };
        self.draw_tabular_text(
            &vol_str,
            &self.formats.volume_pct,
            ctrl.vol_value,
            if state.volume_muted {
                p.semantic_crimson
            } else {
                p.text_primary
            },
        )?;
        let vol_ratio = (state.volume_percent.min(100) as f32) / 100.0;
        self.draw_slider(
            ctrl.vol_slider_track,
            vol_ratio,
            p.slider_track_bg,
            if state.volume_muted {
                p.text_muted.with_alpha(0.50)
            } else {
                p.slider_fill
            },
            if state.volume_muted {
                p.text_muted.with_alpha(0.75)
            } else {
                p.text_primary
            },
            p.border,
            state.hovered == DockHitTarget::RightControlsVolumeSlider
                || state.pressed == DockHitTarget::RightControlsVolumeSlider,
        );

        // Row 3: Display Brightness slider (aligned with Volume icon & track).
        let bright_badge_bg = if state.brightness_supported {
            p.semantic_amber_soft
        } else {
            p.card_bg
        };
        unsafe {
            self.surface.solid_brush.SetColor(&bright_badge_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(ctrl.bright_icon_rect, 7.0),
                &self.surface.solid_brush,
            );
        }
        self.draw_icon(
            LucideIcon::Sun,
            ctrl.bright_icon_rect.x + ctrl.bright_icon_rect.width * 0.5,
            ctrl.bright_icon_rect.y + ctrl.bright_icon_rect.height * 0.5,
            14.0,
            if state.brightness_supported {
                p.semantic_amber
            } else {
                p.text_muted
            },
        );
        self.draw_plain_text(
            "Brightness",
            &self.formats.preview_title,
            ctrl.bright_label,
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
            ctrl.bright_value,
            if state.brightness_supported {
                p.text_primary
            } else {
                p.text_muted
            },
        )?;
        let bright_ratio = if state.brightness_supported {
            (state.brightness_percent.min(100) as f32) / 100.0
        } else {
            0.0
        };
        self.draw_slider(
            ctrl.bright_slider_track,
            bright_ratio,
            p.slider_track_bg,
            if state.brightness_supported {
                p.brightness_fill
            } else {
                p.text_muted
            },
            if state.brightness_supported {
                p.text_primary
            } else {
                p.text_muted
            },
            p.border,
            state.brightness_supported
                && (state.hovered == DockHitTarget::RightControlsBrightnessSlider
                    || state.pressed == DockHitTarget::RightControlsBrightnessSlider),
        );

        // Row 4: Per-App Audio Mixer (strictly locked 4-column grid).
        self.draw_horizontal_divider(
            ctrl.bounds.x + 14.0,
            ctrl.bounds.right() - 14.0,
            ctrl.mixer_header.y - 6.0,
            p.divider,
        );
        self.draw_plain_text(
            "APP MIXER",
            &self.formats.section_caps,
            ctrl.mixer_header,
            p.text_muted,
        )?;
        if state.audio_sessions.is_empty() {
            let empty_rect = RectF {
                x: ctrl.mixer_header.x,
                y: ctrl.mixer_header.bottom() + 4.0,
                width: ctrl.mixer_header.width,
                height: 26.0,
            };
            self.draw_plain_text(
                "No active audio apps",
                &self.formats.metric_label,
                empty_rect,
                p.text_muted,
            )?;
        } else {
            for (row_idx, row_lay) in ctrl.mixer_rows.iter().enumerate() {
                let Some(sess) = state.audio_sessions.get(state.mixer_scroll + row_idx) else {
                    break;
                };
                let m_bg = if sess.is_muted {
                    p.semantic_crimson_soft
                } else if state.hovered == DockHitTarget::CcAppMute(row_idx) {
                    p.hover_bg
                } else {
                    p.card_bg
                };
                unsafe {
                    self.surface.solid_brush.SetColor(&m_bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(row_lay.mute_btn, 6.0),
                        &self.surface.solid_brush,
                    );
                }
                self.draw_icon(
                    volume_lucide_icon(sess.volume_percent, sess.is_muted),
                    row_lay.mute_btn.x + row_lay.mute_btn.width * 0.5,
                    row_lay.mute_btn.y + row_lay.mute_btn.height * 0.5,
                    13.0,
                    if sess.is_muted {
                        p.semantic_crimson
                    } else {
                        p.text_secondary
                    },
                );
                self.draw_plain_text(
                    &sess.name,
                    &self.formats.preview_title,
                    row_lay.name_rect,
                    if sess.is_muted {
                        p.text_secondary
                    } else {
                        p.text_body
                    },
                )?;
                // Keep real volume position when muted, dimmed so columns stay aligned and honest.
                let app_ratio = (sess.volume_percent.min(100) as f32) / 100.0;
                self.draw_slider(
                    row_lay.slider_track,
                    app_ratio,
                    p.slider_track_bg,
                    if sess.is_muted {
                        p.text_muted.with_alpha(0.45)
                    } else {
                        p.slider_fill
                    },
                    if sess.is_muted {
                        p.text_muted.with_alpha(0.75)
                    } else {
                        p.text_primary
                    },
                    p.border,
                    state.hovered == DockHitTarget::CcAppSlider(row_idx)
                        || state.pressed == DockHitTarget::CcAppSlider(row_idx),
                );
                let pct_str = format!("{}%", sess.volume_percent.min(100));
                self.draw_tabular_text(
                    &pct_str,
                    &self.formats.status_trailing,
                    row_lay.pct_rect,
                    if sess.is_muted {
                        p.text_muted
                    } else {
                        p.text_secondary
                    },
                )?;
            }
        }

        // Row 5: Semantic Power Menu with crisp vector icons (or inline confirm).
        let p_div_y = if ctrl.power_lock.width > 0.0 {
            ctrl.power_lock.y - 6.0
        } else {
            ctrl.power_confirm_yes.y - 6.0
        };
        self.draw_horizontal_divider(
            ctrl.bounds.x + 14.0,
            ctrl.bounds.right() - 14.0,
            p_div_y,
            p.divider,
        );
        if state.power_confirm == PendingPowerConfirm::None {
            self.draw_semantic_power_btn(
                ctrl.power_lock,
                "Lock",
                PowerGlyphKind::Lock,
                p.semantic_ice,
                p.semantic_ice_soft,
                state.hovered == DockHitTarget::CcPowerLock,
                p,
            )?;
            self.draw_semantic_power_btn(
                ctrl.power_sleep,
                "Sleep",
                PowerGlyphKind::Sleep,
                p.semantic_violet,
                p.semantic_violet_soft,
                state.hovered == DockHitTarget::CcPowerSleep,
                p,
            )?;
            self.draw_semantic_power_btn(
                ctrl.power_restart,
                "Restart",
                PowerGlyphKind::Restart,
                p.semantic_amber,
                p.semantic_amber_soft,
                state.hovered == DockHitTarget::CcPowerRestart,
                p,
            )?;
            self.draw_semantic_power_btn(
                ctrl.power_shutdown,
                "Shut down",
                PowerGlyphKind::Shutdown,
                p.semantic_crimson,
                p.semantic_crimson_soft,
                state.hovered == DockHitTarget::CcPowerShutdown,
                p,
            )?;
        } else {
            let (prompt, tone, soft) = match state.power_confirm {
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
            self.draw_plain_text(
                prompt,
                &self.formats.preview_title,
                ctrl.power_confirm_label,
                tone,
            )?;
            self.draw_flyout_action_button(
                ctrl.power_confirm_yes,
                "Confirm",
                false,
                state.hovered == DockHitTarget::CcPowerConfirmYes,
                state.pressed == DockHitTarget::CcPowerConfirmYes,
                ThemePalette {
                    interactive_bg: soft,
                    text_primary: tone,
                    ..p
                },
            )?;
            self.draw_flyout_action_button(
                ctrl.power_confirm_cancel,
                "Cancel",
                false,
                state.hovered == DockHitTarget::CcPowerConfirmCancel,
                state.pressed == DockHitTarget::CcPowerConfirmCancel,
                p,
            )?;
        }
        Ok(())
    }

    fn paint_right_controls_subview(
        &self,
        ctrl: &RightControlsPanelLayout,
        state: &DockRenderState<'_>,
    ) -> windows::core::Result<()> {
        let p = state.palette;
        let ctx = &self.surface.d2d_ctx;
        let unfold_down = state.layout.bar_position.unfolds_downward();

        // Back button with crisp left arrow vector glyph.
        let back_hov = state.hovered == DockHitTarget::CcSubViewBack;
        let back_prs = state.pressed == DockHitTarget::CcSubViewBack;
        let back_bg = if back_prs {
            p.pressed_bg
        } else if back_hov {
            p.hover_bg
        } else {
            p.interactive_bg
        };
        unsafe {
            self.surface.solid_brush.SetColor(&back_bg.to_d2d());
            ctx.FillRoundedRectangle(
                &to_rounded_rect(ctrl.subview_back, 7.0),
                &self.surface.solid_brush,
            );
            self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(
                &to_rounded_rect(ctrl.subview_back, 7.0),
                &self.surface.solid_brush,
                1.0,
                None,
            );
        }
        let back_fg = if back_hov {
            p.text_primary
        } else {
            p.text_body
        };
        self.draw_icon(
            LucideIcon::ArrowLeft,
            ctrl.subview_back.x + 12.0,
            ctrl.subview_back.y + ctrl.subview_back.height * 0.5,
            13.0,
            back_fg,
        );
        self.draw_plain_text(
            "Back",
            &self.formats.metric_label,
            RectF {
                x: ctrl.subview_back.x + 22.0,
                y: ctrl.subview_back.y,
                width: ctrl.subview_back.width - 24.0,
                height: ctrl.subview_back.height,
            },
            back_fg,
        )?;

        let title = match ctrl.subview {
            ControlCenterSubView::WifiList => "Wi-Fi",
            ControlCenterSubView::BluetoothList => "Bluetooth",
            ControlCenterSubView::AudioOutputs => "Sound Output",
            ControlCenterSubView::Main => "Control Center",
        };
        self.draw_plain_text(
            title,
            &self.formats.panel_title,
            ctrl.subview_title,
            p.text_primary,
        )?;

        if ctrl.subview_scan.width > 0.0 {
            let scan_lbl = if ctrl.subview == ControlCenterSubView::WifiList {
                "Scan"
            } else {
                "Reload"
            };
            self.draw_flyout_action_button(
                ctrl.subview_scan,
                scan_lbl,
                false,
                state.hovered == DockHitTarget::CcSubViewScan,
                state.pressed == DockHitTarget::CcSubViewScan,
                p,
            )?;
        }

        self.draw_collapse_button(
            ctrl.collapse_btn,
            unfold_down,
            state.hovered == DockHitTarget::PanelCollapseButton,
            state.pressed == DockHitTarget::PanelCollapseButton,
            p,
        );

        self.draw_horizontal_divider(
            ctrl.bounds.x + 14.0,
            ctrl.bounds.right() - 14.0,
            ctrl.subview_back.bottom() + 6.0,
            p.divider,
        );

        if ctrl.subview == ControlCenterSubView::AudioOutputs {
            if state.audio_outputs.is_empty() {
                let empty_r = RectF {
                    x: ctrl.bounds.x + 14.0,
                    y: ctrl.subview_back.bottom() + 18.0,
                    width: ctrl.bounds.width - 28.0,
                    height: 24.0,
                };
                self.draw_plain_text(
                    "No audio output devices found",
                    &self.formats.metric_label,
                    empty_r,
                    p.text_muted,
                )?;
            } else {
                for (i, row_rect) in ctrl.subview_rows.iter().enumerate() {
                    let Some(dev) = state.audio_outputs.get(state.subview_scroll + i) else {
                        break;
                    };
                    let hov = state.hovered == DockHitTarget::CcSubViewRow(i);
                    let prs = state.pressed == DockHitTarget::CcSubViewRow(i);
                    let bg = if dev.is_default {
                        p.accent_soft
                    } else if prs {
                        p.pressed_bg
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.card_bg
                    };
                    unsafe {
                        self.surface.solid_brush.SetColor(&bg.to_d2d());
                        ctx.FillRoundedRectangle(
                            &to_rounded_rect(*row_rect, 8.0),
                            &self.surface.solid_brush,
                        );
                        if dev.is_default {
                            let ind = RectF {
                                x: row_rect.x + 3.0,
                                y: row_rect.y + 8.0,
                                width: 3.0,
                                height: row_rect.height - 16.0,
                            };
                            self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                            ctx.FillRoundedRectangle(
                                &to_rounded_rect(ind, 1.5),
                                &self.surface.solid_brush,
                            );
                        }
                    }
                    let row_cy = row_rect.y + row_rect.height * 0.5;
                    self.draw_icon(
                        audio_output_lucide_icon(dev.kind),
                        row_rect.x + 18.0,
                        row_cy,
                        14.0,
                        if dev.is_default {
                            p.accent
                        } else {
                            p.text_secondary
                        },
                    );
                    let name_r = RectF {
                        x: row_rect.x + 32.0,
                        y: row_rect.y + 3.0,
                        width: row_rect.width - 62.0,
                        height: 16.0,
                    };
                    let meta_r = RectF {
                        x: row_rect.x + 32.0,
                        y: row_rect.y + 18.0,
                        width: row_rect.width - 62.0,
                        height: 14.0,
                    };
                    let clean_name = format_audio_output_label(&dev.name);
                    self.draw_plain_text(
                        &clean_name,
                        &self.formats.preview_title,
                        name_r,
                        p.text_primary,
                    )?;
                    let status = if dev.is_default {
                        "Default output"
                    } else {
                        audio_output_kind_label(dev.kind)
                    };
                    self.draw_plain_text(
                        status,
                        &self.formats.metric_label,
                        meta_r,
                        if dev.is_default {
                            p.accent
                        } else {
                            p.text_secondary
                        },
                    )?;
                    if dev.is_default {
                        self.draw_icon(
                            LucideIcon::Check,
                            row_rect.right() - 16.0,
                            row_cy,
                            14.0,
                            p.accent,
                        );
                    }
                }
            }
        } else if ctrl.subview == ControlCenterSubView::WifiList {
            if state.wifi_networks.is_empty() {
                let empty_r = RectF {
                    x: ctrl.bounds.x + 14.0,
                    y: ctrl.subview_back.bottom() + 18.0,
                    width: ctrl.bounds.width - 28.0,
                    height: 24.0,
                };
                self.draw_plain_text(
                    "No Wi-Fi networks found (click Scan)",
                    &self.formats.metric_label,
                    empty_r,
                    p.text_muted,
                )?;
            } else {
                for (i, row_rect) in ctrl.subview_rows.iter().enumerate() {
                    let Some(net) = state.wifi_networks.get(state.subview_scroll + i) else {
                        break;
                    };
                    let hov = state.hovered == DockHitTarget::CcSubViewRow(i);
                    let bg = if net.is_connected {
                        p.accent_soft
                    } else if hov {
                        p.hover_bg
                    } else {
                        p.card_bg
                    };
                    unsafe {
                        self.surface.solid_brush.SetColor(&bg.to_d2d());
                        ctx.FillRoundedRectangle(
                            &to_rounded_rect(*row_rect, 8.0),
                            &self.surface.solid_brush,
                        );
                        if net.is_connected {
                            let ind = RectF {
                                x: row_rect.x + 3.0,
                                y: row_rect.y + 8.0,
                                width: 3.0,
                                height: row_rect.height - 16.0,
                            };
                            self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                            ctx.FillRoundedRectangle(
                                &to_rounded_rect(ind, 1.5),
                                &self.surface.solid_brush,
                            );
                        }
                    }
                    self.draw_icon(
                        LucideIcon::Wifi,
                        row_rect.x + 18.0,
                        row_rect.y + row_rect.height * 0.5,
                        14.0,
                        if net.is_connected {
                            p.accent
                        } else {
                            p.text_secondary
                        },
                    );
                    let name_r = RectF {
                        x: row_rect.x + 32.0,
                        y: row_rect.y + 3.0,
                        width: row_rect.width - 96.0,
                        height: 16.0,
                    };
                    let meta_r = RectF {
                        x: row_rect.x + 32.0,
                        y: row_rect.y + 18.0,
                        width: row_rect.width - 96.0,
                        height: 14.0,
                    };
                    let sig_r = RectF {
                        x: row_rect.right() - 56.0,
                        y: row_rect.y,
                        width: 46.0,
                        height: row_rect.height,
                    };
                    self.draw_plain_text(
                        &net.ssid,
                        &self.formats.preview_title,
                        name_r,
                        p.text_primary,
                    )?;
                    let meta = if net.is_connected {
                        format!("Connected  |  {}", net.security_label)
                    } else if net.has_profile {
                        format!("Saved  |  {}", net.security_label)
                    } else {
                        net.security_label.clone()
                    };
                    self.draw_plain_text(
                        &meta,
                        &self.formats.metric_label,
                        meta_r,
                        if net.is_connected {
                            p.accent
                        } else {
                            p.text_secondary
                        },
                    )?;
                    let sig = format!("{}%", net.signal_quality);
                    self.draw_tabular_text(
                        &sig,
                        &self.formats.status_trailing,
                        sig_r,
                        p.text_secondary,
                    )?;
                }
            }
        } else if state.bt_devices.is_empty() {
            let empty_r = RectF {
                x: ctrl.bounds.x + 14.0,
                y: ctrl.subview_back.bottom() + 18.0,
                width: ctrl.bounds.width - 28.0,
                height: 24.0,
            };
            self.draw_plain_text(
                "No paired Bluetooth devices",
                &self.formats.metric_label,
                empty_r,
                p.text_muted,
            )?;
        } else {
            for (i, row_rect) in ctrl.subview_rows.iter().enumerate() {
                let Some(dev) = state.bt_devices.get(state.subview_scroll + i) else {
                    break;
                };
                let bg = if dev.is_connected {
                    p.accent_soft
                } else {
                    p.card_bg
                };
                unsafe {
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(
                        &to_rounded_rect(*row_rect, 8.0),
                        &self.surface.solid_brush,
                    );
                    if dev.is_connected {
                        let ind = RectF {
                            x: row_rect.x + 3.0,
                            y: row_rect.y + 8.0,
                            width: 3.0,
                            height: row_rect.height - 16.0,
                        };
                        self.surface.solid_brush.SetColor(&p.accent.to_d2d());
                        ctx.FillRoundedRectangle(
                            &to_rounded_rect(ind, 1.5),
                            &self.surface.solid_brush,
                        );
                    }
                }
                self.draw_icon(
                    LucideIcon::Bluetooth,
                    row_rect.x + 18.0,
                    row_rect.y + row_rect.height * 0.5,
                    14.0,
                    if dev.is_connected {
                        p.accent
                    } else {
                        p.text_secondary
                    },
                );
                let name_r = RectF {
                    x: row_rect.x + 32.0,
                    y: row_rect.y + 3.0,
                    width: row_rect.width - 96.0,
                    height: 16.0,
                };
                let meta_r = RectF {
                    x: row_rect.x + 32.0,
                    y: row_rect.y + 18.0,
                    width: row_rect.width - 96.0,
                    height: 14.0,
                };
                let bat_r = RectF {
                    x: row_rect.right() - 56.0,
                    y: row_rect.y,
                    width: 46.0,
                    height: row_rect.height,
                };
                self.draw_plain_text(
                    &dev.name,
                    &self.formats.preview_title,
                    name_r,
                    p.text_primary,
                )?;
                let status = if dev.is_connected {
                    "Connected"
                } else {
                    "Paired"
                };
                self.draw_plain_text(
                    status,
                    &self.formats.metric_label,
                    meta_r,
                    if dev.is_connected {
                        p.semantic_emerald
                    } else {
                        p.text_secondary
                    },
                )?;
                if let Some(pct) = dev.battery_percent {
                    let b = format!("{pct}%");
                    self.draw_tabular_text(
                        &b,
                        &self.formats.status_trailing,
                        bat_r,
                        p.text_secondary,
                    )?;
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_quick_setting_tile(
        &self,
        main_r: RectF,
        chev_r: RectF,
        title: &str,
        subtitle: &str,
        is_wifi: bool,
        active: bool,
        hov_main: bool,
        hov_chev: bool,
        p: ThemePalette,
    ) -> windows::core::Result<()> {
        let full = RectF {
            x: main_r.x,
            y: main_r.y,
            width: main_r.width + chev_r.width,
            height: main_r.height,
        };
        let bg = if active {
            p.tile_active_bg
        } else if hov_main || hov_chev {
            p.hover_bg
        } else {
            p.card_bg
        };
        let border = if active {
            p.tile_active_border
        } else {
            p.card_border
        };
        let ctx = &self.surface.d2d_ctx;
        unsafe {
            self.surface.solid_brush.SetColor(&bg.to_d2d());
            ctx.FillRoundedRectangle(&to_rounded_rect(full, 10.0), &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&border.to_d2d());
            ctx.DrawRoundedRectangle(
                &to_rounded_rect(full, 10.0),
                &self.surface.solid_brush,
                1.0,
                None,
            );
            // Vertical hairline separator before chevron.
            self.surface.solid_brush.SetColor(&p.divider.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: chev_r.x,
                    y: full.y + 9.0,
                },
                D2D_POINT_2F {
                    x: chev_r.x,
                    y: full.bottom() - 9.0,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );
        }

        let badge_cx = main_r.x + 20.0;
        let badge_cy = main_r.y + main_r.height * 0.5;
        let badge_bg = if active {
            p.semantic_ice_soft
        } else {
            p.interactive_bg
        };
        let badge_rect = RectF {
            x: badge_cx - 12.5,
            y: badge_cy - 12.5,
            width: 25.0,
            height: 25.0,
        };
        unsafe {
            self.surface.solid_brush.SetColor(&badge_bg.to_d2d());
            ctx.FillRoundedRectangle(&to_rounded_rect(badge_rect, 8.0), &self.surface.solid_brush);
        }
        let icon_col = if active { p.semantic_ice } else { p.text_muted };
        let icon = match (is_wifi, active) {
            (true, true) => LucideIcon::Wifi,
            (true, false) => LucideIcon::WifiOff,
            (false, true) => LucideIcon::Bluetooth,
            (false, false) => LucideIcon::BluetoothOff,
        };
        self.draw_icon(icon, badge_cx, badge_cy, 13.5, icon_col);

        let text_x = main_r.x + 38.0;
        let text_w = (main_r.width - 42.0).max(28.0);
        self.draw_plain_text(
            title,
            &self.formats.preview_title,
            RectF {
                x: text_x,
                y: main_r.y + 6.0,
                width: text_w,
                height: 16.0,
            },
            if active { p.text_primary } else { p.text_body },
        )?;
        self.draw_plain_text(
            subtitle,
            &self.formats.metric_label,
            RectF {
                x: text_x,
                y: main_r.y + 22.0,
                width: text_w,
                height: 15.0,
            },
            if active {
                p.text_body
            } else {
                p.text_secondary
            },
        )?;

        self.draw_icon(
            LucideIcon::ChevronRight,
            chev_r.x + chev_r.width * 0.5,
            chev_r.y + chev_r.height * 0.5,
            13.0,
            if hov_chev {
                p.text_primary
            } else {
                p.text_secondary
            },
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_semantic_power_btn(
        &self,
        rect: RectF,
        label: &str,
        kind: PowerGlyphKind,
        tone: Rgba,
        hover_tint: Rgba,
        hovered: bool,
        p: ThemePalette,
    ) -> windows::core::Result<()> {
        let bg = if hovered { hover_tint } else { p.card_bg };
        let border = if hovered {
            tone.with_alpha(0.40)
        } else {
            p.card_border
        };
        let fg = if hovered { tone } else { p.text_body };
        let rr = to_rounded_rect(rect, 8.0);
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
        let icon_cx = rect.x + 12.0;
        let icon_cy = rect.y + rect.height * 0.5;
        let icon_col = if hovered { tone } else { tone.with_alpha(0.82) };
        let icon = match kind {
            PowerGlyphKind::Lock => LucideIcon::Lock,
            PowerGlyphKind::Sleep => LucideIcon::Moon,
            PowerGlyphKind::Restart => LucideIcon::RotateCw,
            PowerGlyphKind::Shutdown => LucideIcon::Power,
        };
        self.draw_icon(icon, icon_cx, icon_cy, 12.5, icon_col);
        self.draw_plain_text(
            label,
            &self.formats.metric_label,
            RectF {
                x: rect.x + 21.0,
                y: rect.y,
                width: (rect.width - 24.0).max(20.0),
                height: rect.height,
            },
            fg,
        )
    }

    fn draw_collapse_button(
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

    #[allow(clippy::too_many_arguments)]
    fn draw_slider(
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

    fn draw_vertical_divider(&self, x: f32, row_y: f32, row_h: f32, color: Rgba) {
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
        weather_hero: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            28.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        stat_hero: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            20.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        panel_title: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            13.0,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        section_caps: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            9.5,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?,
        small_label: dev.build_text_format(
            DWRITE_FONT_WEIGHT_MEDIUM,
            10.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        volume_pct: dev.build_text_format(
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.5,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        monogram: dev.build_text_format(
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            11.0,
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
            11.0,
            DWRITE_TEXT_ALIGNMENT_TRAILING,
        )?,
        tooltip: dev.build_text_format(
            DWRITE_FONT_WEIGHT_MEDIUM,
            11.0,
            DWRITE_TEXT_ALIGNMENT_CENTER,
        )?,
    })
}

#[derive(Debug, Clone, Copy)]
enum PowerGlyphKind {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

fn weather_lucide_icon(kind: WeatherIconKind) -> LucideIcon {
    match kind {
        WeatherIconKind::Sun => LucideIcon::Sun,
        WeatherIconKind::Moon => LucideIcon::Moon,
        WeatherIconKind::Cloud => LucideIcon::Cloud,
        WeatherIconKind::Rain => LucideIcon::CloudRain,
        WeatherIconKind::Snow => LucideIcon::CloudSnow,
        WeatherIconKind::Storm => LucideIcon::CloudLightning,
    }
}

fn volume_lucide_icon(percent: u8, muted: bool) -> LucideIcon {
    if muted || percent == 0 {
        LucideIcon::VolumeX
    } else if percent < 50 {
        LucideIcon::Volume1
    } else {
        LucideIcon::Volume2
    }
}

fn audio_output_lucide_icon(kind: AudioOutputKind) -> LucideIcon {
    match kind {
        AudioOutputKind::Headphones | AudioOutputKind::Headset => LucideIcon::Headphones,
        AudioOutputKind::Bluetooth => LucideIcon::Bluetooth,
        AudioOutputKind::Display => LucideIcon::Monitor,
        AudioOutputKind::Speakers | AudioOutputKind::Other => LucideIcon::Speaker,
    }
}

fn audio_output_kind_label(kind: AudioOutputKind) -> &'static str {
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
