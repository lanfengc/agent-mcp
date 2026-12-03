use std::sync::mpsc;
use std::time::Duration;

use agent_desktop_core::{KeyCombo, Modifier};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostThreadMessageW,
    TranslateMessage, WM_QUIT,
};

use super::*;

#[test]
fn named_keys_are_supported_and_chords_are_refused() {
    assert_eq!(supported_key("return", true).unwrap(), 0x0d);
    assert_eq!(supported_key("left", true).unwrap(), 0x25);
    assert_eq!(supported_key("f12", true).unwrap(), 0x7b);
    assert!(supported_key("a", true).is_err());
    assert!(supported_key("return", false).is_err());
    let combo = KeyCombo {
        key: "return".into(),
        modifiers: vec![Modifier::Ctrl],
    };
    assert!(supported_key(&combo.key, combo.modifiers.is_empty()).is_err());
}

#[test]
fn invalid_text_is_rejected_before_window_resolution() {
    let window = WindowInfo {
        id: "w-0".into(),
        title: String::new(),
        app: String::new(),
        pid: agent_desktop_core::ProcessId::new(1),
        process_instance: None,
        bounds: None,
        state: agent_desktop_core::WindowState::default(),
    };
    for text in [String::new(), String::from("a\0b"), "x".repeat(10_001)] {
        let error = type_for_window_background(
            &window,
            &text,
            None,
            agent_desktop_core::Deadline::after(5_000).unwrap(),
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgs);
    }
}

#[test]
fn posts_key_down_and_up_to_an_owned_message_window() {
    let (ready_tx, ready_rx) = mpsc::channel();
    let (message_tx, message_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let class = "STATIC\0".encode_utf16().collect::<Vec<_>>();
        let name = "Background key receiver\0"
            .encode_utf16()
            .collect::<Vec<_>>();
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                name.as_ptr(),
                0,
                0,
                0,
                1,
                1,
                -3isize as HWND,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        let thread_id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        ready_tx.send((window as isize, thread_id)).unwrap();
        let mut message = MSG::default();
        while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
            if message.hwnd == window && matches!(message.message, WM_KEYDOWN | WM_KEYUP | WM_CHAR)
            {
                message_tx.send((message.message, message.wParam)).unwrap();
            }
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        unsafe { DestroyWindow(window) };
    });
    let (window, thread_id) = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_ne!(window, 0);
    let window = window as HWND;
    let receiver_id = window_id(window);
    assert_eq!(
        keyboard_receiver(window, Some(&receiver_id), true).unwrap(),
        window
    );
    assert!(keyboard_receiver(window, Some("w-0"), true).is_err());
    assert!(keyboard_receiver(window, None, true).is_err());
    post_key_message(window, WM_KEYDOWN, 0x0d, 1, false).unwrap();
    post_key_message(window, WM_KEYUP, 0x0d, 1isize << 31, true).unwrap();
    assert_eq!(
        message_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        (WM_KEYDOWN, 0x0d)
    );
    assert_eq!(
        message_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        (WM_KEYUP, 0x0d)
    );
    assert_eq!(
        message_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        (WM_CHAR, 0x0d)
    );
    let units = "A中😀".encode_utf16().collect::<Vec<_>>();
    post_utf16_to_receiver(
        window,
        &units,
        agent_desktop_core::Deadline::after(5_000).unwrap(),
    )
    .unwrap();
    for unit in units {
        assert_eq!(
            message_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            (WM_CHAR, usize::from(unit))
        );
    }
    assert_ne!(unsafe { PostThreadMessageW(thread_id, WM_QUIT, 0, 0) }, 0);
    worker.join().unwrap();
}
