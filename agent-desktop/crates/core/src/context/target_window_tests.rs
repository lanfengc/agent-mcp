use super::*;

#[test]
fn batch_context_preserves_qualified_window_ownership() {
    let context = CommandContext::default()
        .with_target_window(
            serde_json::from_value(serde_json::json!({
                "id": "w-12", "title": "Example", "app_name": "Example", "pid": 7,
                "process_instance": "first", "is_focused": false, "is_minimized": false
            }))
            .unwrap(),
        )
        .for_batch_item(None)
        .unwrap();
    let mut entry: RefEntry = serde_json::from_value(serde_json::json!({
        "pid": 7, "process_instance": "first", "role": "button", "available_actions": ["press"]
    }))
    .unwrap();
    assert_eq!(
        context.check_ref_window(&entry).unwrap_err().code(),
        "POLICY_DENIED"
    );
    entry.source.source_window_id = Some("w-13".to_owned());
    assert_eq!(
        context.check_ref_window(&entry).unwrap_err().code(),
        "POLICY_DENIED"
    );
    entry.source.source_window_id = Some("w-12".to_owned());
    assert!(context.check_ref_window(&entry).is_ok());
    entry.process.process_instance = Some("second".to_owned());
    assert_eq!(
        context.check_ref_window(&entry).unwrap_err().code(),
        "POLICY_DENIED"
    );
}
