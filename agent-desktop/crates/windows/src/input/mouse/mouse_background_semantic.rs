//! UI Automation invocation used by `--semantic` background clicks.

use agent_desktop_core::{
    ActionResult, ActionStep, AdapterError, Deadline, DeliverySemantics, OperationReport, Point,
    WindowInfo,
};

use super::menu_pointer::MenuPointer;
use super::mouse_move_background::hover_target_and_client_point;
use crate::input::mouse::mouse_background::{CLICK_GAP, point_to_native};
use crate::system::window::window_ops::parse_handle;

const SEMANTIC_MAX_DEPTH: u8 = 16;

pub(super) fn click_hit_receiver(
    window: &WindowInfo,
    point: &Point,
    count: u32,
    restored: bool,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    use crate::system::window::window_identity::WindowIdentityEvidence;
    use crate::system::window::window_ops::window_id;
    use std::time::Duration;

    let root = parse_handle(&window.id);
    let evidence = WindowIdentityEvidence::from_info(root, window).ok_or_else(|| {
        super::mouse_background::invalid_target("The window has no process-instance evidence")
    })?;
    evidence.verify_stored()?;
    let (receiver, client) = hover_target_and_client_point(root, point, deadline)?;
    let mut pointer = MenuPointer::new(root)?;
    pointer.move_to(receiver, client, deadline)?;
    let sequence = (|| -> Result<(), AdapterError> {
        std::thread::sleep(deadline.remaining_slice(Duration::from_millis(50))?);
        for index in 0..count {
            if index > 0 {
                std::thread::sleep(deadline.remaining_slice(CLICK_GAP)?);
            }
            evidence.verify_stored()?;
            let (hit, current) = hover_target_and_client_point(root, point, deadline)?;
            if hit != receiver || current.x != client.x || current.y != client.y {
                return Err(AdapterError::new(
                    agent_desktop_core::ErrorCode::StaleRef,
                    "The click target changed after the background move",
                ));
            }
            pointer.left_click(receiver, client, Duration::from_millis(105), deadline)?;
        }
        Ok(())
    })();
    sequence.map_err(|error| error.with_disposition(DeliverySemantics::uncertain()))?;
    Ok(OperationReport::new(
        ActionResult::delivered_unverified("mouse-click")
            .with_steps(vec![ActionStep::succeeded("send_message_click").with_verified(false)])
            .with_details(serde_json::json!({
                "method": "SendMessageTimeoutW", "background": true, "target_hwnd": window_id(receiver),
                "client_x": client.x, "client_y": client.y, "count": count, "button_hold_ms": 105,
                "window_was_minimized": restored, "restored_for_click": restored,
                "cursor_fallback": false, "semantic_requested": true
            })),
        agent_desktop_core::OperationTarget::for_window(window)?,
    ))
}

/// Invokes the UI Automation element under `point` instead of posting mouse
/// messages. The element is found inside the target window's own UIA subtree,
/// never with the global `ElementFromPoint`, so another window covering the
/// target cannot redirect the click and the target need not hold focus.
/// Returns `false` when nothing under the point offers `InvokePattern`, so
/// the caller can fall back to a message click.
pub(super) fn semantic_invoke(
    window: &WindowInfo,
    point: &Point,
    count: u32,
    deadline: Deadline,
) -> Result<bool, AdapterError> {
    let client = crate::tree::automation::automation_client()?;
    let walker = client
        .get_control_view_walker()
        .map_err(|error| crate::tree::automation::uia_error(&error, "read the UIA control view"))?;
    let native = point_to_native(point)?;
    let native_point = (native.x, native.y);
    let handle = parse_handle(&window.id);
    let root = match crate::tree::automation::root_from_hwnd(handle as isize, deadline) {
        Ok(root) => root.0,
        Err(error) => {
            tracing::debug!(error = %error, "semantic click: the target UIA root could not be read");
            return Ok(false);
        }
    };
    let Some(pattern) = invokable_at(&walker, &root, native_point, 0, deadline)? else {
        return Ok(false);
    };
    for click_index in 0..count {
        if click_index != 0 {
            crate::input::mouse::sleep_bounded(deadline, CLICK_GAP)
                .map_err(|e| e.with_disposition(DeliverySemantics::uncertain()))?;
        }
        crate::system::background::check_target(handle).map_err(|error| {
            if click_index == 0 {
                error
            } else {
                error.with_disposition(DeliverySemantics::uncertain())
            }
        })?;
        pattern.invoke().map_err(|error| {
            crate::tree::automation::uia_error(
                &error,
                "InvokePattern.Invoke failed for a semantic click",
            )
            .with_disposition(DeliverySemantics::uncertain())
        })?;
    }
    Ok(true)
}

fn invokable_at(
    walker: &uiautomation::UITreeWalker,
    element: &uiautomation::UIElement,
    point: (i32, i32),
    depth: u8,
    deadline: Deadline,
) -> Result<Option<uiautomation::patterns::UIInvokePattern>, AdapterError> {
    deadline.ensure_remaining()?;
    if depth < SEMANTIC_MAX_DEPTH
        && let Some(children) = walker.get_children(element)
    {
        for child in children {
            deadline.ensure_remaining()?;
            let Ok(rect) = child.get_bounding_rectangle() else {
                continue;
            };
            if point.0 >= rect.get_left()
                && point.0 < rect.get_right()
                && point.1 >= rect.get_top()
                && point.1 < rect.get_bottom()
            {
                if let Some(pattern) = invokable_at(walker, &child, point, depth + 1, deadline)? {
                    return Ok(Some(pattern));
                }
                break;
            }
        }
    }
    Ok(element
        .get_pattern::<uiautomation::patterns::UIInvokePattern>()
        .ok())
}

pub(super) fn semantic_report(
    window: &WindowInfo,
    count: u32,
) -> Result<OperationReport, AdapterError> {
    let target = agent_desktop_core::OperationTarget::for_window(window)?;
    let step = ActionStep::succeeded("InvokePattern.Invoke").with_verified(false);
    Ok(OperationReport::new(
        ActionResult::delivered_unverified("mouse-click")
            .with_steps(vec![step])
            .with_details(serde_json::json!({
                "method": "UIA.Invoke",
                "background": true,
                "count": count,
                "semantic": true,
            })),
        target,
    ))
}
