use meshine_runtime::{
    Node, Runtime, Value,
    service::{Call, Grant, Service},
};
use std::collections::BTreeMap;

const SCREEN: &str = include_str!("../examples/files.yaml");
const DESCRIPTION: &str = include_str!("../examples/files.service.yaml");

struct MockFiles {
    directory: String,
}

impl MockFiles {
    fn snapshot(&self) -> BTreeMap<String, Value> {
        let entries = if self.directory == "/" {
            vec![Value::Object(BTreeMap::from([
                ("name".into(), Value::String("Music".into())),
                ("path".into(), Value::String("/Music".into())),
            ]))]
        } else {
            vec![]
        };
        BTreeMap::from([
            ("directory".into(), Value::String(self.directory.clone())),
            ("entries".into(), Value::List(entries)),
        ])
    }

    fn load(&self, yaml: &str) -> Result<Runtime, String> {
        let grant = Grant {
            service: serde_yaml_ng::from_str(DESCRIPTION).unwrap(),
            snapshot: self.snapshot(),
        };
        Runtime::load_with_services(yaml, BTreeMap::from([("files".into(), grant)]))
    }

    fn handle(&mut self, call: Call) {
        assert_eq!(call.alias, "files");
        assert_eq!(call.method, "open");
        let [Value::String(path)] = call.args.as_slice() else {
            panic!("Expected path")
        };
        self.directory = path.clone();
    }
}

#[test]
fn mock_provider_opens_a_directory_and_refreshes_the_list() {
    let mut files = MockFiles {
        directory: "/".into(),
    };
    let mut app = files.load(SCREEN).unwrap();
    let Node::Column(rows) = app.render().unwrap() else {
        panic!()
    };
    let Node::Keyed { child, .. } = &rows[1] else {
        panic!()
    };
    let Node::Button { id, text, .. } = child.as_ref() else {
        panic!()
    };
    assert_eq!(text, "Music");
    assert!(app.take_calls().is_empty());
    app.dispatch(id, "click").unwrap();
    let calls = app.take_calls();
    assert_eq!(calls.len(), 1);
    files.handle(calls.into_iter().next().unwrap());
    assert_eq!(files.directory, "/Music");
    assert_eq!(
        app.snapshot("files", files.snapshot()).unwrap(),
        Node::Column(vec![Node::Text("/Music".into())])
    );
    assert!(app.dispatch(id, "click").is_err());
    assert!(app.take_calls().is_empty());
}

#[test]
fn rejects_unapproved_or_invalid_calls() {
    let files = MockFiles {
        directory: "/".into(),
    };
    for call in [
        "files.delete(file.path)",
        "other.open(file.path)",
        "files.open()",
        "files.open(1)",
    ] {
        assert!(
            files
                .load(&SCREEN.replace("files.open(file.path)", call))
                .is_err()
        );
    }
    assert!(
        files
            .load(&format!("state: {{files: 1}}\n{SCREEN}"))
            .is_err()
    );
    assert!(Runtime::load(SCREEN).is_err());
}

#[test]
fn invalid_snapshots_leave_the_previous_tree_intact() {
    let files = MockFiles {
        directory: "/".into(),
    };
    let mut app = files.load(SCREEN).unwrap();
    let before = app.render().unwrap();
    assert!(
        app.update("files", Value::Object(files.snapshot()))
            .is_err()
    );
    assert!(app.snapshot("files", BTreeMap::new()).is_err());
    let mut invalid = files.snapshot();
    invalid.insert("entries".into(), Value::Boolean(false));
    assert!(app.snapshot("files", invalid).is_err());
    assert_eq!(app.render().unwrap(), before);
}

#[test]
fn transient_events_have_declared_payload_types() {
    let spec: Service = serde_yaml_ng::from_str(DESCRIPTION).unwrap();
    assert!(
        spec.check_event("changed", &Value::String("/".into()))
            .is_ok()
    );
    assert!(spec.check_event("changed", &Value::Integer(1)).is_err());
    assert!(spec.check_event("missing", &Value::Boolean(true)).is_err());
}

#[test]
fn checks_version_and_property_range() {
    let load = |id: &str, volume| {
        let service = serde_yaml_ng::from_str(&format!("id: {id}\nproperties:\n  volume: {{type: integer, min: 0, max: 100, unit: '%', writable: true}}")).unwrap();
        let grant = Grant {
            service,
            snapshot: BTreeMap::from([("volume".into(), Value::Integer(volume))]),
        };
        Runtime::load_with_services(
            "body: {type: text, text: '{{ audio.volume }}'}",
            BTreeMap::from([("audio".into(), grant)]),
        )
    };
    assert!(load("audio", 50).is_err());
    assert!(load("audio/1", 101).is_err());
    assert!(load("audio/1", 100).is_ok());
}
