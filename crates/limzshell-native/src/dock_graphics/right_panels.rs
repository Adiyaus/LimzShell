use limzshell_core::models::AudioOutputKind;
use limzshell_core::services::controls::format_audio_output_label;
use windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F;

use crate::dock_layout::{DockHitTarget, RightControlsPanelLayout};
use crate::dock_state::{ControlCenterSubView, PendingPowerConfirm};
use crate::icons::LucideIcon;
use crate::layout::RectF;
use crate::theme::{Rgba, ThemePalette};

use super::primitives::{
    audio_output_lucide_icon, to_rounded_rect, volume_lucide_icon, PowerGlyphKind,
};
use super::{DockGraphicsEngine, DockRenderState};

impl DockGraphicsEngine {
    pub(super) fn paint_right_controls_panel(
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_quick_setting_tile(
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
    pub(super) fn draw_semantic_power_btn(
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
}
