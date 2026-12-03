use agent_desktop_core::commands::batch::BatchCommand;
use serde_json::json;

use super::parse_command;

#[test]
fn legacy_batch_routes_hover_click_with_all_required_fields() {
    let command = parse_command(BatchCommand {
        command: "hover-click".into(),
        session: None,
        args: json!({
            "window_id": "w-42",
            "anchor": "50,30",
            "item": "80,70",
            "away": "20,20",
            "template_png": "iVBORw0KGgo=",
        }),
    })
    .unwrap();
    let crate::cli::Commands::HoverClick(args) = command else {
        panic!("hover-click command");
    };
    assert_eq!(args.window_id, "w-42");
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn legacy_batch_routes_menu_select_with_all_required_fields() {
    let command = parse_command(BatchCommand {
        command: "menu-select".into(),
        session: None,
        args: json!({
            "window_id": "w-42", "anchor": "50,30", "item": "80,70",
            "away": "20,20", "link_name": "商品列表",
        }),
    })
    .unwrap();
    let crate::cli::Commands::MenuSelect(args) = command else {
        panic!("menu-select command");
    };
    assert_eq!(args.link_name, "商品列表");
    assert_eq!(args.timeout_ms, 15_000);
}
