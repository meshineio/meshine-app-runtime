use meshine_runtime::{Node, Runtime, Value};
const YAML: &str = include_str!("../examples/components.yaml");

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
