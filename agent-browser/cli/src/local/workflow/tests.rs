use std::sync::{Barrier, Mutex};

use super::*;

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

#[test]
fn accepts_page_actions_and_literal_text() {
    for args in [
        &["open", "https://example.test"][..],
        &["fill", "#box", "--", "--profile"],
        &["press", "Enter"],
        &["select", "#select", "option"],
        &["wait", "#panel", "--state", "attached", "--timeout", "30"],
        &["wait", "--text", "Done"],
        &["eval", "document.title"],
        &["snapshot", "-i"],
        &["get", "title"],
        &["is", "visible", "#panel"],
        &["tab", "new", "--label", "panel", "about:blank"],
        &["tab", "close", "t2"],
        &["tab", "keep", "live", "t2"],
        &["scroll", "down", "-5", "--selector", "#panel"],
    ] {
        assert!(validate_command(&argv(args)).is_ok(), "{args:?}");
    }
}

#[test]
fn rejects_global_controls_host_actions_and_bad_arguments() {
    for args in [
        &["open", "https://example.test", "--profile", "other"][..],
        &["open"],
        &["get", "title", "--session", "other"],
        &["get", "title", "-h"],
        &["get", "title", "extra"],
        &["get", "cdp-url"],
        &["eval", "--stdin"],
        &["eval", " "],
        &["click"],
        &["close"],
        &["tab", "close", "t1", "t2"],
        &["tab", "--bad"],
        &["wait", "--download", "file.txt"],
        &["wait", "1", "--text", "two waits"],
        &["scroll", "up", "huge"],
        &["snapshot", "--depth", "two"],
        &["workspace", "handoff"],
        &["workflow", "run", "{}"],
        &["fast", "click"],
        &["flow", "run"],
        &["screenshot"],
    ] {
        assert!(validate_command(&argv(args)).is_err(), "{args:?}");
    }
}

#[test]
fn validates_unselected_branches_and_workspace_conflicts_before_send() {
    let send = |_: &str, _: &[String]| panic!("must not send invalid workflow");
    let invalid_branch = json!({
        "steps": [
            {"command": ["is", "visible", "#a"]},
            {"if": {"pointer": "/visible", "equals": true},
             "then": [{"command": ["get", "title"]}],
             "else": [{"command": ["close"]}]}
        ]
    });
    let error = run(&invalid_branch, "default", send).unwrap_err();
    assert!(error.contains("/steps/1/else/0"), "{error}");

    let collision = json!({"jobs": [
        {"session": "Work---One", "steps": [{"command": ["get", "title"]}]},
        {"session": "work-one", "steps": [{"command": ["get", "url"]}]}
    ]});
    assert!(parse(&collision, "default")
        .err()
        .unwrap()
        .contains("distinct workspace paths"));
}

#[test]
fn validates_bounds_and_unknown_fields() {
    let command = json!({"command": ["get", "title"]});
    let repeat = |count, steps| json!({"repeat": count, "steps": [steps]});
    let mut too_deep = command.clone();
    for _ in 0..8 {
        too_deep = repeat(1, too_deep);
    }
    for plan in [
        json!({"steps": [{"command": ["get", "title"], "unexpected": true}]}),
        json!({"steps": [{ "command": ["get", 2] }]}),
        json!({"steps": [{"repeat": 1.5, "steps": [command.clone()]}]}),
        json!({"steps": [{"repeat": 0, "steps": [command.clone()]}]}),
        json!({"steps": [{"repeat": 21, "steps": [command.clone()]}]}),
        json!({"steps": [{"if": {"pointer": "/bad~3", "equals": true}, "then": []}]}),
        json!({"steps": [repeat(11, repeat(20, command))]}),
        json!({"steps": [too_deep]}),
        json!({"steps": []}),
        json!({"steps": [], "jobs": []}),
        json!({"jobs": [{"session": "one", "steps": [{"command": ["get", "title"]}]}]}),
    ] {
        assert!(parse(&plan, "default").is_err(), "{plan}");
    }
}

fn single(plan: &Value, send: &SendCommand<'_>) -> Value {
    match parse(plan, "test").unwrap() {
        Plan::Single(job) => run_job(job, send),
        Plan::Parallel(_) => panic!("expected a single job"),
    }
}

