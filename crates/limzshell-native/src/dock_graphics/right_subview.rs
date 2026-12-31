use limzshell_core::services::controls::format_audio_output_label;

use crate::dock_layout::{DockHitTarget, RightControlsPanelLayout};
use crate::dock_state::ControlCenterSubView;
use crate::icons::LucideIcon;
use crate::layout::RectF;

use super::primitives::{audio_output_kind_label, audio_output_lucide_icon, to_rounded_rect};
use super::{DockGraphicsEngine, DockRenderState};

impl DockGraphicsEngine {
    pub(super) fn paint_right_controls_subview(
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
}
