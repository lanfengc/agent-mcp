use super::{compact_node, meaningful, parse_nodes};
use crate::adb::Adb;
use crate::commands::Ctx;
use crate::policy::Policy;
use serde_json::json;

#[test]
fn hierarchy_ids_use_unfiltered_depth_first_order() {
    let xml = r#"<hierarchy><node class="android.view.View" bounds="[0,0][100,100]" enabled="true"><node class="android.widget.TextView" text="Hello" bounds="[2,2][40,20]" enabled="true"/><node class="android.widget.Button" text="Go" clickable="true" bounds="[2,30][40,60]" enabled="true"/></node></hierarchy>"#;
    let nodes = parse_nodes(xml).unwrap();
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0]["id"], "n0");
    assert_eq!(nodes[1]["parent"], "n0");
    assert_eq!(nodes[2]["id"], "n2");
    assert!(!meaningful(&nodes[0]));
    assert!(meaningful(&nodes[1]));
    assert_eq!(compact_node(&nodes[2])["text"], "Go");
}

#[test]
fn node_cache_can_be_replaced_without_cross_device_references() {
    let home = tempfile::tempdir().unwrap();
    let adb_a = Adb::discover(None, Some("serial-a".to_string()));
    let adb_b = Adb::discover(None, Some("serial-b".to_string()));
    let policy = Policy::default();
    let a = Ctx {
        adb: &adb_a,
        policy: &policy,
        home: home.path(),
    };
    let b = Ctx {
        adb: &adb_b,
        policy: &policy,
        home: home.path(),
    };
    super::save(&a, &json!({"nodes":[{"id":"n0"}]})).unwrap();
    super::save(&a, &json!({"nodes":[{"id":"n1"}]})).unwrap();
    assert_eq!(super::load(&a).unwrap()["nodes"][0]["id"], "n1");
    assert!(super::load(&b).is_err());
}
