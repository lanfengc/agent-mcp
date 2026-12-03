use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use agent_desktop_core::{Point, WindowFilter};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, GetCursorPos,
    GetForegroundWindow, HTCLIENT, HTTRANSPARENT, MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW,
    SW_SHOWNOACTIVATE, SetWindowLongPtrW, ShowWindow, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_NCHITTEST, WM_RBUTTONDOWN, WM_RBUTTONUP, WS_CHILD, WS_EX_NOACTIVATE,
    WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use super::*;
use crate::system::window::window_ops::list_windows_live;

static TARGET_HWND: AtomicUsize = AtomicUsize::new(0);
static MOVES_RECEIVED: AtomicU32 = AtomicU32::new(0);
static HOVERS_RECEIVED: AtomicU32 = AtomicU32::new(0);

fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

#[test]
fn background_move_reaches_nested_receiver_without_click_or_cursor_motion() {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "agent-desktop move fixture\0".encode_utf16().collect();
    let root = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            -4300,
            -4300,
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
    let child_at = |parent, x, y, extended| unsafe {
        CreateWindowExW(
            extended,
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
    let container = child_at(root, 4, 145, 0);
    let control = child_at(container, 6, 4, WS_EX_TRANSPARENT);
    assert!(!container.is_null() && !control.is_null());
    unsafe {
        SetWindowLongPtrW(
            container,
            GWLP_WNDPROC,
            accepting_hit_test as usize as isize,
        )
    };
    unsafe { SetWindowLongPtrW(control, GWLP_WNDPROC, accepting_hit_test as usize as isize) };
    let overlay = child_at(container, 6, 4, WS_EX_TRANSPARENT);
    assert!(!overlay.is_null());
    unsafe {
        SetWindowLongPtrW(
            overlay,
            GWLP_WNDPROC,
            transparent_hit_test as usize as isize,
        )
    };
    let window = list_windows_live(&WindowFilter::default(), Deadline::after(5_000).unwrap())
        .unwrap()
        .into_iter()
        .find(|window| window.id == window_id(root))
        .unwrap();
    let cursor_before = cursor_position();
    let foreground_before = unsafe { GetForegroundWindow() };
    let report = post_background_move(
        &window,
        Point { x: 13.0, y: 152.0 },
        true,
        Deadline::after(5_000).unwrap(),
    )
    .unwrap();
    assert_eq!(
        report.result.details.unwrap()["target_hwnd"],
        window_id(control),
        "root={}, container={}, overlay={}",
        window_id(root),
        window_id(container),
        window_id(overlay)
    );
    let mut message = MSG::default();
    assert_ne!(
        unsafe { PeekMessageW(&mut message, control, WM_MOUSEMOVE, WM_MOUSEMOVE, PM_REMOVE) },
        0
    );
    assert_eq!(message.hwnd, control);
    assert_eq!(message.lParam, pack_point(POINT { x: 3, y: 3 }).unwrap());
    TARGET_HWND.store(control as usize, Ordering::SeqCst);
    MOVES_RECEIVED.store(0, Ordering::SeqCst);
    HOVERS_RECEIVED.store(0, Ordering::SeqCst);
    let hover = post_background_hover(
        &window,
        Point { x: 13.0, y: 152.0 },
        BackgroundHoverOptions {
            client: true,
            duration_ms: Some(1),
        },
        Deadline::after(5_000).unwrap(),
    )
    .unwrap();
    assert_eq!(
        hover.result.details.unwrap()["target_hwnd"],
        window_id(control)
    );
    assert_eq!(MOVES_RECEIVED.load(Ordering::SeqCst), 1);
    assert_eq!(HOVERS_RECEIVED.load(Ordering::SeqCst), 1);
    for (first, last) in [
        (WM_LBUTTONDOWN, WM_LBUTTONUP),
        (WM_RBUTTONDOWN, WM_RBUTTONUP),
        (WM_MBUTTONDOWN, WM_MBUTTONUP),
    ] {
        assert_eq!(
            unsafe { PeekMessageW(&mut message, control, first, last, PM_NOREMOVE) },
            0
        );
    }
    if let Some(before) = cursor_before {
        assert_eq!(cursor_position(), Some(before));
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground_before);
    TARGET_HWND.store(0, Ordering::SeqCst);
    unsafe { DestroyWindow(root) };
}

unsafe extern "system" fn transparent_hit_test(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == WM_NCHITTEST {
        return HTTRANSPARENT as isize;
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

unsafe extern "system" fn accepting_hit_test(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == WM_NCHITTEST {
        return HTCLIENT as isize;
    }
    if hwnd as usize == TARGET_HWND.load(Ordering::SeqCst) {
        if message == WM_MOUSEMOVE {
            MOVES_RECEIVED.fetch_add(1, Ordering::SeqCst);
        } else if message == WM_MOUSEHOVER {
            HOVERS_RECEIVED.fetch_add(1, Ordering::SeqCst);
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
