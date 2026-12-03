mod actions;
mod selector;
mod snapshot;

use crate::commands::Ctx;
use crate::error::{AppError, Result};
use serde_json::Value;

pub fn call(ctx: &Ctx<'_>, name: &str, args: &Value) -> Result<Value> {
    validate(name, args)?;
    let required = match name {
        "android_tap" | "android_scroll_to" => Some("target"),
        "android_input" => Some("text"),
        "android_swipe" => Some("direction"),
        "android_key" => Some("name"),
        "android_launch" => Some("package"),
        "android_run_flow" => Some("flow"),
        _ => None,
    };
    if let Some(field) = required
        && args
            .get(field)
            .and_then(Value::as_str)
            .is_none_or(|value| value.trim().is_empty())
    {
        return Err(AppError::invalid(format!(
            "Missing required argument: {field}"
        )));
    }
    if name == "android_devices" {
        return crate::upstream_device::call(ctx, name, args);
    }
    let device = args
        .get("device")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let selected = device
        .map(|serial| ctx.adb.with_serial(serial))
        .transpose()?;
    let scoped = Ctx {
        adb: selected.as_ref().unwrap_or(ctx.adb),
        policy: ctx.policy,
        home: ctx.home,
    };
    match name {
        "android_snapshot" => snapshot::take(&scoped, args),
        "android_tap" => actions::tap(&scoped, args),
        "android_input" => actions::input(&scoped, args),
        "android_swipe" => actions::swipe(&scoped, args),
        "android_key" => actions::key(&scoped, args),
        "android_scroll_to" => actions::scroll_to(&scoped, args),
        "android_launch" | "android_crashes" | "android_logcat" | "android_doctor" => {
            crate::upstream_device::call(&scoped, name, args)
        }
        "android_run_flow" => crate::upstream_flow::call(&scoped, name, args),
        _ => Err(AppError::new(
            "UNKNOWN_TOOL",
            format!("Unknown tool: {name}"),
        )),
    }
}

pub fn screenshot_png(ctx: &Ctx<'_>, args: &Value) -> Result<Vec<u8>> {
    validate("android_screenshot", args)?;
    let selected = args
        .get("device")
        .and_then(Value::as_str)
        .filter(|serial| !serial.is_empty())
        .map(|serial| ctx.adb.with_serial(serial))
        .transpose()?;
    let scoped = Ctx {
        adb: selected.as_ref().unwrap_or(ctx.adb),
        policy: ctx.policy,
        home: ctx.home,
    };
    crate::upstream_device::screenshot_png(&scoped, args)
}

pub fn observe(ctx: &Ctx<'_>) -> Result<Value> {
    snapshot::read(ctx, &serde_json::json!({}))
}

pub fn is_node_ref(target: &str) -> bool {
    let target = target.trim();
    target.len() > 1
        && matches!(target.chars().next(), Some('n' | 'N'))
        && target[1..].chars().all(|c| c.is_ascii_digit())
}

pub fn check_selector_args(args: &Value) -> Result<()> {
    if args
        .get("target")
        .and_then(Value::as_str)
        .is_some_and(is_node_ref)
    {
        return Err(AppError::invalid(
            "n-number targets belong to `upstream mcp`; use text=, id= or coordinates here",
        ));
    }
    Ok(())
}

pub fn call_default(ctx: &Ctx<'_>, name: &str, args: &Value) -> Result<Value> {
    validate(name, args)?;
    check_selector_args(args)?;
    if name == "android_run_flow" {
        let selected = args
            .get("device")
            .and_then(Value::as_str)
            .filter(|serial| !serial.is_empty())
            .map(|serial| ctx.adb.with_serial(serial))
            .transpose()?;
        let scoped = Ctx {
            adb: selected.as_ref().unwrap_or(ctx.adb),
            policy: ctx.policy,
            home: ctx.home,
        };
        return crate::upstream_flow::call_default(&scoped, name, args);
    }
    call(ctx, name, args)
}

fn validate(name: &str, args: &Value) -> Result<()> {
    let tool = crate::tool_definitions::upstream_definitions()
        .into_iter()
        .find(|tool| tool["name"] == name)
        .ok_or_else(|| AppError::new("UNKNOWN_TOOL", format!("Unknown tool: {name}")))?;
    let values = args
        .as_object()
        .ok_or_else(|| AppError::invalid("Tool arguments must be an object"))?;
    let properties = tool["inputSchema"]["properties"]
        .as_object()
        .ok_or_else(|| AppError::invalid("Tool schema is invalid"))?;
    for (key, value) in values {
        let property = properties
            .get(key)
            .ok_or_else(|| AppError::invalid(format!("Unknown argument: {key}")))?;
        let valid = match property["type"].as_str() {
            Some("string") => value.is_string(),
            Some("boolean") => value.is_boolean(),
            Some("integer") => value.as_i64().is_some() || value.as_u64().is_some(),
            _ => false,
        };
        if !valid {
            return Err(AppError::invalid(format!("{key} has the wrong type")));
        }
    }
    for required in tool["inputSchema"]["required"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let key = required.as_str().unwrap_or("");
        if values
            .get(key)
            .and_then(Value::as_str)
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err(AppError::invalid(format!(
                "Missing required argument: {key}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
