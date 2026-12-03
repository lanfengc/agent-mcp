use super::*;
use crate::adb::Adb;
use crate::policy::Policy;

#[test]
fn validates_all_nested_steps_before_running() {
    let flow = r#"{"steps":[{"tap":"text=Save"},{"if":{"text":"x","else":[{"not_a_step":1}]}}]}"#;
    assert_eq!(Plan::parse(flow).err().unwrap().code, "FLOW_UNKNOWN_STEP");
    assert!(Plan::parse(r#"{"steps":[{"wait":-1}]}"#).is_err());
    assert!(Plan::parse(r#"{"steps":[{"wait":0,"tap":"x"}]}"#).is_err());
    assert!(Plan::parse(r#"{"steps":[{"input":{"text":"x","device":"second-phone"}}]}"#).is_err());
    let plan =
        Plan::parse(r#"{"steps":[{"repeat":{"steps":[{"input":{"text":"ok","target":"n2"}}]}}]}"#)
            .unwrap();
    assert!(plan.steps[0].check_selectors().is_err());
}

#[test]
fn nested_repeat_counts_steps_and_read_only_rejects_nested_writes() {
    let adb = Adb::discover(None, Some("test-device".into()));
    let policy = Policy {
        read_only: true,
        allow_destructive: false,
    };
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx {
        adb: &adb,
        policy: &policy,
        home: dir.path(),
    };
    let flow = r#"{"name":"smoke","steps":[{"repeat":{"times":3,"steps":[{"wait":0}]}}]}"#;
    let data = call(&ctx, "android_run_flow", &json!({"flow":flow})).unwrap();
    assert_eq!(data["passed"], 3);
    assert_eq!(data["steps"][2]["step"], 3);
    let path = dir.path().join("flow.json");
    fs::write(
        &path,
        r#"{"steps":[{"if":{"text":"x","then":[{"tap":"text=OK"}]}}]}"#,
    )
    .unwrap();
    assert_eq!(
        call(&ctx, "android_run_flow", &json!({"flow":path}))
            .unwrap_err()
            .code,
        "PERM_DENIED"
    );
}

#[test]
fn assertions_check_every_text_and_the_foreground_package() {
    let plan = Plan::parse(
        r#"{"steps":[{"assert":{"text":["主","编辑"],"package":"demo","node_count_min":2}}]}"#,
    )
    .unwrap();
    let Step::Atomic(_, Action::Assert(check)) = &plan.steps[0] else {
        panic!("expected assertion")
    };
    let mut snap =
        json!({"package":"demo","nodes":[{"text":"主页"},{"text":"编辑"}],"node_count":2});
    assert!(check.check(&snap).is_ok());
    snap["nodes"][1]["text"] = json!("查看");
    assert_eq!(check.check(&snap).unwrap_err().code, "ASSERT_FAILED");
}
