use crate::{
    AppError, BackgroundHoverOptions, MouseButton, MouseEvent, MouseEventKind, Point,
    adapter::PlatformAdapter,
    commands::{
        operation_response::operation_response,
        point_resolve::{require_cursor_policy, require_pointer_capability},
    },
    context::CommandContext,
};
use serde_json::{Value, json};

#[derive(Default)]
pub struct MouseMoveArgs {
    pub x: f64,
    pub y: f64,
    pub window_id: Option<String>,
    pub capture_id: Option<String>,
    pub client: bool,
    pub max_capture_age_ms: u64,
}

pub fn execute(
    args: MouseMoveArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    if args.window_id.is_some() {
        return background_pointer(args, adapter, BackgroundPointerKind::Move);
    }
    if args.capture_id.is_some() || args.client {
        return Err(AppError::invalid_input(
            "--capture-id and --client require --window-id",
        ));
    }
    require_cursor_policy(context, "mouse-move")?;
    require_pointer_capability(adapter)?;
    let point = Point {
        x: args.x,
        y: args.y,
    };
    point.validate()?;
    let deadline = crate::Deadline::standard()?;
    crate::commands::point_resolve::require_point_on_display(adapter, &point, deadline)?;
    let _cursor = crate::cursor_overlay::hold_cursor(context, deadline);
    let lease = crate::commands::helpers::acquire_interaction_lease(adapter)?;
    let result = crate::cursor_overlay::dispatch_mouse_event_with_cursor(
        adapter,
        context,
        MouseEvent {
            kind: MouseEventKind::Move,
            point,
            button: MouseButton::Left,
            modifiers: Vec::new(),
        },
        false,
        &lease,
    );
    operation_response(&result?, json!({ "x": args.x, "y": args.y }))
}

pub fn execute_window_hover(
    args: MouseMoveArgs,
    duration_ms: Option<u64>,
    adapter: &dyn PlatformAdapter,
) -> Result<Value, AppError> {
    if args.window_id.is_none() {
        return Err(AppError::invalid_input(
            "Background hover requires --window-id",
        ));
    }
    if duration_ms.is_some_and(|duration| duration > 5_000) {
        return Err(AppError::invalid_input(
            "Background hover duration must be at most 5000 ms",
        ));
    }
    background_pointer(args, adapter, BackgroundPointerKind::Hover(duration_ms))
}

enum BackgroundPointerKind {
    Move,
    Hover(Option<u64>),
}

fn background_pointer(
    args: MouseMoveArgs,
    adapter: &dyn PlatformAdapter,
    kind: BackgroundPointerKind,
) -> Result<Value, AppError> {
    if args.client && args.capture_id.is_some() {
        return Err(AppError::invalid_input(
            "--client and --capture-id select different coordinate spaces",
        ));
    }
    let deadline = match kind {
        BackgroundPointerKind::Move => crate::Deadline::standard()?,
        BackgroundPointerKind::Hover(_) => crate::Deadline::after(10_000)?,
    };
    let lease = crate::commands::helpers::acquire_interaction_lease(adapter)?;
    let window_id = args
        .window_id
        .as_deref()
        .ok_or_else(|| AppError::invalid_input("Missing window id"))?;
    let window = super::mouse_click_background::resolve_window(window_id, adapter, deadline)?;
    let point = super::mouse_click_background::resolve_point(
        args.capture_id.as_deref(),
        (args.x, args.y),
        args.max_capture_age_ms,
        &window,
        adapter,
    )?;
    let mut request = json!({ "window_id": window.id });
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
        request["image_x"] = json!(args.x);
        request["image_y"] = json!(args.y);
    }
    let report = match kind {
        BackgroundPointerKind::Move => {
            adapter.background_move(&window, point, args.client, &lease)?
        }
        BackgroundPointerKind::Hover(duration_ms) => adapter.background_hover(
            &window,
            point,
            BackgroundHoverOptions {
                client: args.client,
                duration_ms,
            },
            &lease,
        )?,
    };
    operation_response(&report, request)
}

#[cfg(test)]
#[path = "mouse_move_tests.rs"]
mod tests;
