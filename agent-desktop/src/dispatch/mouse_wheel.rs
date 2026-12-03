use agent_desktop_core::{
    AppError, MouseButton, MouseEvent, MouseEventKind, PlatformAdapter, Point,
    commands::{mouse_wheel as headed_wheel, mouse_wheel_background as background_wheel},
    context::CommandContext,
};
use serde_json::Value;

use crate::cli_args::mouse_wheel::MouseWheelArgs;

pub(super) fn execute(
    args: MouseWheelArgs,
    adapter: &dyn PlatformAdapter,
    context: &CommandContext,
) -> Result<Value, AppError> {
    let dy = args.vertical_lines();
    if let Some(window_id) = args.background.window_id {
        if !args.modifiers.is_empty() {
            return Err(AppError::invalid_input(
                "Background wheel does not support --modifiers",
            ));
        }
        return background_wheel::execute(
            background_wheel::BackgroundWheelArgs {
                window_id,
                capture_id: args.background.capture_id,
                event: MouseEvent {
                    kind: MouseEventKind::Wheel {
                        delta_x: args.dx,
                        delta_y: dy,
                    },
                    point: Point {
                        x: args.x,
                        y: args.y,
                    },
                    button: MouseButton::Left,
                    modifiers: Vec::new(),
                },
                client: args.background.client,
                max_capture_age_ms: super::keyboard_mouse::max_capture_age_ms()?,
            },
            adapter,
        );
    }
    if args.background.client || args.background.capture_id.is_some() {
        return Err(AppError::invalid_input(
            "--client and --capture-id require --window-id",
        ));
    }
    headed_wheel::execute(
        headed_wheel::MouseWheelArgs {
            x: args.x,
            y: args.y,
            dy,
            dx: args.dx,
            modifiers: super::parse::parse_modifiers(&args.modifiers)?,
        },
        adapter,
        context,
    )
}
