use crate::{
    AppError, Deadline, MouseEvent, MouseEventKind, Point, adapter::PlatformAdapter,
    commands::operation_response::operation_response,
};
use serde_json::{Value, json};

pub struct BackgroundWheelArgs {
    pub window_id: String,
    pub capture_id: Option<String>,
    pub event: MouseEvent,
    pub client: bool,
    pub max_capture_age_ms: u64,
}

pub fn execute(
    args: BackgroundWheelArgs,
    adapter: &dyn PlatformAdapter,
) -> Result<Value, AppError> {
    if args.client && args.capture_id.is_some() {
        return Err(AppError::invalid_input(
            "--client and --capture-id select different coordinate spaces",
        ));
    }
    if !args.event.modifiers.is_empty() {
        return Err(AppError::invalid_input(
            "Background wheel does not support --modifiers",
        ));
    }
    let MouseEventKind::Wheel { delta_x, delta_y } = &args.event.kind else {
        return Err(AppError::invalid_input(
            "Background wheel requires wheel deltas",
        ));
    };
    let (delta_x, delta_y) = (*delta_x, *delta_y);
    if !delta_x.is_finite() || !delta_y.is_finite() || (delta_x == 0.0 && delta_y == 0.0) {
        return Err(AppError::invalid_input(
            "Background wheel requires finite, non-zero line deltas",
        ));
    }
    let deadline = Deadline::standard()?;
    let lease = super::helpers::acquire_interaction_lease(adapter)?;
    let window = super::mouse_click_background::resolve_window(&args.window_id, adapter, deadline)?;
    let point = super::mouse_click_background::resolve_point(
        args.capture_id.as_deref(),
        (args.event.point.x, args.event.point.y),
        args.max_capture_age_ms,
        &window,
        adapter,
    )?;
    let mut request = json!({ "window_id": window.id, "dx": delta_x, "dy": delta_y });
    if args.client {
        request["space"] = json!("client");
        request["client_x"] = json!(point.x);
        request["client_y"] = json!(point.y);
    } else {
        request["space"] = json!("screen");
        request["screen_x"] = json!(point.x);
        request["screen_y"] = json!(point.y);
    }
    if let Some(capture_id) = args.capture_id {
        request["space"] = json!("image");
        request["capture_id"] = json!(capture_id);
        request["image_x"] = json!(args.event.point.x);
        request["image_y"] = json!(args.event.point.y);
    }
    let event = MouseEvent {
        point: Point {
            x: point.x,
            y: point.y,
        },
        ..args.event
    };
    let report = adapter.background_wheel(&window, event, args.client, &lease)?;
    operation_response(&report, request)
}

#[cfg(test)]
#[path = "mouse_wheel_background_tests.rs"]
mod tests;
