use super::*;
use clap::Parser;
use clap::error::ErrorKind;

fn sample(schema: &Value) -> Value {
    let item = if schema["type"] == "array" {
        &schema["items"]
    } else {
        schema
    };
    let value = match (item["type"].as_str(), item["enum"].get(0)) {
        (_, Some(first)) => first.clone(),
        (Some("boolean"), _) => Value::Bool(true),
        (Some("integer" | "number"), _) => Value::from(1),
        _ => Value::from("x"),
    };
    if schema["type"] == "array" {
        Value::Array(vec![value])
    } else {
        value
    }
}

fn parse(tool: &Tool, arguments: &Map<String, Value>) -> Result<Cli, clap::Error> {
    let argv = tool
        .argv(arguments)
        .expect("schema-shaped arguments build argv");
    Cli::try_parse_from(std::iter::once("agent-desktop".to_string()).chain(argv))
}

#[test]
fn every_schema_property_is_accepted_by_the_cli_parser() {
    let mut checked = 0;
    for tool in tools() {
        let definition = tool.definition();
        let properties = definition["inputSchema"]["properties"]
            .as_object()
            .expect("properties")
            .clone();
        for (key, schema) in &properties {
            let mut arguments = Map::new();
            arguments.insert(key.clone(), sample(schema));
            let Err(error) = parse(&tool, &arguments) else {
                checked += 1;
                continue;
            };
            let plain_string = schema["type"] == "string" && schema.get("enum").is_none();
            let tolerated = matches!(
                error.kind(),
                ErrorKind::MissingRequiredArgument | ErrorKind::ArgumentConflict
            ) || (plain_string && error.kind() == ErrorKind::ValueValidation);
            assert!(
                tolerated,
                "{} rejected its own schema property '{key}': {error}",
                tool.name
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "only {checked} properties were checked");
}

#[test]
fn every_tool_runs_the_command_it_is_named_after() {
    for tool in tools() {
        let error = match parse(&tool, &Map::new()) {
            Ok(cli) => {
                let command = cli.command.expect("a command");
                assert_eq!(command.name(), tool.path[0], "{}", tool.name);
                continue;
            }
            Err(error) => error,
        };
        assert!(
            error.kind() == ErrorKind::MissingRequiredArgument,
            "{} failed to parse with no arguments: {error}",
            tool.name
        );
    }
}

#[test]
fn tool_names_are_unique_and_valid_for_every_major_client() {
    let names = tools()
        .into_iter()
        .map(|tool| tool.name)
        .collect::<Vec<_>>();
    let unique = names.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique.len(), names.len(), "duplicate tool names: {names:?}");
    for name in &names {
        assert!(
            name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "{name} is not a portable tool name"
        );
    }
}

#[test]
fn unknown_arguments_and_wrong_types_are_reported_not_passed_through() {
    let tool = tools()
        .into_iter()
        .find(|tool| tool.path == ["skills", "get"])
        .expect("skills get tool");
    let mut arguments = Map::new();
    arguments.insert("name".into(), Value::from("desktop"));
    arguments.insert("full".into(), Value::from(true));
    arguments.insert("reference".into(), Value::Null);
    assert_eq!(
        tool.argv(&arguments).unwrap(),
        ["skills", "get", "--full", "--", "desktop"]
    );
    arguments.insert("full".into(), Value::from("yes"));
    assert!(tool.argv(&arguments).unwrap_err().contains("boolean"));
    arguments.remove("full");
    arguments.insert("headed".into(), Value::from(true));
    assert!(
        tool.argv(&arguments)
            .unwrap_err()
            .contains("Unknown argument 'headed'")
    );
}

#[test]
fn sandbox_exec_keeps_nested_arguments_after_the_delimiter() {
    let tool = tool_at(&["sandbox", "exec"]);
    let nested_args = [
        "snapshot".to_string(),
        "--app".to_string(),
        "Finder".to_string(),
        "--headed".to_string(),
        "--trace=/tmp/owned".to_string(),
        "--session=x".to_string(),
    ];
    let mut arguments = Map::new();
    arguments.insert("name".into(), Value::from("dev"));
    arguments.insert(
        "args".into(),
        Value::Array(nested_args.iter().cloned().map(Value::String).collect()),
    );

    let argv = tool
        .argv(&arguments)
        .expect("sandbox exec arguments build argv");
    let mut option_shaped = arguments.clone();
    option_shaped.insert("name".into(), Value::from("--help"));
    tool.argv(&option_shaped)
        .expect_err("a name shaped like an option never reaches the host parser");
    assert_eq!(
        argv,
        [
            "sandbox",
            "exec",
            "dev",
            "--",
            "snapshot",
            "--app",
            "Finder",
            "--headed",
            "--trace=/tmp/owned",
            "--session=x",
        ]
    );

    let cli = parse(&tool, &arguments).expect("sandbox exec tool arguments parse");
    assert!(!cli.interaction.headed);
    assert!(cli.trace.is_none());
    assert!(cli.identity.session.is_none());
    let Some(crate::cli::Commands::Sandbox(args)) = cli.command else {
        panic!("sandbox exec command");
    };
    let crate::cli_args::sandbox::SandboxActionCli::Exec(exec) = args.action else {
        panic!("sandbox exec action");
    };
    assert_eq!(exec.name, "dev");
    assert_eq!(exec.args, nested_args);
}

fn tool_at(path: &[&str]) -> Tool {
    tools()
        .into_iter()
        .find(|tool| tool.path == path)
        .expect("tool exists")
}

#[test]
fn press_tool_exposes_background_key_and_unicode_text_arguments() {
    let tool = tool_at(&["press"]);
    let properties = &tool.definition()["inputSchema"]["properties"];
    for name in ["combo", "text", "window_id", "receiver_hwnd", "background"] {
        assert!(properties.get(name).is_some(), "missing {name}");
    }

    let arguments = Map::from_iter([
        ("text".into(), Value::from("A中😀")),
        ("window_id".into(), Value::from("w-42")),
        ("receiver_hwnd".into(), Value::from("w-77")),
    ]);
    let cli = parse(&tool, &arguments).expect("Unicode text call parses");
    let Some(crate::cli::Commands::Press(press)) = cli.command else {
        panic!("press command");
    };
    assert_eq!(press.text.as_deref(), Some("A中😀"));
    assert_eq!(press.receiver_hwnd.as_deref(), Some("w-77"));
    assert_eq!(press.window_id.as_deref(), Some("w-42"));

    let arguments = Map::from_iter([
        ("combo".into(), Value::from("return")),
        ("window_id".into(), Value::from("w-42")),
        ("background".into(), Value::Bool(true)),
    ]);
    let cli = parse(&tool, &arguments).expect("background key call parses");
    let Some(crate::cli::Commands::Press(press)) = cli.command else {
        panic!("press command");
    };
    assert_eq!(press.combo.as_deref(), Some("return"));
    assert!(press.background);
}

#[test]
fn mouse_move_tool_exposes_background_window_arguments() {
    let tool = tool_at(&["mouse-move"]);
    let properties = &tool.definition()["inputSchema"]["properties"];
    for name in ["xy", "window_id", "capture_id", "client"] {
        assert!(properties.get(name).is_some(), "missing {name}");
    }
    let arguments = Map::from_iter([
        ("xy".into(), Value::from("13,152")),
        ("window_id".into(), Value::from("w-42")),
        ("client".into(), Value::Bool(true)),
    ]);
    let cli = parse(&tool, &arguments).expect("background move call parses");
    let Some(crate::cli::Commands::MouseMove(movement)) = cli.command else {
        panic!("mouse-move command");
    };
    assert_eq!(movement.window_id.as_deref(), Some("w-42"));
    assert!(movement.client);
}

#[test]
fn hover_tool_exposes_window_dwell_arguments() {
    let tool = tool_at(&["hover"]);
    let properties = &tool.definition()["inputSchema"]["properties"];
    for name in ["xy", "window_id", "capture_id", "client", "duration"] {
        assert!(properties.get(name).is_some(), "missing {name}");
    }
    let arguments = Map::from_iter([
        ("xy".into(), Value::from("13,152")),
        ("window_id".into(), Value::from("w-42")),
        ("duration".into(), Value::from(25)),
    ]);
    let cli = parse(&tool, &arguments).expect("background hover call parses");
    let Some(crate::cli::Commands::Hover(hover)) = cli.command else {
        panic!("hover command");
    };
    assert_eq!(hover.window_id.as_deref(), Some("w-42"));
    assert_eq!(hover.duration, Some(25));
}

#[test]
fn mouse_wheel_tool_exposes_background_window_coordinate_spaces() {
    let tool = tool_at(&["mouse-wheel"]);
    let definition = tool.definition();
    assert_eq!(definition["name"], "desktop_mouse_wheel");
    let properties = &definition["inputSchema"]["properties"];
    for name in ["x", "y", "dx", "dy", "window_id", "capture_id", "client"] {
        assert!(properties.get(name).is_some(), "missing {name}");
    }
    let arguments = Map::from_iter([
        ("x".into(), Value::from(12)),
        ("y".into(), Value::from(34)),
        ("window_id".into(), Value::from("w-42")),
        ("client".into(), Value::Bool(true)),
    ]);
    let cli = parse(&tool, &arguments).expect("background wheel parses");
    let Some(crate::cli::Commands::MouseWheel(args)) = cli.command else {
        panic!("mouse-wheel command");
    };
    assert_eq!(args.background.window_id.as_deref(), Some("w-42"));
    assert!(args.background.client);
}

#[test]
fn hover_click_tool_requires_window_points_and_template() {
    let tool = tool_at(&["hover-click"]);
    let definition = tool.definition();
    assert_eq!(definition["name"], "desktop_hover_click");
    let required = definition["inputSchema"]["required"].as_array().unwrap();
    for name in ["window_id", "anchor", "item", "away", "template_png"] {
        assert!(required.contains(&Value::from(name)), "missing {name}");
    }
    let arguments = Map::from_iter([
        ("window_id".into(), Value::from("w-42")),
        ("anchor".into(), Value::from("50,30")),
        ("item".into(), Value::from("80,70")),
        ("away".into(), Value::from("20,20")),
        ("template_png".into(), Value::from("iVBORw0KGgo=")),
        ("timeout_ms".into(), Value::from(5000)),
    ]);
    let cli = parse(&tool, &arguments).expect("hover-click parses");
    let Some(crate::cli::Commands::HoverClick(args)) = cli.command else {
        panic!("hover-click command");
    };
    assert_eq!(args.item, "80,70");
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn menu_select_tool_requires_window_points_and_link_name() {
    let tool = tool_at(&["menu-select"]);
    let definition = tool.definition();
    assert_eq!(definition["name"], "desktop_menu_select");
    let required = definition["inputSchema"]["required"].as_array().unwrap();
    for name in ["window_id", "anchor", "item", "away", "link_name"] {
        assert!(required.contains(&Value::from(name)), "missing {name}");
    }
    let arguments = Map::from_iter([
        ("window_id".into(), Value::from("w-42")),
        ("anchor".into(), Value::from("50,30")),
        ("item".into(), Value::from("80,70")),
        ("away".into(), Value::from("20,20")),
        ("link_name".into(), Value::from("商品列表")),
    ]);
    let cli = parse(&tool, &arguments).expect("menu-select parses");
    let Some(crate::cli::Commands::MenuSelect(args)) = cli.command else {
        panic!("menu-select command");
    };
    assert_eq!(args.link_name, "商品列表");
    assert_eq!(args.timeout_ms, 15_000);
}

#[test]
fn flag_shaped_values_stay_values_and_never_become_flags() {
    let hostile = "--headed --trace=/tmp/owned -- --session=x";
    let mut arguments = Map::new();
    arguments.insert("app".into(), Value::from(hostile));
    let cli = parse(&tool_at(&["snapshot"]), &arguments).expect("parses");
    assert!(!cli.interaction.headed && cli.trace.is_none() && cli.identity.session.is_none());
    let Some(crate::cli::Commands::Snapshot(snapshot)) = cli.command else {
        panic!("snapshot");
    };
    assert_eq!(snapshot.scope.app.as_deref(), Some(hostile));

    let mut arguments = Map::new();
    arguments.insert("ref_id".into(), Value::from("@s8f3k2p9:e1"));
    arguments.insert("text".into(), Value::from(hostile));
    let cli = parse(&tool_at(&["type"]), &arguments).expect("parses");
    assert!(!cli.interaction.headed && cli.trace.is_none() && cli.identity.session.is_none());
    let Some(crate::cli::Commands::Type(typed)) = cli.command else {
        panic!("type");
    };
    assert_eq!(typed.text.as_deref(), Some(hostile));
}

#[test]
fn global_flags_cannot_be_set_per_call() {
    let tool = tool_at(&["snapshot"]);
    for global in [
        "headed",
        "session",
        "agent_id",
        "trace",
        "trace_strict",
        "wait_for",
        "debug",
    ] {
        let mut arguments = Map::new();
        arguments.insert(global.into(), Value::from("x"));
        let error = tool.argv(&arguments).expect_err(global);
        assert!(error.contains("Unknown argument"), "{global}: {error}");
    }
}

#[test]
fn stdin_input_is_not_exposed_to_mcp_calls() {
    for path in [["type"], ["set-value"], ["clipboard-set"]] {
        let tool = tool_at(&path);
        assert!(
            tool.definition()["inputSchema"]["properties"]
                .get("stdin")
                .is_none()
        );
        let arguments = Map::from_iter([("stdin".into(), Value::Bool(true))]);
        assert!(
            tool.argv(&arguments)
                .unwrap_err()
                .contains("Unknown argument 'stdin'")
        );
    }
}
