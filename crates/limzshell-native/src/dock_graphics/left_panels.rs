use crate::dock_layout::{DockHitTarget, LeftSystemPanelLayout, LeftWeatherPanelLayout};
use crate::dock_state::{
    build_month_grid, format_full_date, format_month_year, CALENDAR_WEEKDAY_SHORT,
};
use crate::icons::LucideIcon;
use crate::layout::RectF;
use limzshell_core::events::WeatherIconKind;

use super::primitives::{to_rounded_rect, weather_lucide_icon};
use super::{DockGraphicsEngine, DockRenderState};

impl DockGraphicsEngine {
    pub(super) fn paint_left_system_panel(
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

    pub(super) fn paint_left_weather_panel(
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
}
