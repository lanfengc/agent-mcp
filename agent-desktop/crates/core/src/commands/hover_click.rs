use base64::Engine;
use serde_json::{Value, json};

use crate::{
    AppError, BackgroundMenuOptions, Deadline, DeliverySemantics, Point, Rect,
    adapter::PlatformAdapter, commands::operation_response::operation_response,
};

const MAX_TEMPLATE_BYTES: usize = 16 * 1024;
const MAX_TIMEOUT_MS: u64 = 30_000;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub struct HoverClickArgs {
    pub window_id: String,
    pub anchor: Point,
    pub item: Point,
    pub away: Point,
    pub template_png: String,
    pub timeout_ms: u64,
}

pub fn execute(args: HoverClickArgs, adapter: &dyn PlatformAdapter) -> Result<Value, AppError> {
    if !(1..=MAX_TIMEOUT_MS).contains(&args.timeout_ms) {
        return Err(AppError::invalid_input(format!(
            "timeout_ms must be between 1 and {MAX_TIMEOUT_MS}"
        )));
    }
    let deadline = Deadline::after(args.timeout_ms)?;
    let window = super::mouse_click_background::resolve_window(&args.window_id, adapter, deadline)?;
    let bounds = window
        .bounds
        .ok_or_else(|| AppError::invalid_input("Target window has no observed bounds"))?;
    validate_point(&args.anchor, bounds, "anchor")?;
    validate_point(&args.item, bounds, "item")?;
    validate_point(&args.away, bounds, "away")?;
    if args.anchor == args.item || args.item == args.away || args.anchor == args.away {
        return Err(AppError::invalid_input(
            "anchor, item and away must describe distinct menu positions",
        ));
    }
    if args.template_png.len() > MAX_TEMPLATE_BYTES * 4 / 3 + 4 {
        return Err(AppError::invalid_input(
            "template_png exceeds the size limit",
        ));
    }
    let template_png = base64::engine::general_purpose::STANDARD
        .decode(&args.template_png)
        .map_err(|_| AppError::invalid_input("template_png must be standard base64"))?;
    if template_png.len() > MAX_TEMPLATE_BYTES
        || template_png.len() < 24
        || !template_png.starts_with(PNG_SIGNATURE)
        || &template_png[12..16] != b"IHDR"
    {
        return Err(AppError::invalid_input(
            "template_png must be a small PNG image",
        ));
    }
    deadline
        .ensure_remaining()
        .map_err(|error| error.with_disposition(DeliverySemantics::not_delivered()))?;
    let options = BackgroundMenuOptions {
        anchor: args.anchor,
        item: args.item,
        away: args.away,
        template_png,
    };
    let lease = adapter
        .acquire_interaction_lease(deadline)
        .map_err(|error| error.with_disposition(DeliverySemantics::not_delivered()))?;
    let report = adapter.hover_click_background(&window, &options, deadline, &lease)?;
    operation_response(
        &report,
        json!({
            "window_id": window.id,
            "space": "client",
            "anchor": options.anchor,
            "item": options.item,
            "away": options.away,
            "timeout_ms": args.timeout_ms,
            "template_bytes": options.template_png.len(),
        }),
    )
}

pub(super) fn validate_point(point: &Point, bounds: Rect, name: &str) -> Result<(), AppError> {
    point.validate()?;
    bounds.validate()?;
    if point.x.fract() != 0.0
        || point.y.fract() != 0.0
        || point.x < 0.0
        || point.y < 0.0
        || point.x >= bounds.width
        || point.y >= bounds.height
    {
        return Err(AppError::invalid_input(format!(
            "{name} must be an integer pixel within the observed window bounds"
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "hover_click_tests.rs"]
mod tests;
