use super::*;
use serde_json::json;

fn denied_check(name: &str) -> AdapterError {
    AdapterError::new(ErrorCode::PolicyDenied, "policy refused")
        .with_details(json!({"checks": [{"check": name, "status": "fail"}]}))
        .unsent()
}

#[test]
fn only_missing_delivery_and_blocked_pointer_routes_qualify() {
    for check in ["supported_action", "receives_events"] {
        assert!(fallback_required(&Action::Click, &denied_check(check)));
    }
    for check in ["visible", "enabled", "stable", "policy"] {
        assert!(!fallback_required(&Action::Click, &denied_check(check)));
    }
    assert!(!fallback_required(
        &Action::Check,
        &denied_check("supported_action")
    ));
}

#[test]
fn keyboard_fallback_requires_a_missing_semantic_type_route() {
    let action = Action::TypeText("sample".to_owned());
    assert!(fallback_required(
        &action,
        &denied_check("supported_action")
    ));
    assert!(!fallback_required(&action, &denied_check("editable")));
}

#[test]
fn a_mixed_hit_test_with_observed_occlusion_can_switch_to_the_foreground() {
    let error = AdapterError::new(ErrorCode::ActionFailed, "click point is covered")
        .with_details(json!({"checks": [{
            "check": "receives_events",
            "status": "unknown",
            "hit_test": {"occluded": 2, "unknown": 3}
        }]}))
        .unsent();
    assert!(fallback_required(&Action::Click, &error));
    let unknown = AdapterError::new(ErrorCode::ActionFailed, "click point is unknown")
        .with_details(json!({"checks": [{
            "check": "receives_events",
            "status": "unknown",
            "hit_test": {"occluded": 0, "unknown": 5}
        }]}))
        .unsent();
    assert!(!fallback_required(&Action::Click, &unknown));
}

#[test]
fn an_explicit_focus_request_only_promotes_when_the_platform_allows_the_window() {
    let mut focus = ActionRequest::headless(Action::SetFocus);
    authorize_explicit_focus(&mut focus, false);
    assert!(!focus.policy.allow_focus_steal);
    authorize_explicit_focus(&mut focus, true);
    assert!(focus.policy.allow_focus_steal);
    let mut click = ActionRequest::headless(Action::Click);
    authorize_explicit_focus(&mut click, true);
    assert!(!click.policy.allow_focus_steal);
}
