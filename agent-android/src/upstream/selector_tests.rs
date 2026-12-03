use super::{center, find};
use serde_json::json;

#[test]
fn node_id_uses_clickable_ancestor() {
    let nodes = vec![
        json!({"id":"n0","clickable":true,"editable":false,"bounds":[0,0,100,100],"center":[50,50]}),
        json!({"id":"n1","parent":"n0","clickable":false,"editable":false,"bounds":[10,10,30,30],"center":[20,20]}),
    ];
    let found = find(&nodes, "n1").unwrap();
    assert_eq!(found["id"], "n0");
    assert_eq!(center(&found).unwrap().x, 50);
}

#[test]
fn selectors_support_exact_text_suffix_and_nth() {
    let nodes = vec![
        json!({"id":"n0","text":"确定","resource_id":"pkg:id/ok","clickable":true,"bounds":[0,0,40,40],"center":[20,20]}),
        json!({"id":"n1","text":"确定","resource_id":"pkg:id/ok","clickable":true,"bounds":[50,0,90,40],"center":[70,20]}),
    ];
    assert_eq!(find(&nodes, "text=确定@2").unwrap()["id"], "n1");
    assert_eq!(find(&nodes, "id=ok").unwrap()["id"], "n0");
}

#[test]
fn coordinates_do_not_need_a_snapshot() {
    let found = find(&[], "360, 900").unwrap();
    assert_eq!(found["id"], "coord");
    assert_eq!(center(&found).unwrap().y, 900);
}

#[test]
fn invisible_nodes_fail_closed() {
    let nodes = vec![json!({"id":"n0","text":"hidden","bounds":[0,0,0,0],"center":[0,0]})];
    assert_eq!(find(&nodes, "n0").unwrap_err().code, "ELEMENT_INVISIBLE");
}

#[test]
fn companion_nodes_without_parents_use_smallest_clickable_container() {
    let nodes = vec![
        json!({"id":"n0","text":"Label","clickable":false,"bounds":[10,10,20,20],"center":[15,15]}),
        json!({"id":"n1","clickable":true,"bounds":[0,0,100,100],"center":[50,50]}),
        json!({"id":"n2","clickable":true,"bounds":[5,5,30,30],"center":[17,17]}),
    ];
    assert_eq!(find(&nodes, "text=Label").unwrap()["id"], "n2");
}
