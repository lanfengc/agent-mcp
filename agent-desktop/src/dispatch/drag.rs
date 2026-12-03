use agent_desktop_core::{
    AppError, DragParams, PlatformAdapter, Point,
    commands::{drag, drag_background, helpers},
    context::CommandContext,
};
use serde_json::Value;

use crate::cli_args::drag::{DragCliArgs, WaitForScopeArg};

use super::{keyboard_mouse::max_capture_age_ms, parse::parse_xy_opt};

pub(super) fn execute(
    args: DragCliArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    let from_xy = parse_xy_opt(args.target.from_xy.as_deref())?;
    let to_xy = parse_xy_opt(args.target.to_xy.as_deref())?;
    let timeout_ms = helpers::normalize_action_timeout_ms(args.timeout_ms);
    if let Some(window_id) = args.target.window_id {
        let (Some((x1, y1)), Some((x2, y2))) = (from_xy, to_xy) else {
            return Err(AppError::invalid_input(
                "A background drag requires --from-xy and --to-xy",
            ));
        };
        if args.target.from.is_some() || args.target.to.is_some() {
            return Err(AppError::invalid_input(
                "A background drag accepts only coordinate endpoints",
            ));
        }
        return drag_background::execute(
            drag_background::BackgroundDragArgs {
                window_id,
                client: args.target.client,
                capture_id: args.target.capture_id,
                max_capture_age_ms: max_capture_age_ms()?,
                timeout_ms,
                params: DragParams {
                    from: Point { x: x1, y: y1 },
                    to: Point { x: x2, y: y2 },
                    duration_ms: args.duration,
                    drop_delay_ms: args.drop_delay,
                },
            },
            adapter,
            context,
        );
    }
    if args.target.client || args.target.capture_id.is_some() {
        return Err(AppError::invalid_input(
            "Background drag coordinates require --window-id",
        ));
    }
    drag::execute(
        drag::DragArgs {
            from: drag::DragEndpoint {
                ref_id: args.target.from,
                xy: from_xy,
            },
            to: drag::DragEndpoint {
                ref_id: args.target.to,
                xy: to_xy,
            },
            duration_ms: args.duration,
            drop_delay_ms: args.drop_delay,
            timeout_ms,
            wait_for_scope: args
                .wait_for_scope
                .map(WaitForScopeArg::to_core)
                .unwrap_or_default(),
        },
        adapter,
        context,
    )
}
