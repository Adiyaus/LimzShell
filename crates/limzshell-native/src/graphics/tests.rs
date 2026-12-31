use super::primitives::extract_ambient_album_tint;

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
