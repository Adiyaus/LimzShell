use super::layout::{
    compute_alttab_target_body_width, compute_horizontal_deck_layout, compute_target_scroll_x,
    remove_switcher_item,
};
use super::{ALTTAB_BODY_HEIGHT_DIP, ALTTAB_MAX_BODY_WIDTH_DIP};

#[test]
fn horizontal_deck_places_cards_side_by_side_and_centers_when_fitting() {
    let viewport_w = compute_alttab_target_body_width(3);
    let deck = compute_horizontal_deck_layout(3, viewport_w, ALTTAB_BODY_HEIGHT_DIP);
    assert_eq!(deck.cards.len(), 3);
    assert_eq!(deck.max_scroll_x, 0.0);
    for i in 0..2 {
        assert!(
            deck.cards[i + 1].x > deck.cards[i].right(),
            "cards must be arranged horizontally without overlap"
        );
        assert!((deck.cards[i + 1].y - deck.cards[i].y).abs() < 0.01);
        assert!((deck.cards[i + 1].height - deck.cards[i].height).abs() < 0.01);
    }
    for idx in 0..3 {
        assert_eq!(compute_target_scroll_x(&deck, idx, viewport_w), 0.0);
    }
}

#[test]
fn horizontal_deck_scrolls_smoothly_to_keep_selected_card_in_viewport() {
    let viewport_w = compute_alttab_target_body_width(8);
    let deck = compute_horizontal_deck_layout(8, viewport_w, ALTTAB_BODY_HEIGHT_DIP);
    assert_eq!(deck.cards.len(), 8);
    assert!(deck.max_scroll_x > 200.0);

    let mut prev_scroll = 0.0_f32;
    for idx in 0..8 {
        let target_scroll = compute_target_scroll_x(&deck, idx, viewport_w);
        assert!(target_scroll >= prev_scroll - 0.01);
        prev_scroll = target_scroll;

        let card = deck.cards[idx];
        let vis_left = card.x - target_scroll;
        let vis_right = card.right() - target_scroll;
        assert!(
            vis_left >= 0.0 && vis_right <= viewport_w + 0.5,
            "selected card {idx} [{vis_left}..{vis_right}] escaped viewport [0..{viewport_w}]"
        );
    }
    assert!(
        compute_target_scroll_x(&deck, 5, viewport_w)
            > compute_target_scroll_x(&deck, 2, viewport_w)
    );
}

#[test]
fn target_body_width_scales_with_window_count_and_clamps_to_bounds() {
    let w1 = compute_alttab_target_body_width(1);
    let w2 = compute_alttab_target_body_width(2);
    let w3 = compute_alttab_target_body_width(3);
    let w5 = compute_alttab_target_body_width(5);
    let w9 = compute_alttab_target_body_width(9);

    assert!(w1 >= 260.0);
    assert!(w2 > w1);
    assert!(w3 > w2);
    assert!(w5 > w3);
    assert!((w5 - ALTTAB_MAX_BODY_WIDTH_DIP).abs() < 0.01);
    assert!((w9 - ALTTAB_MAX_BODY_WIDTH_DIP).abs() < 0.01);
}

#[test]
fn remove_switcher_item_clamps_and_recalculates_selected_index() {
    // Remove first element while selected is middle -> selected shifts left by 1.
    let mut items = vec![10, 20, 30, 40];
    let mut sel = 2usize;
    assert_eq!(remove_switcher_item(&mut items, &mut sel, 0), Some(10));
    assert_eq!(items, vec![20, 30, 40]);
    assert_eq!(sel, 1);

    // Remove middle (currently selected) -> selected stays at same index (now 40).
    assert_eq!(remove_switcher_item(&mut items, &mut sel, 1), Some(30));
    assert_eq!(items, vec![20, 40]);
    assert_eq!(sel, 1);

    // Remove last (currently selected) -> selected clamps to new last index (0).
    assert_eq!(remove_switcher_item(&mut items, &mut sel, 1), Some(40));
    assert_eq!(items, vec![20]);
    assert_eq!(sel, 0);

    // Remove final remaining item -> list becomes empty, selected stays 0.
    assert_eq!(remove_switcher_item(&mut items, &mut sel, 0), Some(20));
    assert!(items.is_empty());
    assert_eq!(sel, 0);

    // Out-of-bounds remove is a safe no-op.
    assert_eq!(remove_switcher_item(&mut items, &mut sel, 0), None);
    assert_eq!(sel, 0);
}
