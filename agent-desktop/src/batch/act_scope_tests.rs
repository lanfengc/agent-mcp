use super::*;

struct ReusedWindow;

impl agent_desktop_core::ActionOps for ReusedWindow {}
impl agent_desktop_core::InputOps for ReusedWindow {}
impl agent_desktop_core::ObservationOps for ReusedWindow {
    fn list_windows(
        &self,
        _filter: &WindowFilter,
        _deadline: Deadline,
    ) -> Result<Vec<WindowInfo>, AdapterError> {
        Ok(vec![window()])
    }
}

impl agent_desktop_core::SystemOps for ReusedWindow {
    fn resolve_window_strict(
        &self,
        window: &WindowInfo,
        _deadline: Deadline,
    ) -> Result<WindowInfo, AdapterError> {
        let mut reused = window.clone();
        reused.process_instance = Some("second".into());
        Ok(reused)
    }
}

fn window() -> WindowInfo {
    serde_json::from_value(serde_json::json!({
        "id": "w-12", "title": "Example", "app_name": "Example", "pid": 7,
        "process_instance": "first", "is_focused": false
    }))
    .unwrap()
}

#[test]
fn rejects_window_id_reused_by_another_process_instance() {
    let deadline = Deadline::standard().unwrap();
    let adapter = ReusedWindow;
    let expected = pin_window("w-12", &adapter, deadline).unwrap();
    let context = CommandContext::default().with_target_window(expected);
    let error = revalidate_window(&context, &adapter, deadline).unwrap_err();
    assert_eq!(error.code(), "STALE_REF");
}

#[test]
fn rejects_headed_policy_before_window_resolution() {
    let error = validate_context(&CommandContext::default().with_headed(true)).unwrap_err();
    assert_eq!(error.code(), "POLICY_DENIED");
}

#[test]
fn scoped_cli_fills_the_window_before_canonical_policy() {
    let mut args = BatchArgs {
        commands_json: serde_json::json!([
            { "command": "press", "args": { "text": "fixture", "receiver_hwnd": "92" } },
            { "command": "wait", "args": { "text": "Saved", "timeout": 3000 } }
        ])
        .to_string(),
        stop_on_error: false,
        target_window: Some("w-12".to_owned()),
        timeout_ms: 6000,
    };
    normalize_target(&mut args).unwrap();
    let commands = super::super::preparation::parse_items(&args.commands_json).unwrap();
    assert_eq!(commands[0].args["window_id"], "w-12");
    assert_eq!(commands[0].args["background"], true);
    assert_eq!(commands[1].args["window_id"], "w-12");
    assert_eq!(commands[1].args["timeout"], 3000);
    super::super::preparation::validate_entries(&args.commands_json).unwrap();
}