#[test]
fn runs_strict_conditions_and_tracks_repeated_steps() {
    let plan = json!({"steps": [
        {"command": ["is", "visible", "#first"]},
        {"repeat": 2, "steps": [
            {"if": {"pointer": "/visible", "equals": true},
             "then": [{"command": ["get", "url"]}],
             "else": [{"command": ["get", "title"]}]}
        ]}
    ]});
    let calls = Mutex::new(Vec::new());
    let result = single(&plan, &|_, args| {
        calls.lock().unwrap().push(args[1].clone());
        Ok(json!({"visible": "true"}))
    });
    assert_eq!(*calls.lock().unwrap(), ["visible", "title", "title"]);
    assert_eq!(result["success"], true);
    assert_eq!(result["steps"][1]["path"], "/steps/1/steps/0/else/0");
    assert_eq!(result["steps"][1]["iterations"], json!([1]));
    assert_eq!(result["steps"][2]["iterations"], json!([2]));
}

#[test]
fn missing_value_stops_before_branch_and_reports_no_attempt() {
    let plan = json!({"steps": [
        {"command": ["get", "title"]},
        {"if": {"pointer": "/missing", "equals": null}, "then": [{"command": ["click", "#a"]}]},
        {"command": ["click", "#b"]}
    ]});
    let result = single(&plan, &|_, args| {
        assert_eq!(args[0], "get");
        Ok(json!({}))
    });
    assert_eq!(result["success"], false);
    assert_eq!(result["steps"].as_array().unwrap().len(), 2);
    assert_eq!(result["failure"]["path"], "/steps/1");
    assert_eq!(result["failure"]["code"], "condition_value_missing");
    assert_eq!(result["failure"]["attempted"], false);
}

#[test]
fn redacts_failed_arguments_and_stops_without_retry() {
    let plan = json!({"steps": [
        {"command": ["fill", "#password", "sensitive_value"]},
        {"command": ["click", "#submit"]}
    ]});
    let mut_calls = Mutex::new(0);
    let result = single(&plan, &|_, _| {
        *mut_calls.lock().unwrap() += 1;
        Err("Selector failed for text sensitive_value".into())
    });
    assert_eq!(*mut_calls.lock().unwrap(), 1);
    assert_eq!(result["failure"]["command"], "fill");
    assert_eq!(result["failure"]["code"], "command_failed");
    assert_eq!(result["failure"]["attempted"], true);
    assert!(!result.to_string().contains("sensitive_value"));
}

#[test]
fn records_handoff_as_unattempted() {
    let plan = json!({"steps": [{"command": ["click", "#a"]}]});
    let result = single(&plan, &|_, _| Err("workspace_handed_off".into()));
    assert_eq!(result["failure"]["code"], "workspace_handed_off");
    assert_eq!(result["failure"]["attempted"], false);
}

#[test]
fn exposes_only_canonical_confirmation_ids() {
    let plan = json!({"steps": [{"command": ["click", "#a"]}]});
    let genuine = single(&plan, &|_, _| Err("confirmation_required: r238".into()));
    assert_eq!(genuine["failure"]["code"], "confirmation_required");
    assert_eq!(genuine["failure"]["attempted"], false);
    assert_eq!(genuine["failure"]["confirmation_id"], "r238");

    let invalid = single(
        &plan,
        &|_, _| Err("confirmation_required: r7 secret".into()),
    );
    assert_eq!(invalid["failure"]["code"], "confirmation_required");
    assert!(invalid["failure"].get("confirmation_id").is_none());
    assert!(!invalid.to_string().contains("secret"));
}

#[test]
fn parallel_jobs_overlap_and_keep_input_order_after_one_fails() {
    let plan = json!({"jobs": [
        {"session": "b", "steps": [{"command": ["get", "url"]}, {"command": ["get", "title"]}]},
        {"session": "a", "steps": [{"command": ["get", "url"]}, {"command": ["get", "title"]}]}
    ]});
    let Plan::Parallel(jobs) = parse(&plan, "test").unwrap() else {
        panic!("expected parallel jobs");
    };
    let barrier = Barrier::new(2);
    let result = run_parallel(jobs, &|session, args| {
        if args[1] == "url" {
            barrier.wait();
        }
        if session == "b" {
            assert_eq!(args[1], "url");
            Err("timeout".into())
        } else {
            Ok(json!({"result": args[1]}))
        }
    });
    assert_eq!(result["success"], false);
    assert_eq!(result["jobs"][0]["session"], "b");
    assert_eq!(result["jobs"][0]["failure"]["path"], "/jobs/0/steps/0");
    assert_eq!(result["jobs"][0]["failure"]["code"], "timeout");
    assert_eq!(result["jobs"][1]["session"], "a");
    assert_eq!(result["jobs"][1]["steps"].as_array().unwrap().len(), 2);
}
