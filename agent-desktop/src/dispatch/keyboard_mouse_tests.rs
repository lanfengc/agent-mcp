use super::mouse_click;
use crate::cli_args::actions::MouseClickArgs;
use crate::test_noop_ops::NoopAdapter;
use agent_desktop_core::context::CommandContext;

use super::{DEFAULT_MAX_CAPTURE_AGE_MS, parse_max_capture_age};

#[test]
fn default_capture_age_is_ten_seconds() {
    assert_eq!(DEFAULT_MAX_CAPTURE_AGE_MS, 10_000);
}

#[test]
fn accepts_a_positive_millisecond_value() {
    assert_eq!(parse_max_capture_age("120000").unwrap(), 120_000);
    assert_eq!(parse_max_capture_age(" 250 ").unwrap(), 250);
}

#[test]
fn rejects_zero_and_values_above_the_limit() {
    assert!(parse_max_capture_age("0").is_err());
    assert!(parse_max_capture_age("86400001").is_err());
}

#[test]
fn rejects_a_non_numeric_value() {
    assert!(parse_max_capture_age("two minutes").is_err());
}

fn args(xy: Option<&str>, window_id: Option<&str>, window_xy: Option<&str>) -> MouseClickArgs {
    serde_json::from_value(serde_json::json!({
        "xy": xy, "window_id": window_id, "window_xy": window_xy
    }))
    .unwrap()
}

#[test]
fn mixed_or_missing_point_forms_are_invalid_args() {
    let context = CommandContext::default();
    for bad in [
        args(Some("1,2"), Some("w-1"), Some("3,4")),
        args(None, Some("w-1"), None),
        args(None, None, Some("3,4")),
        args(None, None, None),
    ] {
        let err = mouse_click(bad, &NoopAdapter, &context).unwrap_err();
        assert_eq!(err.code(), "INVALID_ARGS");
    }
}

#[test]
fn the_window_form_resolves_to_its_window_and_point() {
    let resolved = args(None, Some("w-1"), Some("3,4"))
        .resolved_point()
        .unwrap();
    assert_eq!(resolved, (3.0, 4.0, Some("w-1".to_string())));
}

#[test]
fn the_absolute_form_resolves_without_a_window() {
    let resolved = args(Some("1,2"), None, None).resolved_point().unwrap();
    assert_eq!(resolved, (1.0, 2.0, None));
}

#[test]
fn xy_with_a_window_keeps_the_background_message_route() {
    let mut click = args(Some("1,2"), Some("w-1"), None);
    click.background.client = true;
    assert_eq!(click.resolved_point().unwrap(), (1.0, 2.0, None));
    assert_eq!(click.background.window_id.as_deref(), Some("w-1"));
    click.background.client = false;
    click.background.capture_id = Some("capture".into());
    assert_eq!(click.resolved_point().unwrap(), (1.0, 2.0, None));
}

#[test]
fn window_xy_rejects_background_message_options_in_batch_json() {
    for (key, value) in [
        ("client", serde_json::json!(true)),
        ("capture_id", serde_json::json!("capture")),
        ("background", serde_json::json!(true)),
        ("restore_minimized", serde_json::json!(true)),
        ("cursor_fallback", serde_json::json!(true)),
        ("semantic", serde_json::json!(true)),
    ] {
        let mut input = serde_json::json!({"window_id": "w-1", "window_xy": "3,4"});
        input[key] = value;
        let click: MouseClickArgs = serde_json::from_value(input).unwrap();
        assert_eq!(click.resolved_point().unwrap_err().code(), "INVALID_ARGS");
    }
}

#[test]
fn window_form_reaches_the_adapter_without_headed_policy() {
    let err = mouse_click(
        args(None, Some("w-1"), Some("3,4")),
        &NoopAdapter,
        &CommandContext::default(),
    )
    .unwrap_err();

    assert_eq!(err.code(), "PLATFORM_NOT_SUPPORTED");
}
