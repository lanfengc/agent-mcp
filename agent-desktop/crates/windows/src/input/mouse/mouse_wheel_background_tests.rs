use std::ptr::null_mut;
use std::sync::Mutex;

use agent_desktop_core::{MouseButton, Point, WindowFilter};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetCursorPos,
    GetForegroundWindow, SW_SHOWNOACTIVATE, SetWindowLongPtrW, ShowWindow, WM_MOUSEHWHEEL,
    WM_MOUSEWHEEL, WS_CHILD, WS_EX_NOACTIVATE, WS_POPUP, WS_VISIBLE,
};

use super::*;
use crate::system::window::window_ops::{list_windows_live, window_id};

static WHEEL_EVENTS: Mutex<Vec<(u32, usize, isize)>> = Mutex::new(Vec::new());

fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

unsafe extern "system" fn wheel_receiver(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
        WHEEL_EVENTS.lock().unwrap().push((message, wparam, lparam));
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[test]
fn wheel_messages_reach_only_nested_target_without_foreground_or_cursor_change() {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let root = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE,
            class.as_ptr(),
            null_mut(),
            WS_POPUP,
            -4300,
            -4300,
            160,
            160,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    assert!(!root.is_null());
    unsafe { ShowWindow(root, SW_SHOWNOACTIVATE) };
    let child = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            null_mut(),
            WS_CHILD | WS_VISIBLE,
            10,
            10,
            60,
            60,
            root,
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    assert!(!child.is_null());
    let previous =
        unsafe { SetWindowLongPtrW(child, GWLP_WNDPROC, wheel_receiver as usize as isize) };
    assert_ne!(previous, 0);
    WHEEL_EVENTS.lock().unwrap().clear();
    let window = list_windows_live(&WindowFilter::default(), Deadline::after(5_000).unwrap())
        .unwrap()
        .into_iter()
        .find(|window| window.id == window_id(root))
        .unwrap();
    let foreground_before = unsafe { GetForegroundWindow() };
    let cursor_before = cursor_position();
    let report = send_background_wheel(
        &window,
        MouseEvent {
            kind: MouseEventKind::Wheel {
                delta_x: 2.0,
                delta_y: -3.0,
            },
            point: Point { x: 20.0, y: 30.0 },
            button: MouseButton::Left,
            modifiers: Vec::new(),
        },
        true,
        Deadline::after(5_000).unwrap(),
    )
    .unwrap();
    assert_eq!(
        report.result.details.as_ref().unwrap()["target_hwnd"],
        window_id(child)
    );
    let received = WHEEL_EVENTS.lock().unwrap().clone();
    assert_eq!(received.len(), 2);
    assert_eq!(
        (received[0].0, received[0].1 >> 16),
        (WM_MOUSEWHEEL, usize::from((-360i16) as u16))
    );
    assert_eq!((received[1].0, received[1].1 >> 16), (WM_MOUSEHWHEEL, 240));
    if let Some(before) = cursor_before {
        assert_eq!(cursor_position(), Some(before));
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground_before);
    unsafe { DestroyWindow(root) };
}
