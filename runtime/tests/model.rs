use meshine_runtime::{Node, Runtime, Status, Value, Write, service::Grant};
use std::collections::BTreeMap;

const MODEL: &str = "audio.volume";
const SCREEN: &str = include_str!("../../examples/runtime/volume.yaml");
const SERVICE: &str = include_str!("../../examples/runtime/audio.service.yaml");

fn load(screen: &str, service: &str) -> Result<Runtime, String> {
    let grant = Grant {
        service: serde_yaml_ng::from_str(service).unwrap(),
        snapshot: BTreeMap::from([("volume".into(), Value::Integer(20))]),
    };
    Runtime::load_with_services(screen, BTreeMap::from([("audio".into(), grant)]))
}

fn connected() -> Runtime {
    let mut app = load(SCREEN, SERVICE).unwrap();
    assert_eq!(app.observe(MODEL, 20, 4).unwrap(), tree(20, Status::Ready));
    app
}

fn tree(value: i64, status: Status) -> Node {
    Node::Column(vec![
        Node::Slider {
            id: 0,
            model: MODEL.into(),
            label: None,
            step: 1,
            min: 0,
            max: 100,
            value,
            status,
        },
        Node::Text(format!("Volume: {value}%")),
    ])
}

fn take(app: &mut Runtime, value: i64, revision: u64) -> Write {
    let mut writes = app.take_writes();
    assert_eq!(writes.len(), 1);
    let write = writes.pop().unwrap();
    assert_eq!(write.model, MODEL);
    assert_eq!(write.value, value.into());
    assert_eq!(write.base_revision, revision);
    write
}

#[test]
fn coalesces_edits_and_ignores_late_echoes() {
    let mut app = connected();
    assert_eq!(app.edit(MODEL, 35).unwrap(), tree(35, Status::Pending));
    let first = take(&mut app, 35, 4);
    for n in 36..=80 {
        assert_eq!(app.edit(MODEL, n).unwrap(), tree(n, Status::Pending));
    }
    assert!(app.take_writes().is_empty());
    let pending = tree(80, Status::Pending);
    assert_eq!(app.observe(MODEL, 35, 5).unwrap(), pending);
    assert_eq!(
        app.finish_write(first.id, Ok((35.into(), 5))).unwrap(),
        pending
    );
    let second = take(&mut app, 80, 5);
    assert_ne!(first.id, second.id);
    assert_eq!(
        app.finish_write(first.id, Err("late".into())).unwrap(),
        pending
    );
    let done = tree(80, Status::Ready);
    assert_eq!(
        app.finish_write(second.id, Ok((80.into(), 6))).unwrap(),
        done
    );
    assert_eq!(app.observe(MODEL, 35, 5).unwrap(), done);
    assert_eq!(
        app.snapshot(
            "audio",
            BTreeMap::from([("volume".into(), Value::Integer(20))])
        )
        .unwrap(),
        done
    );
    assert!(app.take_writes().is_empty());
}

#[test]
fn rejection_restores_latest_confirmation_and_allows_retry() {
    let mut app = connected();
    app.edit(MODEL, 35).unwrap();
    let first = take(&mut app, 35, 4);
    app.edit(MODEL, 80).unwrap();
    app.observe(MODEL, 25, 5).unwrap();
    assert_eq!(
        app.finish_write(first.id, Err("denied".into())).unwrap(),
        tree(25, Status::Error("denied".into()))
    );
    assert!(app.take_writes().is_empty());
    app.edit(MODEL, 60).unwrap();
    let retry = take(&mut app, 60, 5);
    assert_eq!(
        app.finish_write(retry.id, Ok((59.into(), 6))).unwrap(),
        tree(59, Status::Ready)
    );
}

#[test]
fn disconnect_discards_edits_and_requires_a_new_sample() {
    let mut app = load(SCREEN, SERVICE).unwrap();
    assert_eq!(app.render().unwrap(), tree(20, Status::Stale));
    assert!(app.edit(MODEL, 40).is_err());
    app.observe(MODEL, 20, 4).unwrap();
    app.edit(MODEL, 35).unwrap();
    let old = take(&mut app, 35, 4);
    app.edit(MODEL, 80).unwrap();
    assert_eq!(app.disconnect(MODEL).unwrap(), tree(20, Status::Stale));
    assert!(app.edit(MODEL, 80).is_err());
    app.observe(MODEL, 10, 1).unwrap();
    assert_eq!(
        app.finish_write(old.id, Ok((35.into(), 5))).unwrap(),
        tree(10, Status::Ready)
    );
    assert!(app.take_writes().is_empty());
    app.edit(MODEL, 30).unwrap();
    app.disconnect(MODEL).unwrap();
    assert!(app.take_writes().is_empty());
}

#[test]
fn invalid_edits_and_responses_are_atomic() {
    assert!(load(SCREEN, &SERVICE.replace("true", "false")).is_err());
    assert!(load(&SCREEN.replace("max: 100", "max: 101"), SERVICE).is_err());
    assert!(load(&SCREEN.replace(MODEL, "audio.missing"), SERVICE).is_err());
    let mut app = connected();
    assert!(app.edit(MODEL, 101).is_err());
    assert!(app.observe(MODEL, -1, 5).is_err());
    assert_eq!(app.render().unwrap(), tree(20, Status::Stale));
    assert!(app.edit(MODEL, 30).is_err());
    app.observe(MODEL, 20, 4).unwrap();
    app.edit(MODEL, 20).unwrap();
    assert!(app.take_writes().is_empty());
    app.edit(MODEL, 30).unwrap();
    let w = take(&mut app, 30, 4);

    app.observe(MODEL, 42, 7).unwrap();
    assert_eq!(
        app.finish_write(w.id, Ok((30.into(), 5))).unwrap(),
        tree(42, Status::Ready)
    );
}

