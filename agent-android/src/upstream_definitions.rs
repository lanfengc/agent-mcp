use serde_json::{Value, json};

pub fn all() -> Vec<Value> {
    vec![
        tool(
            "android_snapshot",
            "Read a UI hierarchy with stable n-number nodes for the latest snapshot.",
            json!({
                "device": text(), "compact": boolean(), "full": boolean()
            }),
            &[],
        ),
        tool(
            "android_tap",
            "Tap a cached node, text or resource selector, or device pixel coordinate. Take a fresh snapshot after acting.",
            json!({
                "target": text(), "device": text()
            }),
            &["target"],
        ),
        tool(
            "android_input",
            "Type into the focused field, optionally tapping a target first. Non-ASCII uses ADBKeyboard or an available companion.",
            json!({
                "text": text(), "target": text(), "clear": boolean(), "device": text()
            }),
            &["text"],
        ),
        tool(
            "android_swipe",
            "Swipe up, down, left, right, or between two explicit device pixel coordinates.",
            json!({
                "direction": text(), "device": text()
            }),
            &["direction"],
        ),
        tool(
            "android_key",
            "Send a supported Android system key event.",
            json!({
                "name": text(), "device": text()
            }),
            &["name"],
        ),
        tool(
            "android_scroll_to",
            "Scroll in a bounded number of steps until a target appears, stopping on an unchanged screen or package change.",
            json!({
                "target": text(), "max": integer(), "direction": text(), "device": text()
            }),
            &["target"],
        ),
        tool(
            "android_launch",
            "Launch an application by package name.",
            json!({
                "package": text(), "device": text()
            }),
            &["package"],
        ),
        tool(
            "android_screenshot",
            "Capture the current screen as a PNG image.",
            json!({
                "device": text()
            }),
            &[],
        ),
        tool(
            "android_crashes",
            "Read recent crash records.",
            json!({
                "limit": integer(), "device": text()
            }),
            &[],
        ),
        tool(
            "android_logcat",
            "Read recent logcat lines with an optional minimum priority.",
            json!({
                "lines": integer(), "level": text(), "device": text()
            }),
            &[],
        ),
        tool(
            "android_devices",
            "List connected Android devices and emulator identities.",
            json!({}),
            &[],
        ),
        tool(
            "android_doctor",
            "Read adb, device and companion diagnostics.",
            json!({
                "device": text()
            }),
            &[],
        ),
        tool(
            "android_run_flow",
            "Run a JSON flow of Android actions and assertions.",
            json!({
                "flow": text(), "continue_on_error": boolean(), "device": text()
            }),
            &["flow"],
        ),
    ]
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}

fn text() -> Value {
    json!({ "type": "string" })
}
fn boolean() -> Value {
    json!({ "type": "boolean" })
}
fn integer() -> Value {
    json!({ "type": "integer" })
}
