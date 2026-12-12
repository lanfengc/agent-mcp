use std::time::Duration;

use agent_desktop_core::{
    ActionResult, ActionStep, AdapterError, BackgroundHoverOptions, Deadline, DeliverySemantics,
    ErrorCode, OperationReport, OperationTarget, Point, WindowInfo,
};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::UI::Controls::WM_MOUSEHOVER;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GW_CHILD, GW_HWNDNEXT, GetWindow, HTERROR, HTNOWHERE, HTTRANSPARENT, IsChild, IsIconic,
    IsWindowVisible, SMTO_ABORTIFHUNG, SMTO_BLOCK, SPI_GETMOUSEHOVERTIME, SendMessageTimeoutW,
    SystemParametersInfoW, WM_MOUSEMOVE, WM_NCHITTEST,
};

use crate::system::window::window_ops::{parse_handle, window_id};
use crate::system::window::window_resolve::resolve_background_window;

use super::mouse_background::{
    ensure_client_point, invalid_target, native_failure, pack_point, point_to_native, post_message,
};

pub(crate) fn post_background_move(
    window: &WindowInfo,
    point: Point,
    client_coordinates: bool,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    let target = resolve_move_target(window, &point, client_coordinates, deadline)?;
    deadline.ensure_remaining()?;
    post_message(target.receiver, WM_MOUSEMOVE, 0, pack_point(target.client)?)?;
    let result = ActionResult::delivered_unverified("mouse-move")
        .with_steps(vec![
            ActionStep::succeeded("post_message_move").with_verified(false),
        ])
        .with_details(serde_json::json!({
            "method": "PostMessage",
            "background": true,
            "target_hwnd": window_id(target.receiver),
            "client_x": target.client.x,
            "client_y": target.client.y,
        }));
    Ok(OperationReport::new(
        result,
        OperationTarget::for_window(&target.verified)?,
    ))
}

pub(crate) fn post_background_hover(
    window: &WindowInfo,
    point: Point,
    options: BackgroundHoverOptions,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    let initial = resolve_move_target(window, &point, options.client, deadline)?;
    let output_target = OperationTarget::for_window(&initial.verified)?;
    send_hover_message(
        initial.receiver,
        WM_MOUSEMOVE,
        pack_point(initial.client)?,
        deadline,
        false,
    )?;
    let delay_ms = options
        .duration_ms
        .unwrap_or_else(system_hover_delay_ms)
        .min(5_000);
    super::sleep_bounded(deadline, Duration::from_millis(delay_ms))
        .map_err(|error| error.with_disposition(DeliverySemantics::delivered_unverified()))?;
    let current = resolve_move_target(window, &point, options.client, deadline)
        .map_err(|error| error.with_disposition(DeliverySemantics::delivered_unverified()))?;
    if current.receiver != initial.receiver
        || current.client.x != initial.client.x
        || current.client.y != initial.client.y
    {
        return Err(changed_hover_receiver());
    }
    let lparam = pack_point(current.client)
        .map_err(|error| error.with_disposition(DeliverySemantics::delivered_unverified()))?;
    send_hover_message(current.receiver, WM_MOUSEHOVER, lparam, deadline, true)?;
    let result = ActionResult::delivered_unverified("hover")
        .with_steps(vec![
            ActionStep::succeeded("send_message_move").with_verified(false),
            ActionStep::succeeded("send_message_hover").with_verified(false),
        ])
        .with_details(serde_json::json!({
            "method": "SendMessageTimeout",
            "background": true,
            "target_hwnd": window_id(current.receiver),
            "client_x": current.client.x,
            "client_y": current.client.y,
            "hover_delay_ms": delay_ms,
        }));
    Ok(OperationReport::new(result, output_target))
}

pub(super) struct MoveTarget {
    pub(super) verified: WindowInfo,
    pub(super) receiver: HWND,
    pub(super) client: POINT,
    pub(super) screen: POINT,
}

