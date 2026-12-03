use super::parse_swipe_points;
use crate::adb::Adb;
use crate::commands::Ctx;
use crate::policy::Policy;
use serde_json::json;

#[test]
fn explicit_swipe_requires_two_nonnegative_points() {
    assert_eq!(
        parse_swipe_points("100,800 100,200").unwrap(),
        [100, 800, 100, 200]
    );
    assert!(parse_swipe_points("100,800").is_err());
    assert!(parse_swipe_points("-1,800 100,200").is_err());
}

#[test]
fn negative_scroll_limit_fails_before_device_access() {
    let adb = Adb::discover(None, Some("test".to_string()));
    let policy = Policy::default();
    let home = tempfile::tempdir().unwrap();
    let ctx = Ctx {
        adb: &adb,
        policy: &policy,
        home: home.path(),
    };
    let error = super::scroll_to(&ctx, &json!({"target":"text=Go", "max":-1})).unwrap_err();
    assert_eq!(error.code, "INVALID_ARGS");
}
