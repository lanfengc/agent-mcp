use super::*;
use crate::system::test_support::test_time::deadline;
use crate::system::window::window_ops::list_windows_live;
use crate::system::window::window_ops::window_id;

#[test]
fn packs_a_native_point_into_the_lparam_layout() {
    let packed = pack_point(POINT {
        x: 0x1234,
        y: 0x5678,
    })
    .unwrap() as usize;

    assert_eq!(packed, 0x5678_1234);
}

#[test]
fn packs_negative_coordinates_as_unsigned_words() {
    let packed = pack_point(POINT { x: -1, y: -1 }).unwrap() as usize;

    assert_eq!(packed, 0xFFFF_FFFF);
}

#[test]
fn maps_each_button_to_its_down_and_up_messages() {
    assert_eq!(
        button_messages(&MouseButton::Left),
        (WM_LBUTTONDOWN, WM_LBUTTONUP, MK_LBUTTON)
    );
    assert_eq!(
        button_messages(&MouseButton::Right),
        (WM_RBUTTONDOWN, WM_RBUTTONUP, MK_RBUTTON)
    );
    assert_eq!(
        button_messages(&MouseButton::Middle),
        (WM_MBUTTONDOWN, WM_MBUTTONUP, MK_MBUTTON)
    );
}

#[test]
fn rejects_coordinates_outside_the_native_range() {
    assert!(point_to_native(&Point { x: 3.0e9, y: 0.0 }).is_err());
    assert!(point_to_native(&Point { x: 0.0, y: -3.0e9 }).is_err());
}

#[test]
fn refuses_client_coordinates_that_would_wrap_in_a_mouse_message() {
    assert!(pack_point(POINT { x: 32768, y: 0 }).is_err());
}

#[test]
fn posts_to_the_nested_receiver_in_its_own_client_coordinates() {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetForegroundWindow, MSG, PM_REMOVE, PeekMessageW,
        SW_SHOWNOACTIVATE, ShowWindow, WS_CHILD, WS_EX_NOACTIVATE, WS_POPUP, WS_VISIBLE,
    };
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "agent-desktop nested click fixture\0"
        .encode_utf16()
        .collect();
    let root = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            -4000,
            -4000,
            200,
            260,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    assert!(!root.is_null());
    unsafe { ShowWindow(root, SW_SHOWNOACTIVATE) };
    let child_at = |parent, x, y| unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            null_mut(),
            WS_CHILD | WS_VISIBLE,
            x,
            y,
            50,
            40,
            parent,
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    let container = child_at(root, 4, 145);
    let control = child_at(container, 6, 4);
    assert!(!control.is_null() && !container.is_null());
    let window = list_windows_live(&agent_desktop_core::WindowFilter::default(), deadline(5000))
        .unwrap()
        .into_iter()
        .find(|w| w.id == window_id(root))
        .unwrap();
    assert_ne!(unsafe { GetForegroundWindow() }, root);
    let report = post_background_click(
        &window,
        Point { x: 13.0, y: 152.0 },
        BackgroundClickOptions {
            button: MouseButton::Left,
            count: 1,
            restore_minimized: false,
            cursor_fallback: false,
            semantic: false,
            client: true,
        },
        deadline(5_000),
    )
    .expect("client click");
    assert_eq!(
        report.result.details.unwrap()["target_hwnd"],
        window_id(control)
    );
    for expected in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
        let mut message = MSG::default();
        assert_ne!(
            unsafe { PeekMessageW(&mut message, control, expected, expected, PM_REMOVE) },
            0
        );
        assert_eq!(message.hwnd, control);
        assert_eq!(message.lParam, pack_point(POINT { x: 3, y: 3 }).unwrap());
    }
    assert_ne!(unsafe { GetForegroundWindow() }, root);
    unsafe { DestroyWindow(root) };
}
