use serde_json::{Value, json};

use crate::{
    AppError, BackgroundMenuLinkOptions, Deadline, DeliverySemantics, Point,
    adapter::PlatformAdapter, commands::operation_response::operation_response,
};

const MAX_TIMEOUT_MS: u64 = 30_000;
const MAX_LINK_NAME_CHARS: usize = 256;

pub struct MenuSelectArgs {
    pub window_id: String,
    pub anchor: Point,
    pub item: Point,
    pub away: Point,
    pub link_name: String,
    pub timeout_ms: u64,
}

pub fn execute(args: MenuSelectArgs, adapter: &dyn PlatformAdapter) -> Result<Value, AppError> {
    if !(1..=MAX_TIMEOUT_MS).contains(&args.timeout_ms) {
        return Err(AppError::invalid_input(format!(
            "timeout_ms must be between 1 and {MAX_TIMEOUT_MS}"
        )));
    }
    if args.link_name.trim().is_empty()
        || args.link_name != args.link_name.trim()
        || args.link_name.chars().count() > MAX_LINK_NAME_CHARS
        || args.link_name.contains('\0')
    {
        return Err(AppError::invalid_input(
            "link_name must be nonempty, trimmed, at most 256 characters, and contain no NUL",
        ));
    }
    let deadline = Deadline::after(args.timeout_ms)?;
    let window = super::mouse_click_background::resolve_window(&args.window_id, adapter, deadline)?;
    let bounds = window
        .bounds
        .ok_or_else(|| AppError::invalid_input("Target window has no observed bounds"))?;
    super::hover_click::validate_point(&args.anchor, bounds, "anchor")?;
    super::hover_click::validate_point(&args.item, bounds, "item")?;
    super::hover_click::validate_point(&args.away, bounds, "away")?;
    if args.anchor == args.item || args.item == args.away || args.anchor == args.away {
        return Err(AppError::invalid_input(
            "anchor, item and away must describe distinct menu positions",
        ));
    }
    deadline
        .ensure_remaining()
        .map_err(|error| error.with_disposition(DeliverySemantics::not_delivered()))?;
    let options = BackgroundMenuLinkOptions {
        anchor: args.anchor,
        item: args.item,
        away: args.away,
        link_name: args.link_name,
    };
    let lease = adapter
        .acquire_interaction_lease(deadline)
        .map_err(|error| error.with_disposition(DeliverySemantics::not_delivered()))?;
    let report = adapter.select_menu_link_background(&window, &options, deadline, &lease)?;
    operation_response(
        &report,
        json!({
            "window_id": window.id,
            "space": "client",
            "anchor": options.anchor,
            "item": options.item,
            "away": options.away,
            "link_name": options.link_name,
            "timeout_ms": args.timeout_ms,
        }),
    )
}

#[cfg(test)]
#[path = "menu_select_tests.rs"]
mod tests;
