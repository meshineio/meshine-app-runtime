use meshine_runtime::{Node, Runtime, Value};

const YAML: &str = include_str!("../../examples/runtime/list.yaml");

fn items(rows: &str) -> Value {
    serde_yaml_ng::from_str(rows).unwrap()
}

fn children(node: &Node) -> &[Node] {
    let Node::Column(children) = node else {
        panic!("Expected column")
    };
    children
}

fn button(node: &Node, expected: &str) -> String {
    let Node::Keyed { key, child } = node else {
        panic!("Expected keyed row")
    };
    assert_eq!(key, expected);
    let Node::Button { id, text, .. } = child.as_ref() else {
        panic!("Expected button")
    };
    assert_eq!(text, &format!("Add {expected}"));
    id.clone()
}

#[test]
fn follows_keys_across_insertion_reordering_and_removal() {
    let mut app = Runtime::load(YAML).unwrap();
    let original = app.render().unwrap();
    let apple = button(&children(&original)[1], "Apple");
    let pear = button(&children(&original)[2], "Pear");
    assert_ne!(apple, pear);
    let updated = app
        .update(
            "items",
            items(
                "
- {id: Plum, name: Plum, price: 1, available: true}
- {id: Pear, name: Pear, price: 2, available: true}
- {id: Apple, name: Apple, price: 5, available: true}
",
            ),
        )
        .unwrap();
    button(&children(&updated)[1], "Plum");
    assert_eq!(button(&children(&updated)[2], "Pear"), pear);
    assert_eq!(button(&children(&updated)[3], "Apple"), apple);
    let clicked = app.dispatch(&apple, "click").unwrap();
    assert_eq!(children(&clicked)[0], Node::Text("Total: 5".into()));
    assert_eq!(children(&clicked)[4], Node::Text("Free delivery".into()));
    let empty = app.update("items", items("[]")).unwrap();
    assert_eq!(children(&empty).len(), 2);
    assert!(app.dispatch(&apple, "click").is_err());
    assert_eq!(app.render().unwrap(), empty);
}

#[test]
fn hidden_rows_have_no_handlers() {
    let mut app = Runtime::load(YAML).unwrap();
    let apple = button(&children(&app.render().unwrap())[1], "Apple");
    let hidden = app
        .update("items", items("[{id: Apple, available: false}]"))
        .unwrap();
    assert_eq!(children(&hidden).len(), 1);
    assert!(app.dispatch(&apple, "click").is_err());
}

#[test]
fn failed_updates_preserve_rows_and_handlers() {
    let mut app = Runtime::load(YAML).unwrap();
    let before = app.render().unwrap();
    let apple = button(&children(&before)[1], "Apple");
    for rows in [
        "[{id: x, available: false}, {id: x, available: false}]",
        "[{available: true}]",
        "[{id: 1, available: 1}]",
        "[{id: x, available: true, name: X}]",
    ] {
        assert!(app.update("items", items(rows)).is_err());
        assert_eq!(app.render().unwrap(), before);
    }
    let after = app.dispatch(&apple, "click").unwrap();
    assert_eq!(children(&after)[0], Node::Text("Total: 3".into()));
}

#[test]
fn rejects_invalid_directives() {
    for yaml in [
        YAML.replace("key: item.id", ""),
        YAML.replace("key: item.id", "key: total"),
        YAML.replace("for: item in items", ""),
        YAML.replace("item in items", "item of items"),
        YAML.replace("item in items", "item in total"),
        YAML.replace("item.available", "item.price"),
        YAML.replace("id: Pear", "id: Apple"),
    ] {
        assert!(Runtime::load(&yaml).is_err(), "{yaml}");
    }
}

#[test]
fn nested_rows_keep_outer_scope_and_distinct_button_ids() {
    let mut app = Runtime::load(
        "
state:
  total: 0
  groups: [{id: 1, prices: [2]}, {id: 3, prices: [2]}]
body:
  type: column
  for: group in groups
  key: group.id
  children:
    - type: button
      for: price in group.prices
      key: price
      id: add
      text: '{{ group.id }} {{ price }}'
      on: {click: total += price}
",
    )
    .unwrap();
    let tree = app.render().unwrap();
    let mut ids = vec![];
    for row in children(&tree) {
        let Node::Keyed { key, child } = row else {
            panic!()
        };
        let Node::Keyed { child, .. } = &children(child)[0] else {
            panic!()
        };
        let Node::Button { id, text, .. } = child.as_ref() else {
            panic!()
        };
        assert_eq!(text, &format!("{key} 2"));
        ids.push(id);
    }
    assert_ne!(ids[0], ids[1]);
    app.dispatch(ids[1], "click").unwrap();
}

#[test]
fn rejects_duplicate_button_templates_before_lists_fill() {
    let yaml = r#"
state: { count: 0, favorites: [], files: [] }
body:
  type: column
  children:
    - type: column
      children:
        - { type: button, for: item in favorites, key: item.id, id: open, text: Open, on: {click: count += 1} }
    - type: column
      children:
        - { type: button, for: item in files, key: item.id, id: open, text: Open, on: {click: count += 1} }
"#;
    assert!(matches!(Runtime::load(yaml), Err(e) if e.contains("Duplicate button ID")));
    Runtime::load(&yaml.replacen("id: open", "id: favorite", 1)).unwrap();
}
