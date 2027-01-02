use meshine_runtime::{Node, Runtime, Status};

const YAML: &str = include_str!("../../examples/runtime/limit.yaml");

fn tree(count: i64, disabled: bool) -> Node {
    Node::Column(vec![
        Node::Text(format!("{count} of 2. Done: {disabled}")),
        Node::Progress { value: count },
        Node::Button {
            id: "next".into(),
            text: "Next".into(),
            icon: None,
            confirm: None,
            status: Status::Ready,
            disabled,
        },
    ])
}

#[test]
fn bindings_update_together_and_block_stale_clicks() {
    let mut app = Runtime::load(YAML).unwrap();
    assert_eq!(app.render().unwrap(), tree(0, false));
    assert_eq!(app.dispatch("next", "click").unwrap(), tree(1, false));
    assert_eq!(app.dispatch("next", "click").unwrap(), tree(2, true));
    assert!(app.dispatch("next", "click").is_err());
    assert_eq!(app.render().unwrap(), tree(2, true));
}

#[test]
fn boolean_state_works_in_text_and_bindings() {
    let yaml = YAML
        .replace("count: 0", "count: 0\n  busy: true")
        .replace("count >= limit", "busy");
    assert_eq!(
        Runtime::load(&yaml).unwrap().render().unwrap(),
        tree(0, true)
    );
}

#[test]
fn rejects_invalid_bindings_at_load() {
    for yaml in [
        YAML.replace("value: count", "value: false"),
        YAML.replace("disabled: count >= limit", "disabled: count"),
        YAML.replace("disabled: count >= limit", "disabled: missing"),
        YAML.replace("limit: 2", "limit: true"),
        YAML.replace("disabled:", "typo:"),
        YAML.replace("count: 0", "count: true"),
    ] {
        assert!(Runtime::load(&yaml).is_err(), "{yaml}");
    }
}
