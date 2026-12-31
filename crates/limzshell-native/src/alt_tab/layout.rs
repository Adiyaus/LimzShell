use crate::layout::RectF;

use super::{
    ALTTAB_MAX_BODY_WIDTH_DIP, CARD_GAP_DIP, CARD_HEIGHT_DIP, CARD_WIDTH_DIP, DECK_BOTTOM_PAD_DIP,
    DECK_HEADER_HEIGHT_DIP, DECK_PAD_X_DIP, MAX_VISIBLE_CARDS,
};

#[derive(Debug, Clone, PartialEq)]
pub struct AltTabDeckLayout {
    pub cards: Vec<RectF>,
    pub total_content_width: f32,
    pub max_scroll_x: f32,
}

pub fn compute_alttab_target_body_width(window_count: usize) -> f32 {
    let visible = window_count.clamp(1, MAX_VISIBLE_CARDS);
    let cards_w =
        (visible as f32) * CARD_WIDTH_DIP + ((visible.saturating_sub(1)) as f32) * CARD_GAP_DIP;
    (cards_w + DECK_PAD_X_DIP * 2.0).clamp(260.0, ALTTAB_MAX_BODY_WIDTH_DIP)
}

pub fn remove_switcher_item<T>(
    items: &mut Vec<T>,
    selected_idx: &mut usize,
    remove_idx: usize,
) -> Option<T> {
    if remove_idx >= items.len() {
        return None;
    }
    let removed = items.remove(remove_idx);
    if items.is_empty() {
        *selected_idx = 0;
    } else if remove_idx < *selected_idx {
        *selected_idx = selected_idx.saturating_sub(1);
    } else {
        *selected_idx = (*selected_idx).min(items.len() - 1);
    }
    Some(removed)
}

pub(super) fn card_close_button_rect(card: RectF) -> RectF {
    RectF {
        x: card.right() - 22.0,
        y: card.y + 6.0,
        width: 16.0,
        height: 16.0,
    }
}

pub fn compute_horizontal_deck_layout(
    count: usize,
    viewport_w: f32,
    viewport_h: f32,
) -> AltTabDeckLayout {
    if count == 0 {
        return AltTabDeckLayout {
            cards: Vec::new(),
            total_content_width: 0.0,
            max_scroll_x: 0.0,
        };
    }
    let cards_span_w =
        (count as f32) * CARD_WIDTH_DIP + ((count.saturating_sub(1)) as f32) * CARD_GAP_DIP;
    let total_content_width = cards_span_w + DECK_PAD_X_DIP * 2.0;
    let max_scroll_x = (total_content_width - viewport_w).max(0.0);
    let origin_x = if max_scroll_x <= 0.0 {
        ((viewport_w - cards_span_w) * 0.5).max(DECK_PAD_X_DIP)
    } else {
        DECK_PAD_X_DIP
    };
    let avail_card_h = (viewport_h - DECK_HEADER_HEIGHT_DIP - DECK_BOTTOM_PAD_DIP).max(80.0);
    let card_h = avail_card_h.min(CARD_HEIGHT_DIP);
    let card_y = DECK_HEADER_HEIGHT_DIP + ((avail_card_h - card_h) * 0.5).max(0.0);

    let cards = (0..count)
        .map(|i| RectF {
            x: origin_x + (i as f32) * (CARD_WIDTH_DIP + CARD_GAP_DIP),
            y: card_y,
            width: CARD_WIDTH_DIP,
            height: card_h,
        })
        .collect();

    AltTabDeckLayout {
        cards,
        total_content_width,
        max_scroll_x,
    }
}

pub fn compute_target_scroll_x(
    deck: &AltTabDeckLayout,
    selected_idx: usize,
    viewport_w: f32,
) -> f32 {
    if deck.max_scroll_x <= 0.0 {
        return 0.0;
    }
    let Some(card) = deck.cards.get(selected_idx) else {
        return 0.0;
    };
    let card_center = card.x + card.width * 0.5;
    (card_center - viewport_w * 0.5).clamp(0.0, deck.max_scroll_x)
}
