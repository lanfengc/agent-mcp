use super::{check_selector_args, validate};
use serde_json::json;

#[test]
fn upstream_arguments_reject_unknown_fields_and_wrong_types() {
    assert_eq!(
        validate("android_tap", &json!({"target":"text=Go", "extra":true}))
            .unwrap_err()
            .code,
        "INVALID_ARGS"
    );
    assert_eq!(
        validate("android_snapshot", &json!({"full":"true"}))
            .unwrap_err()
            .code,
        "INVALID_ARGS"
    );
    assert_eq!(
        validate("android_scroll_to", &json!({"target":"Go", "max":1.5}))
            .unwrap_err()
            .code,
        "INVALID_ARGS"
    );
}

#[test]
fn upstream_required_fields_are_checked_before_device_access() {
    assert_eq!(
        validate("android_tap", &json!({})).unwrap_err().code,
        "INVALID_ARGS"
    );
    assert_eq!(
        validate("android_key", &json!({"name":" "}))
            .unwrap_err()
            .code,
        "INVALID_ARGS"
    );
    assert!(validate("android_devices", &json!({})).is_ok());
}

#[test]
fn default_mode_forbids_n_nodes_case_insensitively() {
    assert!(check_selector_args(&json!({"target":" n12 "})).is_err());
    assert!(check_selector_args(&json!({"target":"N3"})).is_err());
    assert!(check_selector_args(&json!({"target":"text=n12"})).is_ok());
}
