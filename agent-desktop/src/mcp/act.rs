use agent_desktop_core::{DeliverySemantics, commands::batch::BatchCommand};
use serde_json::{Map, Value, json};

use crate::batch::act_scope;

const CONTINUE_SAFELY: &str = "Inspect any step results and observe the current window before continuing. Do not replay the plan.";

pub(super) fn definition() -> Value {
    json!({
        "name": "desktop_act",
        "description": "Run actions in one verified window and stop at the first error. Use qualified element refs or window-local coordinates. Ordinary mode can restore a minimized window and use temporary foreground input for a click. Set AGENT_DESKTOP_BACKGROUND_ONLY=1 to keep all input in the background. Add a wait step to verify the outcome and inspect each result before retrying.",
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "required": ["window_id", "steps"],
            "properties": {
                "window_id": { "type": "string", "minLength": 1 },
                "steps": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": crate::batch::preparation::MAX_BATCH_ENTRIES,
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["command", "args"],
                        "properties": {
                            "command": { "type": "string", "enum": act_scope::commands().collect::<Vec<_>>() },
                            "args": {
                                "type": "object",
                                "description": "click takes ref_id. type takes ref_id and text. set-value takes ref_id and value. A mouse-click uses xy as an x,y string plus capture_id from desktop_observe, or client:true for client pixels. press takes combo for one named key, or text with a verified receiver_hwnd. Verify a saved value with wait {element, predicate:'value', value}, or window text with wait {text}. The plan supplies window_id for window-scoped steps."
                            }
                        }
                    }
                },
                "timeout_ms": { "type": "integer", "minimum": 1, "default": 60000 }
            }
        }
    })
}

pub(super) fn argv(arguments: &Map<String, Value>) -> Result<Vec<String>, String> {
    if arguments
        .keys()
        .any(|key| !matches!(key.as_str(), "window_id" | "steps" | "timeout_ms"))
    {
        return Err("desktop_act accepts window_id, steps and timeout_ms".to_owned());
    }
    let window = arguments
        .get("window_id")
        .and_then(Value::as_str)
        .ok_or("desktop_act requires a window_id")?;
    act_scope::validate_window(window).map_err(|error| error.to_string())?;
    let steps = arguments
        .get("steps")
        .and_then(Value::as_array)
        .ok_or("desktop_act requires a steps array")?;
    if steps.is_empty() || steps.len() > crate::batch::preparation::MAX_BATCH_ENTRIES {
        return Err(format!(
            "desktop_act accepts 1 to {} steps",
            crate::batch::preparation::MAX_BATCH_ENTRIES
        ));
    }
    let steps = bind_steps(steps, window)?;
    let mut argv = vec![
        "batch".to_owned(),
        "--stop-on-error".to_owned(),
        format!("--target-window={window}"),
    ];
    if let Some(value) = arguments.get("timeout_ms") {
        let timeout = value
            .as_u64()
            .filter(|value| *value > 0)
            .ok_or("timeout_ms must be a positive integer")?;
        argv.push(format!("--timeout-ms={timeout}"));
    }
    argv.extend(["--".to_owned(), Value::Array(steps).to_string()]);
    Ok(argv)
}

fn bind_steps(steps: &[Value], window: &str) -> Result<Vec<Value>, String> {
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let mut item: BatchCommand = serde_json::from_value(step.clone())
                .map_err(|_| format!("Step {index} requires a command and args object"))?;
            act_scope::bind(&mut item, window).map_err(|error| format!("Step {index}: {error}"))?;
            Ok(json!({ "command": item.command, "args": item.args }))
        })
        .collect()
}

pub(super) fn result(mut envelope: Value) -> Value {
    if !envelope.is_object() || !envelope["ok"].is_boolean() {
        return missing_result();
    }
    envelope["command"] = Value::from("act");
    if envelope["ok"] != true {
        return if envelope["error"].is_object() {
            envelope
        } else {
            missing_result()
        };
    }
    let mut batch = envelope["data"].take();
    if batch["results"].as_array().is_none_or(Vec::is_empty) {
        return missing_result();
    }
    let summary = summarize(&batch);
    batch["summary"] = summary;
    if batch["stopped"].is_null()
        && batch["summary"]["failed_steps"] == 0
        && batch["not_started_entries"] == 0
    {
        envelope["data"] = batch;
        return envelope;
    }
    let results = batch["results"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let code = results
        .iter()
        .find_map(|entry| entry["error"]["code"].as_str())
        .unwrap_or("ACTION_FAILED");
    let disposition = if results.iter().any(may_have_delivered) {
        DeliverySemantics::uncertain()
    } else {
        DeliverySemantics::not_delivered()
    };
    if let Some(envelope) = envelope.as_object_mut() {
        envelope.remove("data");
        envelope.insert("ok".to_owned(), Value::Bool(false));
        envelope.insert(
            "error".to_owned(),
            json!({
                "code": code,
                "message": "Action plan stopped before all steps succeeded",
                "suggestion": CONTINUE_SAFELY,
                "disposition": disposition,
                "details": batch,
            }),
        );
    }
    envelope
}

pub(super) fn missing_result() -> Value {
    json!({
        "version": agent_desktop_core::response::output::ENVELOPE_VERSION,
        "ok": false,
        "command": "act",
        "error": {
            "code": "ACTION_FAILED",
            "message": "No complete action plan receipt was returned",
            "suggestion": CONTINUE_SAFELY,
            "disposition": DeliverySemantics::uncertain(),
        }
    })
}

fn summarize(batch: &Value) -> Value {
    let results = batch["results"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let successful_steps = results.iter().filter(|entry| entry["ok"] == true).count();
    let satisfied_waits = results
        .iter()
        .filter(|entry| entry["command"] == "wait" && entry["ok"] == true)
        .count();
    json!({
        "successful_steps": successful_steps,
        "satisfied_waits": satisfied_waits,
        "failed_steps": results.len() - successful_steps,
    })
}

fn may_have_delivered(entry: &Value) -> bool {
    entry["execution"] == "completed"
        && entry["command"] != "wait"
        && entry["data"]["disposition"]["delivery"] != "not_delivered"
        && entry["error"]["disposition"]["delivery"] != "not_delivered"
}

#[cfg(test)]
#[path = "act_tests.rs"]
mod tests;
