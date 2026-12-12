use super::{HWND, ensure_available, window_id};
use agent_desktop_core::{DeliverySemantics, ErrorCode};
use std::ptr::{null, null_mut};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_POPUP,
};

#[test]
fn a_destroyed_target_cannot_receive_input() {
    let err = ensure_available(null_mut()).unwrap_err();
    assert_eq!(err.code, ErrorCode::StaleRef);
    assert_eq!(err.disposition, DeliverySemantics::not_delivered());
}

struct TestWindow(HWND);

impl TestWindow {
    fn create(owner: HWND) -> Self {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                class.as_ptr(),
                null(),
                WS_POPUP,
                -4200,
                -4200,
                80,
                60,
                owner,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!hwnd.is_null());
        Self(hwnd)
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

#[test]
fn disabled_target_reports_a_visible_owned_popup_without_redirecting_input() {
    let owner = TestWindow::create(null_mut());
    assert!(ensure_available(owner.0).is_ok());
    unsafe { EnableWindow(owner.0, 0) };
    let err = ensure_available(owner.0).unwrap_err();
    assert_eq!(err.details.unwrap()["kind"], "window_disabled");
    let dialog = TestWindow::create(owner.0);
    unsafe { ShowWindow(dialog.0, SW_SHOWNOACTIVATE) };
    let err = ensure_available(owner.0).unwrap_err();
    assert_eq!(err.disposition, DeliverySemantics::not_delivered());
    let details = err.details.unwrap();
    assert_eq!(details["kind"], "blocking_popup");
    assert_eq!(details["blocking_window_id"], window_id(dialog.0));
}
