use meshine_runtime::{Node, Runtime, Status, Value, service::Grant};
use std::collections::BTreeMap;

const SCREEN: &str = include_str!("../../examples/runtime/computed.yaml");

fn tree(count: i64, limit: i64) -> Node {
    let mut rows = vec![Node::Text(format!("{count} of {limit}"))];
    if count >= limit {
        rows.push(Node::Text("Limit reached".into()));
    }
    rows.push(Node::Button {
        id: "add".into(),
        text: "Add".into(),
        icon: None,
        confirm: None,
        status: Status::Ready,
        disabled: count >= limit,
    });
    Node::Column(rows)
}

#[test]
fn both_inputs_update_visibility_and_dispatch() {
    let mut app = Runtime::load(SCREEN).unwrap();
    assert_eq!(app.render().unwrap(), tree(0, 2));
    assert_eq!(app.dispatch("add", "click").unwrap(), tree(1, 2));
    assert_eq!(app.dispatch("add", "click").unwrap(), tree(2, 2));
    assert!(app.dispatch("add", "click").is_err());
    assert_eq!(app.update("limit", Value::Integer(3)).unwrap(), tree(2, 3));
    assert_eq!(app.dispatch("add", "click").unwrap(), tree(3, 3));
}

#[test]
fn resolves_forward_references_and_chains() {
    let mut app = Runtime::load(
        "state: { input: 3 }
computed:
  done: total >= threshold
  threshold: target
  target: 4
  total: input
body: {type: text, text: '{{ total }} {{ done }}'}",
    )
    .unwrap();
    assert_eq!(app.render().unwrap(), Node::Text("3 false".into()));
    assert_eq!(
        app.update("input", Value::Integer(4)).unwrap(),
        Node::Text("4 true".into())
    );
}

#[test]
fn rejects_cycles_even_when_unused() {
    for definitions in ["a: a", "a: b, b: c, c: a >= 1"] {
        let yaml = format!("computed: {{ {definitions} }}\nbody: {{ type: text, text: ok }}");
        assert!(Runtime::load(&yaml).err().unwrap().contains("Cycle"));
    }
}

#[test]
fn computed_values_are_read_only_and_pure() {
    let mut app = Runtime::load(SCREEN).unwrap();
    assert!(app.update("full", Value::Boolean(true)).is_err());
    assert_eq!(app.render().unwrap(), tree(0, 2));
    for definition in [
        "count: 1",
        "full: unknown",
        "full: count += 1",
        "full: files.open()",
    ] {
        assert!(Runtime::load(&SCREEN.replace("full: count >= limit", definition)).is_err());
    }
    let yaml = SCREEN.replace(
        "full: count >= limit",
        "total: count\n  full: total >= limit",
    );
    assert!(Runtime::load(&yaml.replace("count +=", "total +=")).is_err());
}

#[test]
fn follows_optimistic_service_edits_and_rollback() {
    let grant = Grant {
        service: serde_yaml_ng::from_str(include_str!("../../examples/runtime/audio.service.yaml"))
            .unwrap(),
        snapshot: BTreeMap::from([("volume".into(), Value::Integer(20))]),
    };
    let yaml = format!(
        "computed: {{ loud: audio.volume >= 80 }}\n{}",
        include_str!("../../examples/runtime/volume.yaml")
            .replace("Volume: {{ audio.volume }}%", "{{ loud }}")
    );
    let mut app =
        Runtime::load_with_services(&yaml, BTreeMap::from([("audio".into(), grant)])).unwrap();
    let label = |node: Node| {
        let Node::Column(mut rows) = node else {
            panic!()
        };
        rows.pop().unwrap()
    };
    assert_eq!(
        label(app.observe("audio.volume", 20, 4).unwrap()),
        Node::Text("false".into())
    );
    assert_eq!(
        label(app.edit("audio.volume", 85).unwrap()),
        Node::Text("true".into())
    );
    let id = app.take_writes()[0].id;
    assert_eq!(
        label(app.finish_write(id, Err("denied".into())).unwrap()),
        Node::Text("false".into())
    );
}

#[test]
fn not_inverts_conditions_and_orders_computed_values() {
    let app = Runtime::load(
        "
state: { on: false, n: 1 }
computed: { a: not b, b: not on }
body: { type: text, text: '{{ not on }} {{ a }} {{ not n >= 2 }}' }
",
    )
    .unwrap();
    assert_eq!(app.render().unwrap(), Node::Text("true false true".into()));
    for expr in ["not n", "not missing"] {
        let yaml = format!("state: {{ n: 1 }}\nbody: {{ type: text, if: {expr}, text: Hi }}");
        assert!(Runtime::load(&yaml).is_err());
    }
}
