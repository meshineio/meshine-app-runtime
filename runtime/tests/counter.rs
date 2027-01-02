use meshine_runtime::{Node, Runtime, Status};
const YAML: &str = include_str!("../../examples/runtime/counter.yaml");

fn tree(n: i64) -> Node {
    Node::Column(vec![
        Node::Text(format!("Count: {n}")),
        Node::Button {
            id: "increment".into(),
            text: "Increment".into(),
            icon: None,
            confirm: None,
            status: Status::Ready,
            disabled: false,
        },
    ])
}

#[test]
fn repeated_clicks() {
    let mut app = Runtime::load(YAML).unwrap();
    assert_eq!(app.render().unwrap(), tree(0));
    for n in 1..=3 {
        assert_eq!(app.dispatch("increment", "click").unwrap(), tree(n));
    }
}

#[test]
fn invalid_dispatch_is_atomic() {
    let mut app =
        Runtime::load(&YAML.replace("count: 0", &format!("count: {}", i64::MAX))).unwrap();
    for (id, event) in [
        ("missing", "click"),
        ("increment", "hover"),
        ("increment", "click"),
    ] {
        assert!(app.dispatch(id, event).is_err());
        assert_eq!(app.render().unwrap(), tree(i64::MAX));
    }
}

#[test]
fn rejects_invalid_screens() {
    for yaml in [
        YAML.replace("count }}", "missing }}"),
        YAML.replace("}}", ""),
        YAML.replace("count +=", "x +="),
        YAML.replace("+= 1", "+= missing"),
        YAML.replace("column", "unknown"),
        YAML.replace("children:", "typo:"),
        format!(
            "{YAML}    - type: button\n      id: increment\n      text: Again\n      on: {{ click: count += 1 }}"
        ),
    ] {
        assert!(Runtime::load(&yaml).is_err(), "{yaml}");
    }
}

#[test]
fn reads_current_state_in_handler() {
    let mut app = Runtime::load(
        &YAML
            .replace("count: 0", "count: -2")
            .replace("+= 1", "+= count"),
    )
    .unwrap();
    assert_eq!(app.dispatch("increment", "click").unwrap(), tree(-4));
    assert_eq!(app.dispatch("increment", "click").unwrap(), tree(-8));
}
