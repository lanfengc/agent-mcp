use super::frame_appears_blank;

#[test]
fn a_title_bar_alone_leaves_a_uniform_client_area_suspect() {
    let mut pixels = vec![0x18; 160 * 120 * 4];
    pixels[..160 * 24 * 4].fill(0xff);
    assert!(frame_appears_blank(&pixels, 160, 120));
}

#[test]
fn visible_client_content_on_a_dark_background_is_preserved() {
    let mut pixels = vec![0x18; 160 * 120 * 4];
    for row in 45..58 {
        let start = (row * 160 + 32) * 4;
        pixels[start..start + 35 * 4].fill(0xd8);
    }
    assert!(!frame_appears_blank(&pixels, 160, 120));
}

#[test]
fn alpha_and_low_contrast_noise_are_ignored() {
    let mut pixels = vec![16; 120 * 60 * 4];
    for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let stripe = index % 2 == 0;
        pixel[0] = if stripe { 25 } else { 16 };
        pixel[3] = if stripe { 0 } else { 0xff };
    }
    assert!(frame_appears_blank(&pixels, 120, 60));
    assert!(!frame_appears_blank(&pixels[..24], 120, 60));
}
