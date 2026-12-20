//! Background coordinate clicks delivered as window messages.

use std::time::Duration;

use agent_desktop_core::{
    ActionResult, ActionStep, AdapterError, BackgroundClickOptions, Deadline, DeliverySemantics,
    ErrorCode, MouseButton, OperationReport, OperationTarget, Point, WindowInfo,
    validate_mouse_click_count,
};

use crate::system::window::window_resolve::resolve_background_window;
use crate::system::window::{window_input, window_ops::parse_handle};

pub(super) const CLICK_GAP: Duration = Duration::from_millis(100);
const RESTORE_SETTLE: Duration = Duration::from_millis(120);
const CURSOR_SETTLE: Duration = Duration::from_millis(30);
const CURSOR_RELEASE_SETTLE: Duration = Duration::from_millis(200);
const MK_LBUTTON: usize = 0x0001;
const MK_RBUTTON: usize = 0x0002;
const MK_MBUTTON: usize = 0x0010;

pub(crate) fn post_background_click(
    window: &WindowInfo,
    point: Point,
    options: BackgroundClickOptions,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    deadline.ensure_remaining()?;
    point.validate()?;
    validate_mouse_click_count(options.count)?;
    let verified = if options.restore_minimized {
        resolve_background_window(window, deadline)?
    } else {
        window_input::prepare(window, deadline)?
    };
    let still_minimized = unsafe { IsIconic(parse_handle(&verified.id)) } != 0;
    let was_minimized = window.state.minimized == Some(true) || still_minimized;
    if !options.client && window.bounds.is_some() && window.bounds != verified.bounds {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "The target window moved or resized before dispatch",
        )
        .with_suggestion("Refresh the window observation and its coordinates.")
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let parent = parse_handle(&verified.id);
    if parent.is_null() {
        return Err(invalid_target(
            "The window id is not a Windows HWND-shaped id",
        ));
    }
    let _restored = if still_minimized && options.restore_minimized {
        Some(RestoreGuard::restore(&verified, parent, deadline)?)
    } else {
        None
    };
    let screen_point = if options.client {
        let mut client = point_to_native(&point)?;
        ensure_client_point(parent, client)?;
        if unsafe { ClientToScreen(parent, &mut client) } == 0 {
            return Err(native_failure(
                "ClientToScreen failed for the target window",
            ));
        }
        Point {
            x: f64::from(client.x),
            y: f64::from(client.y),
        }
    } else {
        point
    };
    let (receiver, client) = target_and_client_point(parent, &screen_point, deadline)?;
    let lparam = pack_point(client)?;
    if options.semantic {
        if super::mouse_background_semantic::semantic_invoke(
            &verified,
            &screen_point,
            options.count,
            deadline,
        )? {
            return super::mouse_background_semantic::semantic_report(&verified, options.count);
        }
        if !options.cursor_fallback {
            return super::mouse_background_semantic::click_hit_receiver(
                &verified,
                &screen_point,
                options.count,
                was_minimized,
                deadline,
            );
        }
    }
    let _cursor = if options.cursor_fallback {
        Some(CursorGuard::aim(&screen_point)?)
    } else {
        None
    };
    let (down, up, down_state) = button_messages(&options.button);
    let mut started = false;
    let delivered = (|| -> Result<(), AdapterError> {
        for click_index in 0..options.count {
            deadline.ensure_remaining()?;
            window_input::verify_owner(&verified, parent)?;
            crate::system::background::ensure_available(parent)?;
            if receiver != parent && unsafe { IsChild(parent, receiver) } == 0 {
                return Err(native_failure("The click receiver left the target window"));
            }
            post_message(receiver, WM_MOUSEMOVE, 0, lparam)?;
            started = true;
            post_message(receiver, down, down_state, lparam)?;
            post_message(receiver, up, 0, lparam)?;
            if click_index + 1 < options.count {
                crate::input::mouse::sleep_bounded(deadline, CLICK_GAP)?;
            }
        }
        if options.cursor_fallback {
            crate::input::mouse::sleep_bounded(deadline, CURSOR_RELEASE_SETTLE)?;
        }
        Ok(())
    })();
    if let Err(error) = delivered {
        return Err(if started {
            error.with_disposition(DeliverySemantics::uncertain())
        } else {
            error
        });
    }
    let target = OperationTarget::for_window(&verified)?;
    let step = ActionStep::succeeded("post_message_click").with_verified(false);
    Ok(OperationReport::new(
        ActionResult::delivered_unverified("mouse-click")
            .with_steps(vec![step])
            .with_details(serde_json::json!({
                "method": if options.cursor_fallback { "PostMessage+cursor" } else { "PostMessage" },
                "background": true,
                "target_hwnd": crate::system::window::window_ops::window_id(receiver),
                "client_x": client.x,
                "client_y": client.y,
                "window_was_minimized": was_minimized,
                "restored_for_click": was_minimized,
                "cursor_fallback": options.cursor_fallback,
                "semantic_requested": options.semantic,
            })),
        target,
    ))
}

struct RestoreGuard<'a> {
    window: &'a WindowInfo,
    handle: crate::system::window::window_enum::WindowHandle,
}
impl<'a> RestoreGuard<'a> {
    fn restore(
        window: &'a WindowInfo,
        handle: crate::system::window::window_enum::WindowHandle,
        deadline: Deadline,
    ) -> Result<Self, AdapterError> {
        window_input::verify_owner(window, handle)?;
        unsafe { ShowWindow(handle, SW_RESTORE) };
        let guard = Self { window, handle };
        std::thread::sleep(RESTORE_SETTLE);
        deadline.ensure_remaining()?;
        if unsafe { IsIconic(handle) } != 0 {
            return Err(native_failure(
                "The minimized target did not restore for the click",
            ));
        }
        Ok(guard)
    }
}

