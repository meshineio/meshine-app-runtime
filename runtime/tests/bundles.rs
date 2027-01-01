use meshine_runtime::{Runtime, bridge::Session};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn bundle(body: Value) -> Value {
    json!({"app":{"id":"example"}, "entry_screen":"main", "screens":{"main":{"id":"main","body":body}}})
}

#[test]
fn requires_matching_identity_entry_and_version() {
    let mut manifest = bundle(json!({"type":"text","text":"Hello"}));
    assert!(Runtime::load_bundle("other", manifest.clone(), BTreeMap::new()).is_err());
    manifest["screens"]["main"]["id"] = json!("other");
    assert!(Runtime::load_bundle("example", manifest.clone(), BTreeMap::new()).is_err());
    manifest["screens"]["main"]["id"] = json!("main");
    manifest["uses"] = json!({"files":"io.meshine.files/2"});
    let mut session = Session::new();
    let result = session.send(
        &json!({"op":"load_bundle","id":"example","bundle":manifest,
        "grants":{"files":{"service":{"id":"io.meshine.files/1"},"snapshot":{}}}})
        .to_string(),
    );
    assert!(result.contains("approved grants"));
}

#[test]
fn rejects_large_deep_and_wide_bundles() {
    let mut nested = json!({"type":"text","text":"End"});
    for _ in 0..18 {
        nested = json!({"type":"column","children":[nested]});
    }
    let mut wide = bundle(json!({"type":"text","text":"End"}));
    wide["extra"] = json!(vec![0; 10000]);
    for manifest in [
        bundle(nested),
        wide,
        bundle(json!({"type":"text","text":"x".repeat(8193)})),
    ] {
        assert!(Runtime::load_bundle("example", manifest, BTreeMap::new()).is_err());
    }
    assert!(
        Session::new()
            .send(&" ".repeat(1_048_577))
            .contains("size limit")
    );
}

#[test]
fn repeated_work_is_bounded_even_after_load() {
    let mut manifest = bundle(json!({
        "type":"column","for":"a in items","key":"a","children":[
            {"type":"text","for":"b in items","key":"b","text":"{{ a }} {{ b }}"}
        ]
    }));
    manifest["screens"]["main"]["state"] = json!({"items":[1,2]});
    let mut app = Runtime::load_bundle("example", manifest, BTreeMap::new()).unwrap();
    let before = app.render().unwrap();
    let many =
        meshine_runtime::Value::List((0..100).map(meshine_runtime::Value::Integer).collect());
    assert!(
        app.update("items", many)
            .unwrap_err()
            .contains("render limit")
    );
    assert_eq!(app.render().unwrap(), before);
}

#[test]
fn local_and_registered_screens_expose_the_same_metadata() {
    let mut local = Session::new();
    let mut registered = Session::new();
    let mut manifest = bundle(json!({"type":"text","text":"Ready"}));
    manifest["screens"]["main"]["title"] = json!("Demo");
    let local_tree = local.send(
        &json!({"op":"load","yaml":"id: main\ntitle: Demo\nbody: {type: text, text: Ready}"})
            .to_string(),
    );
    let remote_tree =
        registered.send(&json!({"op":"load_bundle","id":"example","bundle":manifest}).to_string());
    assert_eq!(local_tree, remote_tree);
    let response: Value = serde_json::from_str(&local_tree).unwrap();
    assert_eq!(response["title"], "Demo");
    assert_eq!(response["screen_id"], "main");
}

#[test]
fn unreachable_branches_and_empty_lists_are_checked_before_dispatch() {
    for child in [
        "{type: text, if: 'count >= 1', text: '{{ typo }}'}",
        "{type: button, if: 'false', id: go, text: Go, on: {click: 'count -= 1'}}",
        "{type: button, id: go, for: row in rows, key: row.id, text: '{{ row.name }}', on: {click: 'unknown.open(row.id)'}}",
        "{type: text, for: row in rows, key: row.id, text: '{{ other.name }}'}",
    ] {
        let yaml = format!("state: {{count: 0, rows: []}}\nbody: {child}");
        assert!(Runtime::load(&yaml).is_err(), "{yaml}");
    }
}

#[test]
fn empty_templates_validate_service_arity_and_members() {
    let mut manifest = bundle(
        json!({"type":"button","for":"row in rows","key":"row.id","id":"go","text":"{{ row.name }}","on":{"click":"files.open(row.id, 2)"}}),
    );
    manifest["uses"] = json!({"files":"files/1"});
    manifest["screens"]["main"]["state"] = json!({"rows":[]});
    let grants = json!({"files":{"service":{"id":"files/1","methods":{"open":{"args":["string"]}}},"snapshot":{}}});
    for action in [
        "files.open(row.id, 2)",
        "files.open(files.unknown)",
        "files.missing(row.id)",
    ] {
        manifest["screens"]["main"]["body"]["on"]["click"] = json!(action);
        assert!(
            Runtime::load_bundle(
                "example",
                manifest.clone(),
                serde_json::from_value(grants.clone()).unwrap()
            )
            .is_err()
        );
    }
}