#[test]
fn slider_identity_survives_conditional_siblings_with_the_same_model() {
    let slider = "{type: slider, model: audio.volume, min: 0, max: 100}";
    let conditional = slider.replace("type:", "if: show, type:");
    let mut app = load(
        &format!(
            "state: {{show: false}}\nbody: {{type: column, children: [{conditional}, {slider}]}}"
        ),
        SERVICE,
    )
    .unwrap();
    let Node::Column(before) = app.render().unwrap() else {
        panic!()
    };
    let Node::Column(after) = app.update("show", Value::Boolean(true)).unwrap() else {
        panic!()
    };
    assert_eq!(before[0], after[1]);
    assert_ne!(after[0], after[1]);
}

#[test]
fn hidden_sliders_cannot_be_edited() {
    let mut app = load(
        &SCREEN.replace("model:", "if: 'false'\n      model:"),
        SERVICE,
    )
    .unwrap();
    app.observe(MODEL, 20, 4).unwrap();
    assert!(app.edit(MODEL, 30).is_err());
}

#[test]
fn ordinary_bindings_still_accept_unversioned_snapshots() {
    let mut app = load("body: {type: text, text: '{{ audio.volume }}'}", SERVICE).unwrap();
    let snapshot = BTreeMap::from([("volume".into(), Value::Integer(42))]);
    assert_eq!(
        app.snapshot("audio", snapshot).unwrap(),
        Node::Text("42".into())
    );
}

#[test]
fn slider_bounds_only_restrict_edits() {
    let mut app = load(&SCREEN.replace("max: 100", "max: 80"), SERVICE).unwrap();
    app.observe(MODEL, 20, 4).unwrap();
    app.edit(MODEL, 40).unwrap();
    let write = take(&mut app, 40, 4);
    app.observe(MODEL, 90, 5).unwrap();
    let expected = app.finish_write(write.id, Err("denied".into())).unwrap();
    let Node::Column(nodes) = expected else {
        panic!()
    };
    assert!(matches!(
        &nodes[0],
        Node::Slider {
            value: 90,
            status: Status::Error(_),
            ..
        }
    ));
    assert_eq!(nodes[1], Node::Text("Volume: 90%".into()));
    assert!(app.edit(MODEL, 90).is_err());
    app.edit(MODEL, 70).unwrap();
    let w = take(&mut app, 70, 5);
    app.finish_write(w.id, Ok((95.into(), 6))).unwrap();
    let Node::Column(rows) = app.render().unwrap() else {
        panic!()
    };
    assert_eq!(rows[1], Node::Text("Volume: 95%".into()));
}

#[test]
fn invalid_acknowledgements_cancel_pending_and_queued_edits() {
    for ack in [(30, 4), (101, 5)] {
        let mut app = connected();
        app.edit(MODEL, 30).unwrap();
        let write = take(&mut app, 30, 4);
        app.edit(MODEL, 40).unwrap();
        assert_eq!(
            app.finish_write(write.id, Ok((ack.0.into(), ack.1)))
                .unwrap(),
            tree(20, Status::Stale)
        );
        assert!(app.take_writes().is_empty());
        assert!(app.edit(MODEL, 50).is_err());
        app.observe(MODEL, 25, 6).unwrap();
        app.edit(MODEL, 50).unwrap();
        take(&mut app, 50, 6);
    }
}

#[test]
fn repeated_slider_errors_are_charged_to_the_render_budget() {
    let mut app=load(&format!("state:\n  items: [{}]\nbody:\n  type: slider\n  for: item in items\n  key: item\n  model: audio.volume\n  min: 0\n  max: 100", (0..900).map(|n|n.to_string()).collect::<Vec<_>>().join(",")),SERVICE).unwrap();
    app.observe(MODEL, 20, 4).unwrap();
    app.edit(MODEL, 40).unwrap();
    let w = take(&mut app, 40, 4);
    let tree = app.finish_write(w.id, Err("x".repeat(1024))).unwrap();
    let Node::Column(rows) = tree else { panic!() };
    let Node::Keyed { child, .. } = &rows[0] else {
        panic!()
    };
    assert!(matches!(
        child.as_ref(),
        Node::Slider {
            status: Status::Stale,
            ..
        }
    ));
}

#[test]
fn disconnect_cannot_restore_pending_writes_when_rollback_reveals_missing_data() {
    let audio = Grant {
        service: serde_yaml_ng::from_str(SERVICE).unwrap(),
        snapshot: BTreeMap::from([("volume".into(), Value::Integer(20))]),
    };
    let device = Grant {
        service: serde_yaml_ng::from_str("id: device/1\nproperties: {info: {type: object}}")
            .unwrap(),
        snapshot: serde_yaml_ng::from_str("{info: {name: Desk}}").unwrap(),
    };
    let yaml = format!(
        "{SCREEN}\n    - type: text\n      if: 24 >= audio.volume\n      text: '{{{{ device.info.name }}}}'"
    );
    let mut app = Runtime::load_with_services(
        &yaml,
        BTreeMap::from([("audio".into(), audio), ("device".into(), device)]),
    )
    .unwrap();
    app.observe(MODEL, 20, 4).unwrap();
    app.edit(MODEL, 30).unwrap();
    app.snapshot("device", serde_yaml_ng::from_str("{info: {}}").unwrap())
        .unwrap();
    assert!(app.observe(MODEL, 101, 5).is_err());
    assert!(matches!(app.render().unwrap(),Node::Text(text) if text.contains("Reload")));
    assert!(app.edit(MODEL, 35).is_err());
    assert!(app.take_writes().is_empty());
}
