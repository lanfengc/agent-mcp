use agent_desktop_core::ErrorCode;
use windows_sys::Win32::Foundation::{POINT, RECT};

use crate::system::capture::capture_window::WindowFrame;

#[test]
fn client_patch_accounts_for_window_frame_and_preserves_bgra_rows() {
    let mut pixels = vec![0u8; 6 * 5 * 4];
    for y in 0..5 {
        for x in 0..6 {
            let offset = (y * 6 + x) * 4;
            pixels[offset] = (y * 10 + x) as u8;
            pixels[offset + 3] = 255;
        }
    }
    let patch = super::crop_client_patch(
        WindowFrame {
            pixels,
            width: 6,
            height: 5,
            window: RECT {
                left: -2,
                top: -1,
                right: 4,
                bottom: 4,
            },
            origin: POINT { x: 0, y: 1 },
        },
        [1, 0, 3, 2],
    )
    .expect("the client patch fits the frame");
    assert_eq!(patch.len(), 16);
    assert_eq!(patch[0], 23);
    assert_eq!(patch[4], 24);
    assert_eq!(patch[8], 33);
    assert_eq!(patch[12], 34);
}

#[test]
fn client_patch_rejects_bounds_outside_captured_window() {
    let error = super::crop_client_patch(
        WindowFrame {
            pixels: vec![0; 4 * 4 * 4],
            width: 4,
            height: 4,
            window: RECT {
                left: 0,
                top: 0,
                right: 4,
                bottom: 4,
            },
            origin: POINT { x: 1, y: 1 },
        },
        [0, 0, 4, 4],
    )
    .expect_err("a patch past the frame must fail closed");
    assert_eq!(error.code, ErrorCode::StaleRef);
}
