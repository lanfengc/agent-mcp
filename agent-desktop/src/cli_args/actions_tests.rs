use super::*;
use crate::cli_args::drag::DragCliArgs;
use clap::CommandFactory;

/// F2 regression: `TypeArgs`, `SetValueArgs`, `SelectArgs`, `ScrollArgs`,
/// `HoverArgs`, and `DragCliArgs` previously had no `--timeout-ms` field at
/// all, so the auto-wait budget these commands' CLI docs promise was
/// unreachable for them. Each pair below proves the paired clap/serde default
/// (5000) actually fires from both entry points: clap's `default_value_t`
/// covers the CLI, and `#[serde(default = "default_ref_timeout_ms")]` covers
/// batch JSON, since clap defaults never fire during `serde_json::from_value`.
#[test]
fn type_args_cli_omitted_timeout_scales_with_the_text() {
    let args = TypeArgs::try_parse_from(["type", "@e1", "hello"]).unwrap();
    assert_eq!(args.timeout_ms, None);
    assert_eq!(args.effective_timeout_ms(), 5150);
}

#[test]
fn type_args_cli_explicit_timeout_is_honored() {
    let args = TypeArgs::try_parse_from(["type", "@e1", "hello", "--timeout-ms", "1500"]).unwrap();
    assert_eq!(args.effective_timeout_ms(), 1500);
}

#[test]
fn type_args_batch_json_omitted_timeout_scales_with_the_text() {
    let args: TypeArgs =
        serde_json::from_value(serde_json::json!({ "ref_id": "@e1", "text": "hello" })).unwrap();
    assert_eq!(args.effective_timeout_ms(), 5150);
}

