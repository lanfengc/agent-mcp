use std::ptr::null_mut;
use std::sync::Mutex;

use agent_desktop_core::{DeliverySemantics, ErrorCode, WindowFilter};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetCursorPos,
    GetForegroundWindow, SW_SHOWNOACTIVATE, SetWindowLongPtrW, ShowWindow, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WS_CHILD, WS_EX_NOACTIVATE, WS_POPUP, WS_VISIBLE,
};

use super::*;
use crate::system::window::window_ops::{list_windows_live, window_id};

static DRAG_EVENTS: Mutex<Vec<(u32, usize, isize)>> = Mutex::new(Vec::new());
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

unsafe extern "system" fn drag_receiver(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(message, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP) {
        DRAG_EVENTS.lock().unwrap().push((message, wparam, lparam));
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

struct Fixture {
    root: HWND,
    child: HWND,
}

impl Fixture {
    fn new() -> Self {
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
                80,
                80,
                root,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        assert!(!child.is_null());
        let previous =
            unsafe { SetWindowLongPtrW(child, GWLP_WNDPROC, drag_receiver as usize as isize) };
        assert_ne!(previous, 0);
        DRAG_EVENTS.lock().unwrap().clear();
        Self { root, child }
    }

    fn window(&self) -> WindowInfo {
        list_windows_live(&WindowFilter::default(), Deadline::after(5_000).unwrap())
            .unwrap()
            .into_iter()
            .find(|window| window.id == window_id(self.root))
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.root) };
    }
}

#[test]
fn drag_sends_ordered_held_messages_only_to_own_child() {
    let _lock = TEST_LOCK.lock().unwrap();
    let fixture = Fixture::new();
    let cursor_before = cursor_position();
    let foreground_before = unsafe { GetForegroundWindow() };
    let report = send_background_drag(
        &fixture.window(),
        DragParams {
            from: Point { x: 20.0, y: 20.0 },
            to: Point { x: 30.0, y: 30.0 },
            duration_ms: Some(0),
            drop_delay_ms: Some(0),
        },
        true,
        Deadline::after(5_000).unwrap(),
    )
    .unwrap();
    assert_eq!(
        report.result.details.as_ref().unwrap()["target_hwnd"],
        window_id(fixture.child)
    );
    assert_eq!(
        *DRAG_EVENTS.lock().unwrap(),
        vec![
            (WM_MOUSEMOVE, 0, 10 << 16 | 10),
            (WM_LBUTTONDOWN, 1, 10 << 16 | 10),
            (WM_MOUSEMOVE, 1, 20 << 16 | 20),
            (WM_LBUTTONUP, 0, 20 << 16 | 20),
        ]
    );
    if let Some(before) = cursor_before {
        assert_eq!(cursor_position(), Some(before));
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground_before);
}

#[test]
fn cross_child_drag_refuses_before_first_pointer_message() {
    let _lock = TEST_LOCK.lock().unwrap();
    let fixture = Fixture::new();
    let error = send_background_drag(
        &fixture.window(),
        DragParams {
            from: Point { x: 20.0, y: 20.0 },
            to: Point { x: 120.0, y: 120.0 },
            duration_ms: Some(0),
            drop_delay_ms: Some(0),
        },
        true,
        Deadline::after(5_000).unwrap(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgs);
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    assert!(DRAG_EVENTS.lock().unwrap().is_empty());
}
