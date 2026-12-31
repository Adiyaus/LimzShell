mod left_panels;
mod primitives;
mod resting;
mod right_panels;
mod right_subview;

pub(crate) use primitives::{create_bitmap_from_pbgra, create_bitmap_from_rgba};

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::mem::ManuallyDrop;
use std::rc::Rc;

use limzshell_core::events::WeatherSnapshot;
use limzshell_core::models::{
    AudioOutputDevice, AudioSessionVolume, BluetoothDeviceInfo, CaffeineStatus, MicrophoneStatus,
    PrivacyIndicatorState, QuickControlsState, ShellShapeProfile, SystemStats, WifiNetwork,
};
use limzshell_core::os::wic::image_bytes_to_rgba;
use limzshell_core::services::preview::RawWindowPreviewBgra;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1LinearGradientBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;

use crate::dock_layout::{DockHitTarget, DockLayout, DockTooltipSpec};
use crate::dock_state::{DockAppSlot, LocalDate, PendingPowerConfirm};
use crate::gpu::{is_device_lost, SharedGraphicsDevice, WindowRenderSurface};
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use primitives::{to_d2d_rect, to_rounded_rect};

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

pub(super) struct DockTextFormats {
    pub(super) metric_label: IDWriteTextFormat,
    pub(super) metric_val: IDWriteTextFormat,
    pub(super) weather_temp: IDWriteTextFormat,
    pub(super) weather_hero: IDWriteTextFormat,
    pub(super) stat_hero: IDWriteTextFormat,
    pub(super) panel_title: IDWriteTextFormat,
    pub(super) section_caps: IDWriteTextFormat,
    pub(super) small_label: IDWriteTextFormat,
    pub(super) volume_pct: IDWriteTextFormat,
    pub(super) monogram: IDWriteTextFormat,
    pub(super) preview_title: IDWriteTextFormat,
    pub(super) clock_center: IDWriteTextFormat,
    pub(super) status_trailing: IDWriteTextFormat,
    pub(super) tooltip: IDWriteTextFormat,
}

pub(super) struct CachedPreviewBitmap {
    pub(super) hwnd: isize,
    pub(super) bitmap: ID2D1Bitmap1,
}

pub struct DockGraphicsEngine {
    pub(super) gpu: Rc<RefCell<SharedGraphicsDevice>>,
    pub(super) surface: WindowRenderSurface,
    pub(super) formats: DockTextFormats,
    pub(super) icon_bitmaps: HashMap<String, ID2D1Bitmap1>,
    pub(super) preview_bitmap: Option<CachedPreviewBitmap>,
    pub(super) cached_gradient: Option<(Rgba, Rgba, Rgba, ID2D1LinearGradientBrush)>,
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

    pub(super) fn rebuild_for_current_device(&mut self) -> Result<(), String> {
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

    pub(super) fn draw_frame(&mut self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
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

    pub(super) fn paint_all(&mut self, state: &DockRenderState<'_>) -> windows::core::Result<()> {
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

    pub(super) fn paint_idle_hide_indicator(&self, state: &DockRenderState<'_>) {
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

    pub(super) fn with_clipped_layer<F>(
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

    pub(super) fn paint_island_shell(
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
