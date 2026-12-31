use limzshell_core::models::ClipboardItemKind;
use limzshell_core::services::notifications::NotificationAccessStatus;
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;

use crate::layout::{max_list_scroll_y, HitTarget, RectF};
use crate::state_machine::{format_byte_size, format_relative_time, StashFilter};
use crate::theme::ThemePalette;

use super::primitives::to_d2d_rect;
use super::{GraphicsEngine, RenderState, StashListEntry};

impl GraphicsEngine {
    pub(super) fn paint_notifications_tab(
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

    pub(super) fn paint_stash_tab(
        &self,
        state: &RenderState<'_>,
        alpha: f32,
    ) -> windows::core::Result<()> {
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

    pub(super) fn paint_scrollbar(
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
}
