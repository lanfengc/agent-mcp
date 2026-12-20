use super::*;

fn arguments(steps: Value) -> Map<String, Value> {
    json!({ "window_id": "w-17", "steps": steps, "timeout_ms": 2000 })
        .as_object()
        .unwrap()
        .clone()
}

#[test]
fn targets_every_step_and_requests_the_canonical_stopping_batch() {
    let argv = argv(&arguments(json!([
        { "command": "press", "args": { "text": "hello", "receiver_hwnd": "92" } },
        { "command": "wait", "args": { "element": "@s17:e1", "predicate": "value", "value": "hello" } },
        { "command": "wait", "args": { "text": "Saved" } },
    ]))).unwrap();
    assert_eq!(
        &argv[..5],
        [
            "batch",
            "--stop-on-error",
            "--target-window=w-17",
            "--timeout-ms=2000",
            "--"
        ]
    );
    let steps: Value = serde_json::from_str(&argv[5]).unwrap();
    assert_eq!(steps[0]["args"]["background"], true);
    assert_eq!(steps[0]["args"]["window_id"], "w-17");
    assert_eq!(steps[1]["args"]["element"], "@s17:e1");
    assert!(steps[1]["args"]["window_id"].is_null());
    assert_eq!(steps[2]["args"]["window_id"], "w-17");
}

#[test]
fn rejects_cross_window_or_foreground_escape_hatches_before_execution() {
    for step in [
        json!({"command": "mouse-click", "args": {"window_id": "w-99", "xy": "8,2"}}),
        json!({"command": "mouse-click", "args": {"restore_minimized": true, "xy": "8,2"}}),
        json!({"command": "mouse-click", "args": {"cursor_fallback": true, "xy": "8,2"}}),
        json!({"command": "press", "args": {"text": "hello"}}),
        json!({"command": "press", "args": {"text": "\u{16}", "receiver_hwnd": "92"}}),
        json!({"command": "click", "session": "s-other", "args": {"ref_id": "@one:e1"}}),
        json!({"command": "wait", "args": {"app": "Example", "text": "Status"}}),
        json!({"command": "wait", "args": {"event": "focus-changed", "text": "Status"}}),
        json!({"command": "restore", "args": {}}),
    ] {
        assert!(argv(&arguments(json!([step]))).is_err(), "{step}");
    }
}

#[test]
fn failed_wait_preserves_the_delivered_action_and_forbids_replay() {
    let output = result(json!({
        "version": "2.7", "ok": true, "command": "batch",
        "data": {
            "stopped": {"reason": "stop_on_error", "index": 1},
            "not_started_entries": 1,
            "results": [
                {"ok": true, "execution": "completed", "command": "mouse-click",
                    "data": {"disposition": {"delivery": "delivered_unverified", "retry": "unsafe"}}},
                {"ok": false, "execution": "completed", "command": "wait",
                    "error": {"code": "TIMEOUT"}}
            ]
        }
    }));
    assert_eq!(output["ok"], false);
    assert_eq!(output["error"]["code"], "TIMEOUT");
    assert_eq!(output["error"]["disposition"]["retry"], "unsafe");
    let details = &output["error"]["details"];
    assert_eq!(details["not_started_entries"], 1);
    assert_eq!(details["summary"]["successful_steps"], 1);
    assert_eq!(details["summary"]["satisfied_waits"], 0);
    assert_eq!(
        details["results"][0]["data"]["disposition"]["delivery"],
        "delivered_unverified"
    );
}

#[test]
fn a_passed_wait_is_separate_from_the_preceding_action_disposition() {
    let output = result(json!({
        "ok": true, "command": "batch",
        "data": { "not_started_entries": 0, "results": [
            {"ok": true, "execution": "completed", "command": "press",
                "data": {"disposition": {"delivery": "delivered_unverified"}}},
            {"ok": true, "execution": "completed", "command": "wait",
                "data": {"found": true}}
        ]}
    }));
    assert_eq!(output["ok"], true);
    assert_eq!(output["data"]["summary"]["satisfied_waits"], 1);
    assert_eq!(
        output["data"]["results"][0]["data"]["disposition"]["delivery"],
        "delivered_unverified"
    );
}

#[test]
fn missing_receipt_marks_delivery_uncertain() {
    for output in [
        missing_result(),
        result(json!({ "ok": true, "command": "batch", "data": { "results": [] } })),
    ] {
        assert_eq!(output["ok"], false);
        assert_eq!(
            output["error"]["disposition"]["delivery"],
            "delivery_uncertain"
        );
        assert_eq!(output["error"]["disposition"]["retry"], "unsafe");
    }
}

#[test]
fn timeout_before_any_step_dispatched_is_reported_as_not_delivered() {
    let output = result(json!({
        "ok": true,
        "command": "batch",
        "data": {
            "stopped": { "reason": "deadline", "index": 0 },
            "not_started_entries": 2,
            "results": [{
                "ok": false, "command": "click", "execution": "not_started",
                "error": { "code": "TIMEOUT" }
            }]
        }
    }));
    assert_eq!(output["error"]["code"], "TIMEOUT");
    assert_eq!(output["error"]["disposition"]["delivery"], "not_delivered");
    assert_eq!(output["error"]["details"]["not_started_entries"], 2);
}
