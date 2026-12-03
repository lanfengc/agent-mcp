use super::{TextMask, validate_png_dimensions};

#[test]
fn png_header_rejects_large_expansion_before_decode() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend_from_slice(&10_000u32.to_be_bytes());
    png.extend_from_slice(&10_000u32.to_be_bytes());
    assert!(validate_png_dimensions(&png).is_err());
}

#[test]
fn text_overlap_requires_matching_dark_pixels() {
    let mask = TextMask {
        bits: vec![true, false, true, false],
        width: 2,
        height: 2,
        dark_on_light: true,
    };
    let matching = [
        0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255,
    ];
    assert_eq!(mask.iou(&matching).unwrap(), 1.0);
}
