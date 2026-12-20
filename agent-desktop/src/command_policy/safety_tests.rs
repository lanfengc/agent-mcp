use super::*;
use clap::Parser;

fn policy(read_only: bool, allowed: Option<Vec<&str>>) -> SafetyPolicy {
    SafetyPolicy {
        background_only: false,
        read_only,
        allowed_commands: allowed.map(|entries| entries.into_iter().map(str::to_string).collect()),
        audit_log: None,
    }
}

fn command(arguments: &[&str]) -> Commands {
    let mut argv = vec!["agent-desktop"];
    argv.extend_from_slice(arguments);
    crate::cli::Cli::try_parse_from(argv)
        .expect("command parses")
        .command
        .expect("subcommand is present")
}

fn audited_policy(test: &str) -> (SafetyPolicy, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "agent-desktop-safety-{test}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.jsonl"))
        .unwrap();
    let policy = SafetyPolicy {
        background_only: false,
        read_only: false,
        allowed_commands: None,
        audit_log: Some(Mutex::new(file)),
    };
    (policy, dir)
}

fn logged_record(policy: SafetyPolicy, dir: &std::path::Path) -> (String, Value) {
    drop(policy);
    let logged = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    std::fs::remove_dir_all(dir).ok();
    let record = serde_json::from_str(logged.trim()).unwrap();
    (logged, record)
}

fn mouse_click() -> Commands {
    Commands::MouseClick(crate::cli_args::actions::MouseClickArgs {
        xy: Some("10,20".into()),
        window_xy: None,
        button: "left".into(),
        count: 1,
        modifiers: Vec::new(),
        background: crate::cli_args::actions::BackgroundClickFlags {
            background: true,
            window_id: Some("w-1".into()),
            capture_id: None,
            restore_minimized: false,
            cursor_fallback: false,
            semantic: false,
            client: false,
        },
    })
}

#[test]
fn background_only_admits_observation_and_targeted_input() {
    let mut strict = policy(false, None);
    strict.background_only = true;
    for args in [
        &["list-windows"][..],
        &["screenshot", "--window-id", "w-1", "shot.png"],
        &["restore", "--window-id", "w-1"],
        &[
            "press",
            "--window-id",
            "w-1",
            "--receiver-hwnd",
            "w-2",
            "--text",
            "测试",
        ],
        &["press", "Enter", "--window-id", "w-1"],
        &["mouse-click", "--window-id", "w-1", "--xy", "2,3"],
        &["mouse-click", "--window-id", "w-1", "--window-xy", "2,3"],
        &["mouse-wheel", "--window-id", "w-1", "--x", "2", "--y", "3"],
        &["click", "@s8f3k2p9:e1"],
        &["set-value", "@s8f3k2p9:e1", "123"],
        &[
            "batch",
            r#"[{"command":"version"},{"command":"press","args":{"window_id":"w-1","combo":"tab"}}]"#,
        ],
    ] {
        strict
            .admit(&command(args), false)
            .unwrap_or_else(|err| panic!("{args:?} {err}"));
    }
    assert_eq!(
        strict.admit(&mouse_click(), true).unwrap_err().code(),
        "POLICY_DENIED"
    );
    strict.read_only = true;
    assert_eq!(
        strict.admit(&mouse_click(), false).unwrap_err().code(),
        "POLICY_DENIED"
    );
}

#[test]
fn background_only_blocks_foreground_paths_before_dispatch() {
    let mut strict = policy(false, None);
    strict.background_only = true;
    for args in [
        &["clipboard-get"][..],
        &["clipboard-set", "text"],
        &["clipboard-clear"],
        &["focus", "@s8f3k2p9:e1"],
        &["session", "start", "--cursor"],
        &["launch", "Fixture"],
        &["restore", "--app", "Fixture"],
        &["press", "--window-id", "w-1", "--text", "unpinned"],
        &["press", "enter", "--app", "Fixture"],
        &["press", "ctrl+c", "--window-id", "w-1", "--force"],
        &["press", "ctrl+v", "--background", "--window-id", "w-1"],
        &["press", "a", "--window-id", "w-1"],
        &[
            "press",
            "--text",
            "\u{16}",
            "--window-id",
            "w-1",
            "--receiver-hwnd",
            "w-2",
        ],
        &["mouse-click", "--xy", "1,2"],
        &[
            "mouse-click",
            "--window-id",
            "w-1",
            "--xy",
            "1,2",
            "--cursor-fallback",
        ],
        &[
            "mouse-click",
            "--window-id",
            "w-1",
            "--xy",
            "1,2",
            "--restore-minimized",
        ],
        &["mouse-move", "--xy", "1,2"],
        &["mouse-wheel", "--x", "1", "--y", "2"],
    ] {
        let cmd = command(args);
        assert!(policy(false, None).admit(&cmd, false).is_ok());
        let error = strict.admit(&cmd, false).unwrap_err();
        assert_eq!(error.code(), "POLICY_DENIED", "{args:?}");
        let AppError::Adapter(error) = error else {
            panic!()
        };
        assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    }
}

