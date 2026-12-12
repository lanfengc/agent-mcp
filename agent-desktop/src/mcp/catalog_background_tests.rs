use super::{parse, tool_at};
use serde_json::{Map, Value};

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
        ("link_name".into(), Value::from("显示设置")),
    ]);
    let cli = parse(&tool, &arguments).expect("menu-select parses");
    let Some(crate::cli::Commands::MenuSelect(args)) = cli.command else {
        panic!("menu-select command");
    };
    assert_eq!(args.link_name, "显示设置");
    assert_eq!(args.timeout_ms, 15_000);
}
