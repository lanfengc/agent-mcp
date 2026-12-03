use crate::commands::Ctx;
use crate::error::{AppError, Result};
use serde_json::{Value, json};
use std::time::Duration;

pub(super) fn logcat(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    let requested = number(args, "lines", 50)?;
    let limit = requested.clamp(1, 2000);
    let level = args
        .get("level")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_uppercase();
    if !level.is_empty() && !matches!(level.as_str(), "V" | "D" | "I" | "W" | "E" | "F") {
        return Err(AppError::invalid("level must be one of V, D, I, W, E, F"));
    }
    let limit_text = limit.to_string();
    let mut command = vec!["logcat", "-d", "-t", limit_text.as_str()];
    let filter = format!("*:{level}");
    if !level.is_empty() {
        command.push(filter.as_str());
    }
    let output = ctx.adb.shell(&command)?;
    Ok(json!({
        "device": ctx.adb.serial()?,
        "action": "logcat",
        "lines": requested,
        "output": output.lines().collect::<Vec<_>>(),
        "next": "重新执行 snapshot 确认界面变化",
    }))
}

pub(super) fn crashes(ctx: &Ctx<'_>, args: &Value) -> Result<Value> {
    let limit = number(args, "limit", 3)?.clamp(1, 100) as usize;
    let output = ctx.adb.run_device(
        &["shell", "logcat", "-d", "-b", "crash"],
        Duration::from_secs(30),
    )?;
    let crashes = parse_crashes(&output, limit);
    Ok(json!({
        "action": "crashes",
        "count": crashes.len(),
        "crashes": crashes,
        "next": if crashes.is_empty() { "没有崩溃记录" } else { "需要完整堆栈时用 logcat --level E" },
    }))
}

fn number(args: &Value, key: &str, default: u64) -> Result<u64> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value
            .as_u64()
            .ok_or_else(|| AppError::invalid(format!("{key} must be a nonnegative integer"))),
    }
}

fn parse_crashes(output: &str, limit: usize) -> Vec<Value> {
    let mut crashes = Vec::<Value>::new();
    for line in output.lines() {
        let payload = line
            .split_once("AndroidRuntime:")
            .map(|(_, payload)| payload.trim())
            .unwrap_or("");
        if line.contains("FATAL EXCEPTION") {
            crashes.push(json!({"process": "", "exception": "", "frames": []}));
        } else if let Some(last) = crashes.last_mut() {
            if let Some(process) = payload.strip_prefix("Process:") {
                last["process"] = json!(process.split(", PID:").next().unwrap_or("").trim());
            } else if (payload.contains("Exception") || payload.contains("Error"))
                && last["exception"].as_str() == Some("")
            {
                last["exception"] = json!(payload.chars().take(200).collect::<String>());
            } else if let Some(frame) = payload.strip_prefix("at ")
                && last["frames"]
                    .as_array()
                    .is_some_and(|frames| frames.len() < 5)
            {
                last["frames"]
                    .as_array_mut()
                    .expect("frames array")
                    .push(json!(format!(
                        "at {}",
                        frame.chars().take(157).collect::<String>()
                    )));
            }
        }
    }
    crashes
        .into_iter()
        .rev()
        .take(limit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::parse_crashes;

    #[test]
    fn extracts_the_latest_crash_without_other_process_lines() {
        let log = "E AndroidRuntime: FATAL EXCEPTION: main\nE AndroidRuntime: Process: com.old, PID: 1\nE AndroidRuntime: java.lang.Error: old\nE AndroidRuntime: FATAL EXCEPTION: main\nE AndroidRuntime: Process: com.new, PID: 2\nE AndroidRuntime: java.lang.IllegalStateException: bad\nE AndroidRuntime: at com.new.Main.run(Main.kt:2)\n";
        let crashes = parse_crashes(log, 1);
        assert_eq!(crashes.len(), 1);
        assert_eq!(crashes[0]["process"], "com.new");
        assert_eq!(crashes[0]["frames"][0], "at com.new.Main.run(Main.kt:2)");
    }
}