#[test]
fn background_only_preflights_the_entire_batch() {
    let mut strict = policy(false, None);
    strict.background_only = true;
    let batch = command(&[
        "batch",
        r#"[
        {"command":"mouse-click","args":{"window_id":"w-1","xy":"2,3"}},
        {"command":"mouse-click","args":{"window_id":"w-1","xy":"2,3","cursor_fallback":true}}
    ]"#,
    ]);
    let error = strict.admit(&batch, false).unwrap_err();
    assert_eq!(error.code(), "POLICY_DENIED");
    let AppError::Adapter(error) = error else {
        panic!()
    };
    assert_eq!(error.details.unwrap()["batch_index"], 1);
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
}

#[test]
fn read_only_denies_a_mutating_command() {
    let error = policy(true, None).check(&mouse_click()).unwrap_err();

    assert_eq!(error.code(), "POLICY_DENIED");
    assert!(policy(true, None).check(&Commands::Version).is_ok());
}

#[test]
fn read_only_denies_hover_click() {
    let request = command(&[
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
    ]);
    assert_eq!(
        policy(true, None).check(&request).unwrap_err().code(),
        "POLICY_DENIED"
    );
}

#[test]
fn read_only_denies_menu_select() {
    let request = command(&[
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
        "Menu item",
    ]);
    assert_eq!(
        policy(true, None).check(&request).unwrap_err().code(),
        "POLICY_DENIED"
    );
}

#[test]
fn read_only_allows_a_read_command() {
    assert!(policy(true, None).check_command("snapshot", false).is_ok());
}

#[test]
fn read_only_allows_a_command_that_only_writes_a_file_the_caller_named() {
    let read_only = policy(true, None);

    for arguments in [
        &["screenshot", "--window-id", "w-123", "shot.png"][..],
        &["clipboard-get", "--out", "clipboard.png"],
        &["trace", "export"],
    ] {
        assert!(
            read_only.check(&command(arguments)).is_ok(),
            "{arguments:?}"
        );
    }
}

#[test]
fn read_only_still_denies_every_command_that_acts_on_the_desktop() {
    let read_only = policy(true, None);

    for arguments in [
        &["click", "@e1"][..],
        &["clipboard-set", "text"],
        &["session", "start"],
        &["permissions", "--request"],
    ] {
        let error = read_only.check(&command(arguments)).unwrap_err();
        assert_eq!(error.code(), "POLICY_DENIED", "{arguments:?}");
    }
}

#[test]
fn no_refusal_suggests_removing_the_policy() {
    let refusals = [
        policy(true, None).check_command("batch", true),
        policy(false, Some(vec!["snapshot"])).check_command("mouse-click", true),
        policy(true, None).check_command("mouse-click", true),
    ];

    for refusal in refusals {
        let error = refusal.unwrap_err();
        let suggestion = error.suggestion().unwrap_or_default().to_ascii_lowercase();
        assert!(!suggestion.is_empty());
        assert!(!suggestion.contains("unset"), "{suggestion}");
    }
}

#[test]
fn allowlist_denies_a_command_that_is_not_listed() {
    let error = policy(false, Some(vec!["snapshot"]))
        .check_command("mouse-click", true)
        .unwrap_err();

    assert_eq!(error.code(), "POLICY_DENIED");
}

#[test]
fn allowlist_admits_a_listed_command() {
    assert!(
        policy(false, Some(vec!["snapshot", "mouse-click"]))
            .check_command("mouse-click", true)
            .is_ok()
    );
}

#[test]
fn a_restrictive_policy_refuses_batch() {
    let error = policy(true, None).check_command("batch", true).unwrap_err();

    assert_eq!(error.code(), "POLICY_DENIED");
    assert!(
        error
            .suggestion()
            .unwrap_or_default()
            .contains("individually")
    );
}

#[test]
fn observation_needs_screenshot_access_unless_tree_only() {
    let only_tree = policy(true, Some(vec!["snapshot"]));
    let read = policy(true, Some(vec!["snapshot", "screenshot"]));
    for mode in ["auto", "image", "ocr", "tree"] {
        let request = command(&["snapshot", "--observe", mode, "--window-id", "fixture"]);
        assert_eq!(only_tree.check(&request).is_ok(), mode == "tree");
        assert!(read.check(&request).is_ok());
    }
}

#[test]
fn an_unrestricted_policy_allows_mutation() {
    assert!(
        policy(false, None)
            .check_command("mouse-click", true)
            .is_ok()
    );
}

#[test]
fn audit_records_outcome_without_the_command_output() {
    let (policy, dir) = audited_policy("direct");
    let result: Result<Value, AppError> = Ok(json!({ "secret": "not-for-the-log" }));

    policy.audit("snapshot", &result, Duration::from_millis(3));
    let (logged, record) = logged_record(policy, &dir);

    assert_eq!(record["command"], "snapshot");
    assert_eq!(record["ok"], true);
    assert!(!logged.contains("not-for-the-log"));
}

#[test]
fn a_relaunched_command_is_audited_with_its_exit_code() {
    let (policy, dir) = audited_policy("relaunched");

    policy.audit_relaunched("mouse-click", 1, Duration::from_millis(7));
    let (_, record) = logged_record(policy, &dir);

    assert_eq!(record["command"], "mouse-click");
    assert_eq!(record["ok"], false);
    assert_eq!(record["relaunched"], true);
    assert_eq!(record["exit_code"], 1);
}