pub(super) fn resolve_move_target(
    window: &WindowInfo,
    point: &Point,
    client_coordinates: bool,
    deadline: Deadline,
) -> Result<MoveTarget, AdapterError> {
    deadline.ensure_remaining()?;
    point.validate()?;
    let verified = resolve_background_window(window, deadline)?;
    if !client_coordinates && window.bounds.is_some() && window.bounds != verified.bounds {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "The target window moved or resized before dispatch",
        )
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let parent = parse_handle(&verified.id);
    if parent.is_null() {
        return Err(invalid_target(
            "The window id is not a Windows HWND-shaped id",
        ));
    }
    if unsafe { IsIconic(parent) } != 0 {
        return Err(AdapterError::new(
            ErrorCode::InvalidArgs,
            "Cannot send pointer input to a minimized window",
        )
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let screen = screen_point(parent, point, client_coordinates)?;
    let (receiver, client) = hover_target_and_client_point(parent, &screen, deadline)?;
    if receiver != parent && unsafe { IsChild(parent, receiver) } == 0 {
        return Err(native_failure(
            "The pointer receiver left the target window",
        ));
    }
    Ok(MoveTarget {
        verified,
        receiver,
        client,
        screen: point_to_native(&screen)?,
    })
}

fn send_hover_message(
    receiver: HWND,
    message: u32,
    lparam: isize,
    deadline: Deadline,
    delivered_move: bool,
) -> Result<(), AdapterError> {
    deadline.ensure_remaining().map_err(|error| {
        error.with_disposition(if delivered_move {
            DeliverySemantics::delivered_unverified()
        } else {
            DeliverySemantics::not_delivered()
        })
    })?;
    let timeout_ms = deadline.remaining_ms().clamp(1, 1_000) as u32;
    let mut result = 0usize;
    if unsafe {
        SendMessageTimeoutW(
            receiver,
            message,
            0,
            lparam,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            timeout_ms,
            &mut result,
        )
    } != 0
    {
        return Ok(());
    }
    let native_error = unsafe { GetLastError() };
    let denied = native_error == ERROR_ACCESS_DENIED;
    Err(AdapterError::new(
        if denied {
            ErrorCode::PermDenied
        } else {
            ErrorCode::Timeout
        },
        "The target did not complete the background hover message",
    )
    .with_details(serde_json::json!({
        "win32_error": native_error,
        "message": message,
        "target_hwnd": window_id(receiver),
    }))
    .with_disposition(if delivered_move {
        DeliverySemantics::delivered_unverified()
    } else if denied {
        DeliverySemantics::not_delivered()
    } else {
        DeliverySemantics::uncertain()
    }))
}

fn screen_point(
    parent: HWND,
    point: &Point,
    client_coordinates: bool,
) -> Result<Point, AdapterError> {
    if !client_coordinates {
        return Ok(point.clone());
    }
    let mut client = point_to_native(point)?;
    ensure_client_point(parent, client)?;
    if unsafe { ClientToScreen(parent, &mut client) } == 0 {
        return Err(native_failure(
            "ClientToScreen failed for the target window",
        ));
    }
    Ok(Point {
        x: f64::from(client.x),
        y: f64::from(client.y),
    })
}

fn system_hover_delay_ms() -> u64 {
    let mut value = 0u32;
    if unsafe {
        SystemParametersInfoW(
            SPI_GETMOUSEHOVERTIME,
            0,
            &mut value as *mut u32 as *mut std::ffi::c_void,
            0,
        )
    } == 0
    {
        return 400;
    }
    u64::from(value).clamp(1, 5_000)
}

fn changed_hover_receiver() -> AdapterError {
    AdapterError::new(
        ErrorCode::StaleRef,
        "The hover receiver or point changed after the move message",
    )
    .with_disposition(DeliverySemantics::delivered_unverified())
}

pub(super) fn hover_target_and_client_point(
    parent: HWND,
    point: &Point,
    deadline: Deadline,
) -> Result<(HWND, POINT), AdapterError> {
    let screen = point_to_native(point)?;
    let hit_lparam = pack_point(screen)?;
    let mut target = parent;
    loop {
        deadline.ensure_remaining()?;
        let mut client = screen;
        if unsafe { ScreenToClient(target, &mut client) } == 0 {
            return Err(native_failure("ScreenToClient failed for the move target"));
        }
        ensure_client_point(target, client)?;
        let mut child = unsafe { GetWindow(target, GW_CHILD) };
        let mut next_target = std::ptr::null_mut();
        while !child.is_null() {
            deadline.ensure_remaining()?;
            let mut child_client = screen;
            let in_client = unsafe { ScreenToClient(child, &mut child_client) } != 0
                && ensure_client_point(child, child_client).is_ok();
            if in_client
                && unsafe { IsWindowVisible(child) } != 0
                && unsafe { IsWindowEnabled(child) } != 0
                && hittest_receives_move(child, hit_lparam, deadline)?
            {
                next_target = child;
                break;
            }
            child = unsafe { GetWindow(child, GW_HWNDNEXT) };
        }
        if next_target.is_null() {
            return Ok((target, client));
        }
        target = next_target;
    }
}

fn hittest_receives_move(
    child: HWND,
    lparam: isize,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    deadline.ensure_remaining()?;
    let timeout_ms = deadline.remaining_ms().clamp(1, 100) as u32;
    let mut result = 0usize;
    if unsafe {
        SendMessageTimeoutW(
            child,
            WM_NCHITTEST,
            0,
            lparam,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            timeout_ms,
            &mut result,
        )
    } == 0
    {
        return Err(native_failure(
            "The child window did not answer WM_NCHITTEST",
        ));
    }
    let hit = result as isize as i32;
    Ok(hit != HTTRANSPARENT && hit != HTNOWHERE as i32 && hit != HTERROR)
}

#[cfg(test)]
#[path = "mouse_move_background_tests.rs"]
mod tests;
