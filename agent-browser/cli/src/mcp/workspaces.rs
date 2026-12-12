use super::*;

pub(super) const TOOL_WORKSPACE_CREATE: &str = "agent_browser_workspace_create";
pub(super) const TOOL_WORKSPACE_SWITCH: &str = "agent_browser_workspace_switch";
pub(super) const TOOL_WORKSPACE_CLOSE: &str = "agent_browser_workspace_close";
pub(super) const TOOL_WORKSPACE_LIST: &str = "agent_browser_workspace_list";
pub(super) const TOOL_HANDOFF: &str = "agent_browser_handoff";
pub(super) const TOOL_RESUME: &str = "agent_browser_resume";
pub(super) const TOOL_FAST_OBSERVE: &str = "agent_browser_fast_observe";
pub(super) const TOOL_FAST_ACT: &str = "agent_browser_fast_act";
pub(super) const TOOL_WORKFLOW_RUN: &str = "agent_browser_workflow_run";

pub(super) fn tool_definitions() -> Vec<Value> {
    let full = json!({"type": "boolean", "description": "Return the full interactive snapshot."});
    let command = json!({
        "type": "array", "minItems": 1,
        "items": {"type": "string"},
        "description": "One page command as an argument array, such as [\"click\", \"@e1\"]."
    });
    let steps = json!({
        "type": "array", "minItems": 1, "items": {"type": "object"},
        "description": "Page commands {command:[...]}, loops {repeat:n,steps:[...]}, or conditions {if:{pointer,equals},then:[...],else:[...]} against the last result."
    });
    let mut definitions: Vec<Value> = [
        (TOOL_WORKSPACE_CREATE, "Create workspace", "Register the named browser session as a workspace."),
        (TOOL_WORKSPACE_SWITCH, "Select workspace", "Return the registered session name and whether its automation is paused. Pass the session to later tools."),
        (TOOL_WORKSPACE_CLOSE, "Close workspace", "Close the named workspace."),
        (TOOL_HANDOFF, "Hand off workspace", "Pause automation in the named workspace and leave its browser open for manual use."),
        (TOOL_RESUME, "Resume workspace", "Allow automation in the named workspace after a handoff."),
    ].into_iter().map(|(name, title, description)| tool(name, title, description, json!({}), &["session"])).collect();
    definitions.extend([
        tool(TOOL_WORKSPACE_LIST, "List workspaces", "List registered browser workspaces.", json!({}), &[]),
        tool(TOOL_FAST_OBSERVE, "Fast observe", "Return an incremental, compact interactive snapshot. Set full to return the complete interactive snapshot.", json!({"full": full.clone()}), &[]),
        tool(TOOL_FAST_ACT, "Fast act", "Run one page command once and return an updated interactive snapshot.", json!({"command": command, "full": full}), &["command"]),
        tool(
            TOOL_WORKFLOW_RUN,
            "Run workflow",
            "Run page steps in sequence or run jobs in parallel in distinct, registered workspace sessions. Supply either steps or jobs.",
            json!({
                "steps": steps.clone(),
                "jobs": {
                    "type": "array", "minItems": 2, "maxItems": 4,
                    "items": {
                        "type": "object",
                        "properties": {
                            "session": {"type": "string", "description": "A registered isolated workspace session."},
                            "steps": steps,
                        },
                        "required": ["session", "steps"],
                        "additionalProperties": false
                    }
                }
            }),
            &[],
        ),
    ]);
    definitions
}

pub(super) fn call_workspace(arguments: &Value, operation: &str) -> Result<Value, ProtocolError> {
    if operation != "list" {
        let session = required_string(arguments, "session")?;
        if !crate::validation::is_valid_session_name(&session) {
            return Err(ProtocolError::invalid_params(
                crate::validation::session_name_error(&session),
            ));
        }
    }
    call_literal(arguments, &["workspace", operation])
}

pub(super) fn call_fast_observe(arguments: &Value) -> Result<Value, ProtocolError> {
    call_fast(arguments, "fast-observe", None)
}

