use crate::{
    Action, ActionRequest, AdapterError, DeliverySemantics, ErrorCode, InteractionLease,
    InteractionPolicy,
};

use super::{
    ref_action_context::RefActionContext, ref_action_dispatched::DispatchedAction,
    ref_action_wait_context::RefActionWaitContext, ref_action_wait_evidence::failed_check,
};

pub(super) fn authorize_explicit_focus(request: &mut ActionRequest, window_verified: bool) {
    if matches!(request.action, Action::SetFocus)
        && request.policy == InteractionPolicy::headless()
        && window_verified
    {
        request.policy = InteractionPolicy::headed();
    }
}

pub(crate) fn can_retry(
    context: RefActionWaitContext<'_>,
    request: &ActionRequest,
    error: &AdapterError,
) -> bool {
    request.policy == InteractionPolicy::headless()
        && error.disposition == DeliverySemantics::not_delivered()
        && fallback_required(&request.action, error)
        && context.adapter.auto_foreground_for_ref(context.entry)
}

fn fallback_required(action: &Action, error: &AdapterError) -> bool {
    let details = error.details.as_ref();
    if failed_check(error, "enabled")
        || failed_check(error, "visible")
        || failed_check(error, "editable")
    {
        return false;
    }
    let foreground_required = error.code == ErrorCode::PolicyDenied
        && details
            .and_then(|details| details.get("foreground_effect"))
            .and_then(serde_json::Value::as_bool)
            == Some(true);
    match action {
        Action::Click | Action::DoubleClick | Action::RightClick | Action::TripleClick => {
            foreground_required
                || failed_check(error, "supported_action")
                || pointer_blocked(error)
                || details.and_then(|details| details.get("rungs")).is_some()
        }
        Action::TypeText(_) => {
            error.code == ErrorCode::PolicyDenied
                && (failed_check(error, "supported_action") || foreground_required)
        }
        _ => false,
    }
}

fn pointer_blocked(error: &AdapterError) -> bool {
    failed_check(error, "receives_events")
        || error.details.as_ref().is_some_and(|details| {
            details["kind"] == "pointer_required"
                || details["checks"].as_array().is_some_and(|checks| {
                    checks.iter().any(|check| {
                        check["check"] == "receives_events"
                            && check["status"] == "unknown"
                            && check["hit_test"]["occluded"].as_u64().unwrap_or(0) > 0
                    })
                })
        })
}

pub(crate) fn retry(
    target: RefActionContext<'_>,
    mut request: ActionRequest,
    lease: &InteractionLease,
) -> Result<DispatchedAction, AdapterError> {
    let window = target
        .adapter
        .resolve_ref_focus_window(target.entry, lease.deadline())?;
    let pointer = request.action.requires_hit_test();
    let _foreground = target
        .adapter
        .temporary_foreground(&window, lease, pointer)?;
    request.policy = InteractionPolicy::headed();
    request.physical_pointer_only = pointer;
    super::dispatch_resolved_landing(target, request, lease, None)
        .map_err(super::into_adapter_error)
}

#[cfg(test)]
#[path = "ref_action_foreground_tests.rs"]
mod tests;
