use meshine_runtime::{Node, Runtime, Value};
const YAML: &str = include_str!("../../examples/runtime/components.yaml");

fn inspect(node: &Node, labels: &mut Vec<String>, ids: &mut Vec<String>) {
    match node {
        Node::Column(children) => {
            for c in children {
                inspect(c, labels, ids)
            }
        }
        Node::Component { child, .. } => inspect(child, labels, ids),
        Node::Text(t) => labels.push(t.clone()),
        Node::Button { id, .. } => ids.push(id.clone()),
        _ => panic!(),
    }
}

#[test]
fn instance_state_and_parent_handlers_are_isolated() {
    let mut app = Runtime::load(YAML).unwrap();
    let (mut labels, mut ids) = (vec![], vec![]);
    inspect(&app.render().unwrap(), &mut labels, &mut ids);
    assert_ne!(ids[0], ids[2]);
    app.dispatch(&ids[0], "click").unwrap();
    app.dispatch(&ids[3], "click").unwrap();
    let tree = app.update("left", Value::Integer(30)).unwrap();
    labels.clear();
    inspect(&tree, &mut labels, &mut vec![]);
    assert_eq!(labels, ["Volume 30 · previews 1", "Volume 41 · previews 0"]);
}

#[test]
fn rejects_invalid_component_contracts() {
    for yaml in [
        YAML.replace("level: integer", "level: boolean"),
        YAML.replace("level: left", "other: left"),
        YAML.replace("speakers", "headphones"),
        YAML.replace("emit(raise)", "emit(missing)"),
        YAML.replace("previews +=", "level +="),
        YAML.replace("previews +=", "left +="),
    ] {
        assert!(Runtime::load(&yaml).is_err(), "{yaml}");
    }
}

#[test]
fn hidden_component_waits_for_nested_input() {
    let mut app = Runtime::load(
        r#"
state: { online: false, info: {} }
components:
  Label:
    props: { label: string }
    body: { type: text, text: "{{ label }}" }
body:
  type: column
  children:
    - { type: component, id: card, name: Label, if: online, bind: { label: info.name } }
"#,
    )
    .unwrap();
    assert!(app.update("online", Value::Boolean(true)).is_err());
    app.update("info", serde_yaml_ng::from_str("{name: Ready}").unwrap())
        .unwrap();
    let tree = app.update("online", Value::Boolean(true)).unwrap();
    let mut labels = vec![];
    inspect(&tree, &mut labels, &mut vec![]);
    assert_eq!(labels, ["Ready"]);
}
