use std::ptr::null_mut;
use std::sync::Mutex;

use agent_desktop_core::{Deadline, DeliverySemantics, ErrorCode};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetCursorPos,
    GetForegroundWindow, SetWindowLongPtrW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WS_CHILD,
    WS_EX_NOACTIVATE, WS_POPUP, WS_VISIBLE,
};

use super::*;

static EVENTS: Mutex<Vec<(u32, usize, isize)>> = Mutex::new(Vec::new());
static TEST_LOCK: Mutex<()> = Mutex::new(());

unsafe extern "system" fn record_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(message, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP) {
        EVENTS.lock().unwrap().push((message, wparam, lparam));
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

struct Fixture {
    root: HWND,
    child: HWND,
    unrelated: HWND,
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
                120,
                120,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        assert!(!root.is_null());
        let child = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                null_mut(),
                WS_CHILD | WS_VISIBLE,
                10,
                10,
                50,
                50,
                root,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        assert!(!child.is_null());
        let unrelated = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                class.as_ptr(),
                null_mut(),
                WS_POPUP,
                -4500,
                -4500,
                80,
                80,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        assert!(!unrelated.is_null());
        let previous =
            unsafe { SetWindowLongPtrW(child, GWLP_WNDPROC, record_message as usize as isize) };
        assert_ne!(previous, 0);
        EVENTS.lock().unwrap().clear();
        Self {
            root,
            child,
            unrelated,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.unrelated);
            DestroyWindow(self.root);
        }
    }
}

fn deadline() -> Deadline {
    Deadline::after(5_000).unwrap()
}

fn point(x: i32, y: i32) -> POINT {
    POINT { x, y }
}

fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

#[test]
fn sender_preserves_message_order_and_button_state_without_moving_system_pointer() {
    let _test_lock = TEST_LOCK.lock().unwrap();
    let fixture = Fixture::new();
    let cursor_before = cursor_position();
    let foreground_before = unsafe { GetForegroundWindow() };
    let mut sender = MenuPointer::new(fixture.root).unwrap();
    sender
        .move_to(fixture.child, point(10, 12), deadline())
        .unwrap();
    sender
        .left_down(fixture.child, point(10, 12), deadline())
        .unwrap();
    sender
        .move_to(fixture.child, point(11, 13), deadline())
        .unwrap();
    sender
        .left_up(fixture.child, point(11, 13), deadline())
        .unwrap();
    drop(sender);
    assert_eq!(
        *EVENTS.lock().unwrap(),
        vec![
            (WM_MOUSEMOVE, 0, 12 << 16 | 10),
            (WM_LBUTTONDOWN, MK_LBUTTON, 12 << 16 | 10),
            (WM_MOUSEMOVE, MK_LBUTTON, 13 << 16 | 11),
            (WM_LBUTTONUP, 0, 13 << 16 | 11),
        ]
    );
    if let Some(before) = cursor_before {
        assert_eq!(cursor_position(), Some(before));
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground_before);
}

#[test]
fn drop_releases_held_button_once_and_refuses_another_window() {
    let _test_lock = TEST_LOCK.lock().unwrap();
    let fixture = Fixture::new();
    let mut sender = MenuPointer::new(fixture.root).unwrap();
    let error = sender
        .move_to(fixture.unrelated, point(10, 12), deadline())
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StaleRef);
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    sender
        .left_down(fixture.child, point(9, 7), deadline())
        .unwrap();
    let error = sender
        .move_to(fixture.unrelated, point(10, 12), deadline())
        .unwrap_err();
    assert_eq!(error.disposition, DeliverySemantics::delivered_unverified());
    drop(sender);
    assert_eq!(
        *EVENTS.lock().unwrap(),
        vec![
            (WM_LBUTTONDOWN, MK_LBUTTON, 7 << 16 | 9),
            (WM_LBUTTONUP, 0, 7 << 16 | 9),
        ]
    );
}