impl Drop for RestoreGuard<'_> {
    fn drop(&mut self) {
        if window_input::verify_owner(self.window, self.handle).is_ok() {
            unsafe { ShowWindow(self.handle, SW_MINIMIZE) };
        }
    }
}

struct CursorGuard {
    previous: POINT,
}

impl CursorGuard {
    fn aim(point: &Point) -> Result<Self, AdapterError> {
        let mut previous = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut previous) } == 0 {
            return Err(native_failure(
                "The cursor position could not be read before a fallback click",
            ));
        }
        let target = point_to_native(point)?;
        if unsafe { SetCursorPos(target.x, target.y) } == 0 {
            return Err(native_failure(
                "The cursor could not be aimed for a fallback click",
            ));
        }
        std::thread::sleep(CURSOR_SETTLE);
        Ok(Self { previous })
    }
}

impl Drop for CursorGuard {
    fn drop(&mut self) {
        unsafe { SetCursorPos(self.previous.x, self.previous.y) };
    }
}

pub(super) fn target_and_client_point(
    parent: crate::system::window::window_enum::WindowHandle,
    point: &Point,
    deadline: Deadline,
) -> Result<(crate::system::window::window_enum::WindowHandle, POINT), AdapterError> {
    let screen = point_to_native(point)?;
    let mut target = parent;
    loop {
        deadline.ensure_remaining()?;
        let mut client = screen;
        if unsafe { ScreenToClient(target, &mut client) } == 0 {
            return Err(native_failure(
                "ScreenToClient failed for the target window",
            ));
        }
        ensure_client_point(target, client)?;
        let child = unsafe {
            ChildWindowFromPointEx(
                target,
                client,
                CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
            )
        };
        if child.is_null() || child == target {
            return Ok((target, client));
        }
        target = child;
    }
}

pub(super) fn ensure_client_point(
    target: crate::system::window::window_enum::WindowHandle,
    client: POINT,
) -> Result<(), AdapterError> {
    let mut rect = RECT::default();
    if unsafe { GetClientRect(target, &mut rect) } == 0 {
        return Err(native_failure("GetClientRect failed for the target window"));
    }
    if client.x < 0 || client.y < 0 || client.x >= rect.right || client.y >= rect.bottom {
        return Err(invalid_target(
            "The click point is outside the target's client area",
        ));
    }
    Ok(())
}

pub(super) fn point_to_native(point: &Point) -> Result<POINT, AdapterError> {
    let x = point.x.round();
    let y = point.y.round();
    if x < f64::from(i32::MIN) || x > f64::from(i32::MAX) {
        return Err(invalid_target(
            "The click x coordinate is outside the native range",
        ));
    }
    if y < f64::from(i32::MIN) || y > f64::from(i32::MAX) {
        return Err(invalid_target(
            "The click y coordinate is outside the native range",
        ));
    }
    Ok(POINT {
        x: x as i32,
        y: y as i32,
    })
}

pub(super) fn pack_point(point: POINT) -> Result<isize, AdapterError> {
    let word = |axis| {
        i16::try_from(axis)
            .map(|v| u32::from(v as u16))
            .map_err(|_| {
                invalid_target("The client coordinate exceeds the signed mouse message range")
            })
    };
    Ok(((word(point.y)? << 16) | word(point.x)?) as isize)
}

pub(super) fn post_message(
    target: crate::system::window::window_enum::WindowHandle,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Result<(), AdapterError> {
    let posted = unsafe { PostMessageW(target, message, wparam, lparam) };
    if posted != 0 {
        return Ok(());
    }
    let code = unsafe { GetLastError() };
    if code == ERROR_ACCESS_DENIED {
        return Err(AdapterError::new(
            ErrorCode::PermDenied,
            "The target window refused a background pointer message",
        )
        .with_suggestion(
            "Run at the same integrity level as the target, or use an explicit foreground click",
        )
        .with_details(serde_json::json!({ "win32_error": code }))
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    Err(native_failure("PostMessageW failed for the target window")
        .with_details(serde_json::json!({ "win32_error": code })))
}

fn button_messages(button: &MouseButton) -> (u32, u32, usize) {
    match button {
        MouseButton::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, MK_LBUTTON),
        MouseButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, MK_RBUTTON),
        MouseButton::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, MK_MBUTTON),
    }
}

pub(super) fn invalid_target(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::InvalidArgs, message)
        .with_disposition(DeliverySemantics::not_delivered())
}

pub(super) fn native_failure(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::ActionFailed, message)
        .with_disposition(DeliverySemantics::not_delivered())
}

#[cfg(target_os = "windows")]
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, POINT, RECT};
#[cfg(target_os = "windows")]
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CWP_SKIPDISABLED, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, ChildWindowFromPointEx,
    GetClientRect, GetCursorPos, IsChild, IsIconic, PostMessageW, SW_MINIMIZE, SW_RESTORE,
    SetCursorPos, ShowWindow, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

#[cfg(test)]
#[path = "mouse_background_tests.rs"]
mod tests;