#[test]
fn set_value_args_cli_omitted_timeout_defaults_to_5000() {
    let args = SetValueArgs::try_parse_from(["set-value", "@e1", "value"]).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn set_value_args_batch_json_omitted_timeout_defaults_to_5000() {
    let args: SetValueArgs =
        serde_json::from_value(serde_json::json!({ "ref_id": "@e1", "value": "v" })).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn select_args_cli_omitted_timeout_defaults_to_5000() {
    let args = SelectArgs::try_parse_from(["select", "@e1", "choice"]).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn select_args_batch_json_omitted_timeout_defaults_to_5000() {
    let args: SelectArgs =
        serde_json::from_value(serde_json::json!({ "ref_id": "@e1", "value": "choice" })).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn scroll_args_cli_omitted_timeout_defaults_to_5000() {
    let args = ScrollArgs::try_parse_from(["scroll", "@e1"]).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn scroll_args_batch_json_omitted_timeout_defaults_to_5000() {
    let args: ScrollArgs = serde_json::from_value(serde_json::json!({ "ref_id": "@e1" })).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn hover_args_cli_omitted_timeout_defaults_to_5000() {
    let args = HoverArgs::try_parse_from(["hover", "@e1"]).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn hover_args_batch_json_omitted_timeout_defaults_to_5000() {
    let args: HoverArgs = serde_json::from_value(serde_json::json!({ "ref_id": "@e1" })).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

#[test]
fn hover_help_discloses_stateless_duration_rejection() {
    let help = HoverArgs::command().render_long_help().to_string();
    assert!(help.contains("positive values are rejected in stateless mode"));
    assert!(help.contains("wait <ms>"));
}

#[test]
fn hover_click_accepts_cli_and_batch_points() {
    let cli = HoverClickArgs::try_parse_from([
        "hover-click",
        "--window-id",
        "w-42",
        "--anchor",
        "50,30",
        "--item",
        "80,70",
        "--away",
        "20,20",
        "--template-png",
        "iVBORw0KGgo=",
    ])
    .unwrap();
    assert_eq!(cli.anchor, "50,30");
    assert_eq!(cli.timeout_ms, 5000);
    let batch: HoverClickArgs = serde_json::from_value(serde_json::json!({
        "window_id": "w-42", "anchor": "50,30", "item": "80,70",
        "away": "20,20", "template_png": "iVBORw0KGgo=",
    }))
    .unwrap();
    assert_eq!(batch.item, "80,70");
}

#[test]
fn menu_select_accepts_cli_and_batch_points_with_default_deadline() {
    let cli = MenuSelectArgs::try_parse_from([
        "menu-select",
        "--window-id",
        "w-42",
        "--anchor",
        "50,30",
        "--item",
        "80,70",
        "--away",
        "20,20",
        "--link-name",
        "显示设置",
    ])
    .unwrap();
    assert_eq!(cli.link_name, "显示设置");
    assert_eq!(cli.timeout_ms, 15_000);
    let batch: MenuSelectArgs = serde_json::from_value(serde_json::json!({
        "window_id": "w-42", "anchor": "50,30", "item": "80,70",
        "away": "20,20", "link_name": "显示设置",
    }))
    .unwrap();
    assert_eq!(batch.timeout_ms, 15_000);
}

#[test]
fn mouse_move_batch_json_accepts_background_window() {
    let args: MouseMoveArgs = serde_json::from_value(serde_json::json!({
        "xy": "13,152", "window_id": "w-42", "client": true
    }))
    .unwrap();
    assert_eq!(args.window_id.as_deref(), Some("w-42"));
    assert!(args.client);
    assert!(args.capture_id.is_none());
}

#[test]
fn hover_window_parses_in_cli_and_legacy_batch_json() {
    let cli = HoverArgs::try_parse_from([
        "hover",
        "--xy",
        "13,152",
        "--window-id",
        "w-42",
        "--client",
        "--duration",
        "25",
    ])
    .unwrap();
    assert_eq!(cli.window_id.as_deref(), Some("w-42"));
    assert_eq!(cli.duration, Some(25));
    let batch: HoverArgs = serde_json::from_value(serde_json::json!({
        "xy": "13,152", "window_id": "w-42", "client": true, "duration": 25
    }))
    .unwrap();
    assert!(batch.client);
    assert_eq!(batch.duration, Some(25));
}

#[test]
fn drag_cli_args_cli_omitted_timeout_defaults_to_5000() {
    let args = DragCliArgs::try_parse_from(["drag", "--from", "@e1", "--to", "@e2"]).unwrap();
    assert_eq!(args.timeout_ms, 5000);
    assert_eq!(args.target.from.as_deref(), Some("@e1"));
    assert_eq!(args.target.to.as_deref(), Some("@e2"));
}

#[test]
fn drag_cli_args_batch_json_omitted_timeout_defaults_to_5000() {
    let args: DragCliArgs =
        serde_json::from_value(serde_json::json!({ "from": "@e1", "to": "@e2" })).unwrap();
    assert_eq!(args.timeout_ms, 5000);
}

/// F10 regression: `MouseClickArgs`/`MousePointArgs` (mouse-click, mouse-down,
/// mouse-up) previously had no `--modifiers` flag at all — only mouse-wheel
/// carried one — so a chorded click was unreachable from the CLI. Each pair
/// proves the repeatable flag parses on the CLI and that legacy batch JSON
/// without the key still deserializes (serde default empty), matching
/// `MouseWheelArgs`'s existing contract.
#[test]
fn mouse_click_args_cli_modifiers_repeatable_flag_parses() {
    let args = MouseClickArgs::try_parse_from([
        "mouse-click",
        "--xy",
        "10,20",
        "--modifiers",
        "cmd",
        "--modifiers",
        "shift",
    ])
    .unwrap();
    assert_eq!(args.modifiers, vec!["cmd".to_string(), "shift".to_string()]);
}

#[test]
fn mouse_click_args_cli_omitted_modifiers_defaults_to_empty() {
    let args = MouseClickArgs::try_parse_from(["mouse-click", "--xy", "10,20"]).unwrap();
    assert!(args.modifiers.is_empty());
}

#[test]
fn mouse_click_args_batch_json_without_modifiers_key_still_deserializes() {
    let args: MouseClickArgs =
        serde_json::from_value(serde_json::json!({ "xy": "10,20" })).unwrap();
    assert!(args.modifiers.is_empty());
}

#[test]
fn mouse_point_args_cli_modifiers_repeatable_flag_parses() {
    let args =
        MousePointArgs::try_parse_from(["mouse-down", "--xy", "10,20", "--modifiers", "ctrl"])
            .unwrap();
    assert_eq!(args.modifiers, vec!["ctrl".to_string()]);
}

#[test]
fn mouse_point_args_cli_omitted_modifiers_defaults_to_empty() {
    let args = MousePointArgs::try_parse_from(["mouse-up", "--xy", "10,20"]).unwrap();
    assert!(args.modifiers.is_empty());
}

#[test]
fn mouse_point_args_batch_json_without_modifiers_key_still_deserializes() {
    let args: MousePointArgs =
        serde_json::from_value(serde_json::json!({ "xy": "10,20" })).unwrap();
    assert!(args.modifiers.is_empty());
}

#[test]
fn type_args_with_an_interval_budget_the_spread_plus_each_keystroke() {
    let paced = TypeArgs::try_parse_from(["type", "@e1", "abc", "--interval-ms", "100"]).unwrap();
    assert_eq!(paced.effective_timeout_ms(), 300 + 5_090);

    let explicit = TypeArgs::try_parse_from([
        "type",
        "@e1",
        "abc",
        "--interval-ms",
        "100",
        "--timeout-ms",
        "500",
    ])
    .unwrap();
    assert_eq!(explicit.effective_timeout_ms(), 300 + 3 * 500);

    let untimed = TypeArgs::try_parse_from([
        "type",
        "@e1",
        "abc",
        "--interval-ms",
        "100",
        "--timeout-ms",
        "0",
    ])
    .unwrap();
    assert_eq!(untimed.effective_timeout_ms(), 300 + 5_090);

    assert!(TypeArgs::try_parse_from(["type", "@e1", "abc", "--interval-ms", "0"]).is_err());
}

#[test]
fn mouse_click_args_window_form_parses() {
    let args = MouseClickArgs::try_parse_from([
        "mouse-click",
        "--window-id",
        "w-4",
        "--window-xy",
        "12,30",
    ])
    .unwrap();
    assert_eq!(args.background.window_id.as_deref(), Some("w-4"));
    assert_eq!(args.window_xy.as_deref(), Some("12,30"));
    assert!(args.xy.is_none());
}

#[test]
fn mouse_click_args_window_form_conflicts_with_absolute_xy() {
    assert!(
        MouseClickArgs::try_parse_from([
            "mouse-click",
            "--xy",
            "10,20",
            "--window-id",
            "w-4",
            "--window-xy",
            "1,2",
        ])
        .is_err()
    );
}

#[test]
fn mouse_click_args_window_flags_require_each_other_and_a_point() {
    assert!(MouseClickArgs::try_parse_from(["mouse-click", "--window-id", "w-4"]).is_err());
    assert!(MouseClickArgs::try_parse_from(["mouse-click", "--window-xy", "1,2"]).is_err());
    assert!(MouseClickArgs::try_parse_from(["mouse-click"]).is_err());
}

#[test]
fn mouse_click_args_batch_json_window_form_deserializes() {
    let args: MouseClickArgs = serde_json::from_value(
        serde_json::json!({ "window_id": "w-4", "window_xy": "12,30", "count": 2 }),
    )
    .unwrap();
    assert_eq!(args.background.window_id.as_deref(), Some("w-4"));
    assert_eq!(args.window_xy.as_deref(), Some("12,30"));
    assert_eq!(args.count, 2);
}