pub(super) fn call_fast_act(arguments: &Value, config: &McpConfig) -> Result<Value, ProtocolError> {
    let command = required_string_array(arguments, "command")?;
    if command.is_empty() {
        return Err(ProtocolError::invalid_params(
            "command must contain an action",
        ));
    }
    validate_restricted_command(&command, config)?;
    call_fast(arguments, "fast-act", Some(json!(command).to_string()))
}

fn call_fast(
    arguments: &Value,
    command: &str,
    stdin: Option<String>,
) -> Result<Value, ProtocolError> {
    let mut args = vec![command.to_string()];
    if optional_bool(arguments, "full")?.unwrap_or(false) {
        args.push("--full".to_string());
    }
    call_cli_tool(arguments, args, stdin)
}

pub(super) fn call_workflow(arguments: &Value, config: &McpConfig) -> Result<Value, ProtocolError> {
    let payload = match (
        optional_value(arguments, "steps")?,
        optional_value(arguments, "jobs")?,
    ) {
        (Some(steps), None) => json!({"steps": steps}),
        (None, Some(jobs)) => json!({"jobs": jobs}),
        _ => return Err(ProtocolError::invalid_params("Supply either steps or jobs")),
    };
    if !permits_debug_batch(config) {
        inspect_workflow_commands(&payload, config)?;
    }
    call_cli_tool(
        arguments,
        vec!["workflow".to_string(), "run".to_string()],
        Some(payload.to_string()),
    )
}

fn inspect_workflow_commands(payload: &Value, config: &McpConfig) -> Result<(), ProtocolError> {
    let mut pending = Vec::new();
    if let Some(steps) = payload.get("steps") {
        push_steps(&mut pending, steps)?;
    }
    if let Some(jobs) = payload.get("jobs") {
        for job in required_array(jobs, "jobs")? {
            push_steps(&mut pending, &job["steps"])?;
        }
    }
    while let Some(step) = pending.pop() {
        match (step.get("command"), step.get("repeat"), step.get("if")) {
            (Some(command), None, None) => {
                let argv: Vec<String> = serde_json::from_value(command.clone()).map_err(|_| {
                    ProtocolError::invalid_params("A command must be an array of strings")
                })?;
                validate_restricted_command(&argv, config)?;
            }
            (None, Some(_), None) => push_steps(&mut pending, &step["steps"])?,
            (None, None, Some(_)) => {
                push_steps(&mut pending, &step["then"])?;
                if let Some(otherwise) = step.get("else") {
                    push_steps(&mut pending, otherwise)?;
                }
            }
            _ => {
                return Err(ProtocolError::invalid_params(
                    "A workflow step requires one of command, repeat, or if",
                ))
            }
        }
    }
    Ok(())
}

fn required_array<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], ProtocolError> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| ProtocolError::invalid_params(format!("{name} must be an array")))
}

fn push_steps<'a>(pending: &mut Vec<&'a Value>, value: &'a Value) -> Result<(), ProtocolError> {
    pending.extend(required_array(value, "steps")?);
    Ok(())
}

fn permits_debug_batch(config: &McpConfig) -> bool {
    config
        .profiles
        .iter()
        .any(|profile| matches!(profile, ToolProfile::All | ToolProfile::Debug))
}

pub(super) fn validate_restricted_command(
    command: &[String],
    config: &McpConfig,
) -> Result<(), ProtocolError> {
    if permits_debug_batch(config) {
        return Ok(());
    }
    crate::local::workflow::validate_command(command).map_err(ProtocolError::invalid_params)?;
    let flags = crate::flags::try_parse_flags(&[]).map_err(ProtocolError::invalid_params)?;
    let parsed = crate::commands::parse_batch_command(command, &flags)
        .map_err(|error| ProtocolError::invalid_params(error.format()))?;
    if let Some(tool) = corresponding_tool(&parsed) {
        if config.allows(tool) {
            return Ok(());
        }
    }
    Err(ProtocolError::invalid_params(
        "The active MCP profiles do not allow this command in a batch, workflow, or fast act",
    ))
}

