use super::{selector, snapshot};
use crate::args::TypeArgs;
use crate::bounds::Point;
use crate::commands::{Ctx, device, input};
use crate::error::{AppError, Result};
use serde_json::{Value, json};
use std::thread;
use std::time::Duration;

pub fn tap(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    ctx.check_write("tap")?;
    let target = string(args, "target")?;
    let element = selector::resolve(ctx, target)?;
    let point = selector::center(&element)?;
    send_tap(ctx, point)?;
    Ok(json!({
        "device": ctx.adb.serial()?,
        "action": "tap",
        "target": target,
        "element": element["id"],
        "text": element["text"],
        "at": [point.x, point.y],
        "next": "重新执行 snapshot 确认界面变化"
    }))
}

pub fn input(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    ctx.check_write("input")?;
    let text = string(args, "text")?;
    if text
        .chars()
        .any(|character| matches!(character, '\r' | '\n' | '\t'))
    {
        return Err(AppError::invalid(
            "Input text cannot contain newlines or tabs",
        ));
    }
    let target = args
        .get("target")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
    let clear = args.get("clear").and_then(Value::as_bool).unwrap_or(false);
    let companion = if text.is_ascii() {
        false
    } else {
        let input_method = ctx
            .adb
            .shell(&["settings", "get", "secure", "default_input_method"])
            .unwrap_or_default();
        if input_method.contains("com.android.adbkeyboard") {
            false
        } else {
            crate::upstream_bridge::preflight_input(ctx)?;
            true
        }
    };
    if let Some(target) = target {
        let element = selector::resolve(ctx, target)?;
        send_tap(ctx, selector::center(&element)?)?;
    }
    if companion {
        return crate::upstream_bridge::input_unicode(ctx, text, target, clear);
    }
    let native = TypeArgs {
        text: text.to_string(),
        reference: None,
        snapshot_id: None,
        clear,
    };
    input::type_text(ctx, &native)?;
    Ok(json!({
        "device": ctx.adb.serial()?,
        "action": "input",
        "text": text,
        "target": target,
        "verify": "重新 snapshot 确认内容是否真的写进去了；WebView 输入框可能被页面 JS 覆盖",
        "next": "重新执行 snapshot 确认界面变化"
    }))
}

pub fn swipe(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    ctx.check_write("swipe")?;
    let direction = string(args, "direction")?;
    let (width, height) = device::screen_size(ctx)?;
    let (width, height) = (width as i32, height as i32);
    let center = (width / 2, height / 2);
    let points = match direction {
        "up" => [center.0, height * 3 / 4, center.0, height / 4],
        "down" => [center.0, height / 4, center.0, height * 3 / 4],
        "left" => [width * 4 / 5, center.1, width / 5, center.1],
        "right" => [width / 5, center.1, width * 4 / 5, center.1],
        _ => parse_swipe_points(direction)?,
    };
    let coordinates: Vec<String> = points.iter().map(ToString::to_string).collect();
    ctx.adb.shell(&[
        "input",
        "swipe",
        &coordinates[0],
        &coordinates[1],
        &coordinates[2],
        &coordinates[3],
        "400",
    ])?;
    Ok(json!({
        "device": ctx.adb.serial()?,
        "action": "swipe",
        "direction": direction,
        "points": points,
        "next": "重新执行 snapshot 确认界面变化"
    }))
}

pub fn key(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    ctx.check_write("key")?;
    let name = string(args, "name")?;
    let code = match name.to_ascii_lowercase().as_str() {
        "back" => "KEYCODE_BACK",
        "home" => "KEYCODE_HOME",
        "enter" => "KEYCODE_ENTER",
        "recents" => "KEYCODE_APP_SWITCH",
        "menu" => "KEYCODE_MENU",
        "delete" => "KEYCODE_DEL",
        "tab" => "KEYCODE_TAB",
        "power" => "KEYCODE_POWER",
        "volume_up" => "KEYCODE_VOLUME_UP",
        "volume_down" => "KEYCODE_VOLUME_DOWN",
        _ => return Err(AppError::invalid(format!("Unknown upstream key: {name}"))),
    };
    ctx.adb.shell(&["input", "keyevent", code])?;
    Ok(json!({
        "device": ctx.adb.serial()?,
        "action": "key",
        "name": name,
        "keycode": code,
        "next": "重新执行 snapshot 确认界面变化"
    }))
}

