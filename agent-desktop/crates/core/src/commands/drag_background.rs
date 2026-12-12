use crate::{AppError, DragParams, PlatformAdapter, context::CommandContext};
use serde_json::{Value, json};

use super::helpers::{apply_scoped_post_action_wait, validate_post_action_wait};
use super::mouse_click_background::{resolve_point, resolve_window};
use super::operation_response::operation_response;
use super::pointer_action::point_deadline;

pub struct BackgroundDragArgs {
    pub window_id: String,
    pub client: bool,
    pub capture_id: Option<String>,
    pub params: DragParams,
    pub max_capture_age_ms: u64,
    pub timeout_ms: Option<u64>,
}

pub fn execute(
    args: BackgroundDragArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    if args.client && args.capture_id.is_some() {
        return Err(AppError::invalid_input(
            "--client and --capture-id select different coordinate spaces",
        ));
    }
    validate_post_action_wait(context)?;
    let deadline = point_deadline(args.timeout_ms)?;
    let mut params = args.params;
    params.validate(deadline)?;
    let lease = adapter.acquire_interaction_lease(deadline)?;
    let window = resolve_window(&args.window_id, adapter, deadline)?;
    let space = if args.client {
        "client"
    } else if args.capture_id.is_some() {
        "image"
    } else {
        "screen"
    };
    let request = json!({"window_id": window.id, "space": space, "from": params.from, "to": params.to,
        "duration_ms": params.duration_ms, "drop_delay_ms": params.drop_delay_ms});
    if let Some(capture_id) = args.capture_id.as_deref() {
        for point in [&mut params.from, &mut params.to] {
            *point = resolve_point(
                Some(capture_id),
                (point.x, point.y),
                args.max_capture_age_ms,
                &window,
                adapter,
            )?;
        }
    }
    let report = adapter.background_drag(&window, params, args.client, &lease)?;
    drop(lease);
    let result = operation_response(&report, request)?;
    apply_scoped_post_action_wait(result, None, Some(window.id), adapter, context)
}