fn corresponding_tool(command: &Value) -> Option<&'static str> {
    Some(match command["action"].as_str()? {
        "navigate" => TOOL_OPEN,
        "back" => TOOL_BACK,
        "forward" => TOOL_FORWARD,
        "reload" => TOOL_RELOAD,
        "snapshot" => TOOL_SNAPSHOT,
        "click" => TOOL_CLICK,
        "dblclick" => TOOL_DBLCLICK,
        "fill" => TOOL_FILL,
        "type" => TOOL_TYPE,
        "press" => TOOL_PRESS,
        "hover" => TOOL_HOVER,
        "focus" => TOOL_FOCUS,
        "check" => TOOL_CHECK,
        "uncheck" => TOOL_UNCHECK,
        "select" => TOOL_SELECT,
        "scroll" => TOOL_SCROLL,
        "scrollintoview" => TOOL_SCROLL_INTO_VIEW,
        "gettext" => TOOL_GET_TEXT,
        "innerhtml" => TOOL_GET_HTML,
        "inputvalue" => TOOL_GET_VALUE,
        "getattribute" => TOOL_GET_ATTR,
        "count" => TOOL_GET_COUNT,
        "boundingbox" => TOOL_GET_BOX,
        "styles" => TOOL_GET_STYLES,
        "url" => TOOL_GET_URL,
        "title" => TOOL_GET_TITLE,
        "isvisible" => TOOL_IS_VISIBLE,
        "isenabled" => TOOL_IS_ENABLED,
        "ischecked" => TOOL_IS_CHECKED,
        "wait" if command.get("selector").is_some() => TOOL_WAIT_FOR_SELECTOR,
        "wait" if command.get("text").is_some() => TOOL_WAIT_FOR_TEXT,
        "wait" => TOOL_WAIT_MS,
        "waitforloadstate" => TOOL_WAIT_FOR_LOAD,
        "waitforurl" => TOOL_WAIT_FOR_URL,
        "waitforfunction" => TOOL_WAIT_FOR_FUNCTION,
        "tab_list" => TOOL_TAB_LIST,
        "tab_new" => TOOL_TAB_NEW,
        "tab_switch" => TOOL_TAB_SWITCH,
        "tab_close" => TOOL_TAB_CLOSE,
        "tab_keep" => TOOL_TAB_KEEP,
        "window_new" => TOOL_WINDOW_NEW,
        "mainframe" => TOOL_FRAME_MAIN,
        "frame" => TOOL_FRAME_SWITCH,
        "evaluate" => TOOL_EVAL,
        "dialog" if command["response"] == "status" => TOOL_DIALOG_STATUS,
        "dialog" if command["response"] == "accept" => TOOL_DIALOG_ACCEPT,
        "dialog" if command["response"] == "dismiss" => TOOL_DIALOG_DISMISS,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Capture = (
        Result<Value, ProtocolError>,
        Vec<Vec<String>>,
        Vec<Option<String>>,
    );

    fn capture(config: &McpConfig, name: &str, arguments: Value) -> Capture {
        RECORDED_ARGV.with(|r| *r.borrow_mut() = Some(Vec::new()));
        RECORDED_STDIN.with(|r| *r.borrow_mut() = Some(Vec::new()));
        let result = call_tool(Some(&json!({"name": name, "arguments": arguments})), config);
        let argv = RECORDED_ARGV.with(|r| r.borrow_mut().take().unwrap());
        let stdin = RECORDED_STDIN.with(|r| r.borrow_mut().take().unwrap());
        (result, argv, stdin)
    }

    fn tabs() -> McpConfig {
        McpConfig::from_profiles(vec![ToolProfile::Core, ToolProfile::Tabs])
    }

    #[test]
    fn workspaces_reuse_explicit_cli_session() {
        let config = tabs();
        for (tool, operation) in [
            (TOOL_WORKSPACE_CREATE, "create"),
            (TOOL_WORKSPACE_SWITCH, "switch"),
            (TOOL_WORKSPACE_CLOSE, "close"),
            (TOOL_HANDOFF, "handoff"),
            (TOOL_RESUME, "resume"),
        ] {
            assert!(!McpConfig::core().allows(tool));
            let (result, argv, stdin) = capture(&config, tool, json!({"session": "work-one"}));
            assert!(result.is_ok(), "{operation}");
            assert_eq!(
                argv[0],
                ["--json", "--session", "work-one", "workspace", operation]
            );
            assert_eq!(stdin, [None]);
            for arguments in [json!({}), json!({"session": "--help"})] {
                let (result, argv, _) = capture(&config, tool, arguments);
                assert!(result.is_err(), "{operation}");
                assert!(argv.is_empty());
            }
        }
        let (result, argv, _) = capture(&config, TOOL_WORKSPACE_LIST, json!({}));
        assert!(result.is_ok());
        assert_eq!(argv[0], ["--json", "workspace", "list"]);
    }

    #[test]
    fn fast_tools_pass_full_and_command_as_cli_arguments_and_stdin() {
        let config = tabs();
        let (result, argv, stdin) = capture(&config, TOOL_FAST_OBSERVE, json!({"full": true}));
        assert!(result.is_ok());
        assert_eq!(argv[0], ["--json", "fast-observe", "--full"]);
        assert_eq!(stdin, [None]);
        let command = json!(["click", "@e1"]);
        let (result, argv, stdin) = capture(&config, TOOL_FAST_ACT, json!({"command": command}));
        assert!(result.is_ok());
        assert_eq!(argv[0], ["--json", "fast-act"]);
        assert_eq!(
            serde_json::from_str::<Value>(stdin[0].as_deref().unwrap()).unwrap(),
            command
        );
    }

    #[test]
    fn workflow_passes_jobs_and_steps_as_json_stdin() {
        let steps = json!([{"command": ["snapshot", "-i"]}, {
            "if": {"pointer": "/visible", "equals": true},
            "then": [{"repeat": 2, "steps": [{"command": ["click", "@e1"]}]}],
        }]);
        let jobs = json!([{"session": "one", "steps": steps}, {"session": "two", "steps": steps}]);
        for input in [json!({"steps": steps}), json!({"jobs": jobs})] {
            let (result, argv, stdin) = capture(&tabs(), TOOL_WORKFLOW_RUN, input.clone());
            assert!(result.is_ok());
            assert_eq!(argv[0], ["--json", "workflow", "run"]);
            assert_eq!(
                serde_json::from_str::<Value>(stdin[0].as_deref().unwrap()).unwrap(),
                input
            );
        }
    }

    #[test]
    fn tabs_profile_batch_checks_each_command_and_debug_batch_keeps_existing_access() {
        let config = tabs();
        assert!(config.allows(TOOL_BATCH));
        assert!(!McpConfig::core().allows(TOOL_BATCH));
        let (result, argv, stdin) =
            capture(&config, TOOL_BATCH, json!({"commands": [["click", "@e1"]]}));
        assert!(result.is_ok());
        assert_eq!(argv[0], ["--json", "batch"]);
        assert_eq!(stdin[0].as_deref(), Some("[[\"click\",\"@e1\"]]"));
        for (name, arguments) in [
            (
                TOOL_BATCH,
                json!({"commands": [["state", "load", "local.json"]]}),
            ),
            (TOOL_FAST_ACT, json!({"command": ["get", "html", "body"]})),
            (
                TOOL_WORKFLOW_RUN,
                json!({"steps": [{"if": {"pointer": "/visible", "equals": false}, "then": [{"command": ["get", "html", "body"]}]}]}),
            ),
        ] {
            let (result, argv, _) = capture(&config, name, arguments);
            assert!(result.is_err(), "{name}");
            assert!(argv.is_empty(), "{name}");
        }
        let debug = McpConfig::from_profiles(vec![ToolProfile::Debug]);
        let (result, argv, _) = capture(&debug, TOOL_BATCH, json!({"commands": [["eval", "1"]]}));
        assert!(result.is_ok());
        assert_eq!(argv[0], ["--json", "batch"]);
    }
}
