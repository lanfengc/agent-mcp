use std::time::Duration;

use agent_desktop_core::{
    ActionResult, ActionStep, AdapterError, Deadline, DeliverySemantics, DragParams, ErrorCode,
    OperationReport, OperationTarget, Point, WindowInfo,
};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;

use crate::system::window::window_ops::{parse_handle, window_id};

use super::menu_pointer::MenuPointer;
use super::mouse_background::{native_failure, point_to_native};
use super::mouse_move_background::resolve_move_target;

const DEFAULT_DURATION_MS: u64 = 300;
const DEFAULT_DROP_DELAY_MS: u64 = 500;
const PICKUP_SETTLE_MS: u64 = 50;
const STEP_MS: u64 = 16;
const RELEASE_RESERVE_MS: u64 = 300;

pub(crate) fn send_background_drag(
    window: &WindowInfo,
    params: DragParams,
    client: bool,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    params.validate(deadline)?;
    let start = resolve_move_target(window, &params.from, client, deadline)?;
    let end = resolve_move_target(window, &params.to, client, deadline)?;
    if start.receiver != end.receiver || start.verified.bounds != end.verified.bounds {
        return Err(AdapterError::new(
            ErrorCode::InvalidArgs,
            "Background drag endpoints must remain in one receiver HWND and stable window bounds",
        )
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let duration_ms = params.duration_ms.unwrap_or(DEFAULT_DURATION_MS);
    let drop_delay_ms = params.drop_delay_ms.unwrap_or(DEFAULT_DROP_DELAY_MS);
    let required_ms = PICKUP_SETTLE_MS
        .saturating_mul(2)
        .saturating_add(duration_ms)
        .saturating_add(drop_delay_ms)
        .saturating_add(RELEASE_RESERVE_MS);
    if deadline.remaining_ms() <= required_ms {
        return Err(AdapterError::timeout(
            "Background drag cannot complete within the remaining deadline",
        )
        .with_details(serde_json::json!({
            "required_ms": required_ms,
            "remaining_ms": deadline.remaining_ms(),
        }))
        .with_disposition(DeliverySemantics::not_delivered()));
    }
    let root = parse_handle(&start.verified.id);
    let mut pointer = MenuPointer::new(root)?;
    pointer.move_to(start.receiver, start.client, deadline)?;
    sleep_after_delivery(deadline, PICKUP_SETTLE_MS)?;
    let fresh_start =
        resolve_move_target(window, &params.from, client, deadline).map_err(delivered_timeout)?;
    if fresh_start.receiver != start.receiver
        || fresh_start.client.x != start.client.x
        || fresh_start.client.y != start.client.y
        || fresh_start.verified.bounds != start.verified.bounds
    {
        return Err(AdapterError::new(
            ErrorCode::StaleRef,
            "The drag pickup receiver changed after the initial move",
        )
        .with_disposition(DeliverySemantics::delivered_unverified()));
    }
    pointer.left_down(start.receiver, start.client, deadline)?;
    sleep_after_delivery(deadline, PICKUP_SETTLE_MS)?;
    let steps = duration_ms.div_ceil(STEP_MS).max(1);
    let step_delay = Duration::from_secs_f64(duration_ms as f64 / steps as f64 / 1_000.0);
    for index in 1..=steps {
        let progress = index as f64 / steps as f64;
        let screen = interpolate(start.screen, end.screen, progress);
        let client_point = receiver_client_point(start.receiver, &screen)?;
        pointer.move_to(start.receiver, client_point, deadline)?;
        if !step_delay.is_zero() {
            super::sleep_bounded(deadline, step_delay).map_err(delivered_timeout)?;
        }
    }
    if drop_delay_ms > 0 {
        super::sleep_bounded(deadline, Duration::from_millis(drop_delay_ms))
            .map_err(delivered_timeout)?;
    }
    pointer.left_up(start.receiver, end.client, deadline)?;
    Ok(OperationReport::new(
        ActionResult::delivered_unverified("drag")
            .with_steps(vec![
                ActionStep::succeeded("send_message_drag").with_verified(false),
            ])
            .with_details(serde_json::json!({
                "method": "SendMessageTimeout",
                "background": true,
                "target_hwnd": window_id(start.receiver),
                "from_client_x": start.client.x,
                "from_client_y": start.client.y,
                "to_client_x": end.client.x,
                "to_client_y": end.client.y,
                "duration_ms": duration_ms,
                "drop_delay_ms": drop_delay_ms,
            })),
        OperationTarget::for_window(&start.verified)?,
    ))
}

fn interpolate(from: POINT, to: POINT, progress: f64) -> Point {
    Point {
        x: f64::from(from.x) + f64::from(to.x - from.x) * progress,
        y: f64::from(from.y) + f64::from(to.y - from.y) * progress,
    }
}

fn receiver_client_point(
    receiver: windows_sys::Win32::Foundation::HWND,
    screen: &Point,
) -> Result<POINT, AdapterError> {
    let mut point = point_to_native(screen)?;
    if unsafe { ScreenToClient(receiver, &mut point) } == 0 {
        return Err(
            native_failure("ScreenToClient failed during background drag")
                .with_disposition(DeliverySemantics::delivered_unverified()),
        );
    }
    Ok(point)
}

fn sleep_after_delivery(deadline: Deadline, duration_ms: u64) -> Result<(), AdapterError> {
    super::sleep_bounded(deadline, Duration::from_millis(duration_ms)).map_err(delivered_timeout)
}

fn delivered_timeout(error: AdapterError) -> AdapterError {
    error.with_disposition(DeliverySemantics::delivered_unverified())
}

#[cfg(test)]
#[path = "mouse_drag_background_tests.rs"]
mod tests;
