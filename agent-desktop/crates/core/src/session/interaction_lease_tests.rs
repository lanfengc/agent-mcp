use super::{InteractionLease, interaction_lease_timeout};
use crate::{Deadline, ErrorCode};

#[test]
fn a_guarded_lease_carries_its_deadline_and_no_contention() {
    let deadline = Deadline::after(100).unwrap();
    let lease = InteractionLease::guarded(deadline, ()).unwrap();

    assert_eq!(lease.deadline(), deadline);
    assert_eq!(lease.contention_count(), 0);
}

#[test]
fn renewing_a_lease_replaces_only_the_deadline() {
    let lease = InteractionLease::guarded(Deadline::after(100).unwrap(), ()).unwrap();
    let renewed = lease.with_deadline(Deadline::after(200).unwrap());

    assert_ne!(renewed.deadline(), lease.deadline());
    assert_eq!(renewed.contention_count(), lease.contention_count());
}

#[test]
fn a_platform_lease_reports_the_contention_it_earned() {
    let deadline = Deadline::after(100).unwrap();
    let lease = InteractionLease::guarded_with_contention(deadline, (), 7);

    assert_eq!(lease.contention_count(), 7);
    assert_eq!(lease.with_deadline(deadline).contention_count(), 7);
}

#[test]
fn lease_timeout_is_not_delivered_and_safe_to_retry() {
    let error = interaction_lease_timeout(
        Deadline::after(30).unwrap(),
        serde_json::json!({ "kind": "lock_timeout" }),
    );

    assert_eq!(error.code, ErrorCode::Timeout);
    assert_eq!(error.details.as_ref().unwrap()["kind"], "lock_timeout");
    assert!(error.message.contains("Another agent-desktop command held"));
    assert!(error.suggestion.as_deref().unwrap().contains("Retry"));
    let payload = crate::ErrorPayload::from_app_error(&crate::AppError::Adapter(error));
    let disposition = serde_json::to_value(payload.disposition).unwrap();
    assert_eq!(disposition["delivery"], "not_delivered");
    assert_eq!(disposition["retry"], "safe");
}
