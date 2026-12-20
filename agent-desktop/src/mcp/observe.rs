use agent_desktop_core::commands::observe::Mode;
use serde_json::{Map, Value, json};

pub(super) fn definition() -> Value {
    json!({
        "name": "desktop_observe",
        "description": "Read one window without restoring it. Auto tries the accessibility tree, then Windows OCR, then an image for your own visual judgment. Tree returns qualified refs. OCR and image coordinates require the matching capture_id. A blank_suspected frame is unreliable.",
        "inputSchema": {
            "type": "object",
            "additionalProperties": false,
            "required": ["window_id"],
            "properties": {
                "window_id": {"type": "string", "minLength": 1},
                "mode": {"type": "string", "enum": ["auto", "tree", "ocr", "image"], "default": "auto"},
                "timeout_ms": {"type": "integer", "minimum": 1, "default": 8000}
            }
        }
    })
}

pub(super) fn argv(arguments: &Map<String, Value>) -> Result<Vec<String>, String> {
    if arguments
        .keys()
        .any(|k| !matches!(k.as_str(), "window_id" | "mode" | "timeout_ms"))
    {
        return Err("desktop_observe accepts window_id, mode and timeout_ms".to_owned());
    }
    let id = arguments
        .get("window_id")
        .and_then(Value::as_str)
        .filter(|id| !id.trim().is_empty() && !id.contains('\0'))
        .ok_or("desktop_observe requires a window_id from desktop_list_windows")?;
    let mode = match arguments.get("mode") {
        None => "auto",
        Some(value) => value.as_str().ok_or("mode must be a string")?,
    };
    mode.parse::<Mode>()?;
    let mut argv = vec![
        "snapshot".to_owned(),
        format!("--window-id={id}"),
        format!("--observe={mode}"),
        "--compact".to_owned(),
    ];
    if let Some(timeout) = arguments.get("timeout_ms") {
        let ms = timeout
            .as_u64()
            .filter(|ms| *ms > 0)
            .ok_or("timeout_ms must be a positive integer")?;
        argv.push(format!("--timeout-ms={ms}"));
    }
    Ok(argv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Commands};
    use clap::Parser;

    #[test]
    fn scoped_auto_and_explicit_image_use_the_snapshot_parser() {
        for (args, mode) in [
            (json!({"window_id": "a"}), Mode::Auto),
            (
                json!({"window_id": "a", "mode": "image", "timeout_ms": 1250}),
                Mode::Image,
            ),
        ] {
            let args = argv(args.as_object().unwrap()).unwrap();
            let parsed =
                Cli::try_parse_from(std::iter::once(String::from("agent-desktop")).chain(args))
                    .unwrap();
            let Some(Commands::Snapshot(request)) = parsed.command else {
                panic!("expected snapshot")
            };
            assert_eq!(request.observe, Some(mode));
            assert_eq!(request.scope.window_id.as_deref(), Some("a"));
            assert!(request.tree.compact);
        }
    }

    #[test]
    fn rejects_invalid_targets_modes_and_global_flags() {
        for args in [
            json!({}),
            json!({"window_id": " "}),
            json!({"window_id":"a","mode":"other"}),
            json!({"window_id":"a","headed":true}),
            json!({"window_id":"a","timeout_ms":0}),
        ] {
            assert!(argv(args.as_object().unwrap()).is_err());
        }
    }
}
