use agent_desktop_core::{
    ActionResult, ActionStep, AdapterError, Deadline, DeliverySemantics, ErrorCode, MouseEvent,
    MouseEventKind, OperationReport, OperationTarget, WindowInfo,
};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, HWND};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_MOUSEHWHEEL, WM_MOUSEWHEEL,
};

use crate::system::window::window_ops::{parse_handle, window_id};

use super::menu_pointer::MenuPointer;
use super::mouse_background::{invalid_target, pack_point};
use super::mouse_move_background::resolve_move_target;
use super::{signed_chunks, wheel_lines_to_i32};

const WHEEL_DELTA: i32 = 120;

pub(crate) fn send_background_wheel(
    window: &WindowInfo,
    event: MouseEvent,
    client: bool,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    if !event.modifiers.is_empty() {
        return Err(invalid_target(
            "Background wheel does not support modifiers",
        ));
    }
    let MouseEventKind::Wheel { delta_x, delta_y } = event.kind else {
        return Err(invalid_target("Background wheel requires a wheel event"));
    };
    let vertical = signed_chunks(wheel_lines_to_i32(delta_y)?)?;
    let horizontal = signed_chunks(wheel_lines_to_i32(delta_x)?)?;
    if vertical.is_empty() && horizontal.is_empty() {
        return Err(invalid_target("Wheel delta must be non-zero"));
    }
    let target = resolve_move_target(window, &event.point, client, deadline)?;
    let root = parse_handle(&target.verified.id);
    let owner = MenuPointer::new(root)?;
    let lparam = pack_point(target.screen)?;
    let mut delivered = 0usize;
    for (message, chunks) in [(WM_MOUSEWHEEL, vertical), (WM_MOUSEHWHEEL, horizontal)] {
        for lines in chunks {
            if let Err(error) = deadline.ensure_remaining() {
                return Err(error.with_disposition(disposition(delivered)));
            }
            if !owner.owns(target.receiver) {
                return Err(AdapterError::new(
                    ErrorCode::StaleRef,
                    "The wheel receiver left the target window",
                )
                .with_disposition(disposition(delivered)));
            }
            send_wheel_message(target.receiver, message, lines, lparam, deadline, delivered)?;
            delivered += 1;
        }
    }
    Ok(OperationReport::new(
        ActionResult::delivered_unverified("mouse-wheel")
            .with_steps(vec![
                ActionStep::succeeded("send_message_wheel").with_verified(false),
            ])
            .with_details(serde_json::json!({
                "method": "SendMessageTimeout",
                "background": true,
                "target_hwnd": window_id(target.receiver),
                "screen_x": target.screen.x,
                "screen_y": target.screen.y,
                "client_x": target.client.x,
                "client_y": target.client.y,
                "wheel_messages": delivered,
                "dx": delta_x,
                "dy": delta_y,
            })),
        OperationTarget::for_window(&target.verified)?,
    ))
}

fn send_wheel_message(
    receiver: HWND,
    message: u32,
    lines: i32,
    lparam: isize,
    deadline: Deadline,
    delivered: usize,
) -> Result<(), AdapterError> {
    let delta = i16::try_from(lines * WHEEL_DELTA)
        .map_err(|_| invalid_target("Wheel message delta exceeds native range"))?;
    let wparam = usize::from(delta as u16) << 16;
    let timeout_ms = deadline.remaining_ms().clamp(1, 2_000) as u32;
    let mut result = 0usize;
    if unsafe {
        SendMessageTimeoutW(
            receiver,
            message,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            timeout_ms,
            &mut result,
        )
    } != 0
    {
        return Ok(());
    }
    let win32_error = unsafe { GetLastError() };
    let denied = win32_error == ERROR_ACCESS_DENIED;
    Err(AdapterError::new(
        if denied {
            ErrorCode::PermDenied
        } else {
            ErrorCode::Timeout
        },
        "The target did not complete the background wheel message",
    )
    .with_details(serde_json::json!({
        "method": "SendMessageTimeout",
        "message": message,
        "win32_error": win32_error,
        "wheel_messages_completed": delivered,
    }))
    .with_disposition(if denied && delivered == 0 {
        DeliverySemantics::not_delivered()
    } else {
        DeliverySemantics::uncertain()
    }))
}

fn disposition(delivered: usize) -> DeliverySemantics {
    if delivered == 0 {
        DeliverySemantics::not_delivered()
    } else {
        DeliverySemantics::delivered_unverified()
    }
}

#[cfg(test)]
#[path = "mouse_wheel_background_tests.rs"]
mod tests;