pub fn scroll_to(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    ctx.check_write("scroll_to")?;
    let target = string(args, "target")?;
    let max = match args.get("max") {
        Some(value) => value
            .as_u64()
            .filter(|max| *max <= 50)
            .ok_or_else(|| AppError::invalid("max must be an integer from 0 to 50"))?,
        None => 8,
    };
    let direction = args
        .get("direction")
        .and_then(Value::as_str)
        .unwrap_or("up");
    if !matches!(direction, "up" | "down") {
        return Err(AppError::invalid("scroll_to direction must be up or down"));
    }
    let mut first_package = None;
    let mut previous_signature = None;
    for attempt in 0..=max {
        let data = snapshot::read(ctx, &json!({"full": true}))?;
        let package = data["package"].as_str().unwrap_or("").to_string();
        if let Some(first) = &first_package {
            if first != &package {
                return Err(AppError::new(
                    "UI_CHANGED",
                    "Foreground package changed during scroll_to",
                ));
            }
        } else {
            first_package = Some(package);
        }
        let nodes = data["nodes"]
            .as_array()
            .ok_or_else(|| AppError::new("UI_NOT_AVAILABLE", "Fresh snapshot has no nodes"))?;
        match selector::find(nodes, target) {
            Ok(element) => {
                let point = selector::center(&element)?;
                return Ok(json!({
                    "action": "scroll_to", "found": true, "attempts": attempt,
                    "target": target, "element": element["id"],
                    "at": [point.x, point.y], "next": "用 tap <element> 点击它"
                }));
            }
            Err(error) if error.code == "ELEMENT_NOT_FOUND" => {}
            Err(error) => return Err(error),
        }
        let signature = visible_signature(&data);
        if previous_signature.as_ref() == Some(&signature) {
            return Err(AppError::new(
                "NOT_SCROLLABLE",
                "Screen content did not change after scrolling",
            ));
        }
        previous_signature = Some(signature);
        if attempt == max {
            break;
        }
        let (width, height) = device::screen_size(ctx)?;
        let (x, y1, y2) = (width / 2, height / 4, height * 3 / 4);
        let (start, end) = if direction == "up" {
            (y2, y1)
        } else {
            (y1, y2)
        };
        let values = [
            x.to_string(),
            start.to_string(),
            x.to_string(),
            end.to_string(),
        ];
        ctx.adb.shell(&[
            "input", "swipe", &values[0], &values[1], &values[2], &values[3], "300",
        ])?;
        thread::sleep(Duration::from_millis(300));
    }
    Err(AppError::new(
        "ELEMENT_NOT_FOUND",
        format!("Target {target} was absent after {max} swipes"),
    ))
}

fn send_tap(ctx: &Ctx<'_>, point: Point) -> Result<()> {
    let x = point.x.to_string();
    let y = point.y.to_string();
    ctx.adb.shell(&["input", "tap", &x, &y])?;
    Ok(())
}

fn string<'a>(args: &'a Value, field: &str) -> Result<&'a str> {
    args.get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::invalid(format!("{field} must be a string")))
}

fn parse_swipe_points(direction: &str) -> Result<[i32; 4]> {
    let pieces: Vec<&str> = direction.split_whitespace().collect();
    if pieces.len() != 2 {
        return Err(AppError::invalid("Use up/down/left/right or 'x1,y1 x2,y2'"));
    }
    let parse = |part: &str| -> Result<(i32, i32)> {
        let (x, y) = part
            .split_once(',')
            .ok_or_else(|| AppError::invalid("Invalid swipe coordinates"))?;
        let x = x
            .parse::<i32>()
            .map_err(|_| AppError::invalid("Invalid swipe X"))?;
        let y = y
            .parse::<i32>()
            .map_err(|_| AppError::invalid("Invalid swipe Y"))?;
        if x < 0 || y < 0 {
            return Err(AppError::invalid("Swipe coordinates must be nonnegative"));
        }
        Ok((x, y))
    };
    let (x1, y1) = parse(pieces[0])?;
    let (x2, y2) = parse(pieces[1])?;
    Ok([x1, y1, x2, y2])
}

fn visible_signature(data: &Value) -> Vec<String> {
    let mut texts: Vec<String> = data["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| node["text"].as_str())
        .filter(|text| !text.is_empty())
        .map(ToString::to_string)
        .collect();
    texts.sort();
    texts
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
