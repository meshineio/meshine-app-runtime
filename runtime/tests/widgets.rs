use meshine_runtime::{Node, Runtime, Value};

fn load(state: &str, body: &str) -> Result<Runtime, String> {
    Runtime::load(&format!("state: {state}\nbody: {body}"))
}

#[test]
fn editable_widgets_change_local_state() {
    let mut app = load(
        "{ level: 20, on: false, mode: fast, text: '' }",
        "
  type: grid
  columns: 2
  children:
    - { type: slider, model: level, label: Level, min: 0, max: 100, step: 10 }
    - { type: switch, model: on, label: On }
    - type: row
      children:
        - type: select
          model: mode
          label: Mode
          options: [{ label: Fast, value: fast }, { label: Slow, value: slow }]
    - { type: text, text: '{{ level }} {{ on }} {{ mode }}' }
",
    )
    .unwrap();
    app.edit("level", 30).unwrap();
    app.edit("on", Value::Boolean(true)).unwrap();
    let slow = Value::String("slow".into());
    let Node::Grid { children, .. } = app.edit("mode", slow).unwrap() else {
        panic!()
    };
    assert_eq!(children[3], Node::Text("30 true slow".into()));
    assert!(app.take_writes().is_empty());
    for (model, value) in [
        ("level", Value::Integer(35)),
        ("level", Value::Integer(110)),
        ("level", Value::Boolean(true)),
        ("on", Value::Integer(1)),
        ("mode", Value::String("other".into())),
        ("text", Value::String("unbound".into())),
    ] {
        assert!(app.edit(model, value).is_err(), "{model}");
    }
}

#[test]
fn a_card_shows_while_it_has_children_and_passes_edits_on() {
    let mut app = load(
        "{ on: true, level: 5, items: [1] }",
        "
  type: column
  children:
    - type: card
      children:
        - { type: text, if: on, text: On }
    - type: card
      for: n in items
      key: n
      children:
        - { type: text, if: on, text: '{{ n }}' }
    - type: card
      children:
        - { type: switch, model: on, label: On }
        - { type: slider, model: level, min: 0, max: 10 }
    - type: card
      children:
        - { type: row, children: [{ type: text, if: on, text: On }] }
",
    )
    .unwrap();
    let count = |app: &Runtime| match app.render().unwrap() {
        Node::Column(nodes) => nodes.len(),
        _ => panic!(),
    };
    assert_eq!(count(&app), 4);
    app.edit("level", Value::Integer(7)).unwrap();
    app.edit("on", Value::Boolean(false)).unwrap();
    assert_eq!(count(&app), 1);

    // A screen can be an empty card.
    for child in [
        "{ type: text, if: on, text: On }",
        "{ type: text, for: n in items, key: n, text: '{{ n }}' }",
    ] {
        let body = format!("{{ type: card, children: [{child}] }}");
        let app = load("{ on: false, items: [] }", &body).unwrap();
        assert_eq!(app.render().unwrap(), Node::Column(Vec::new()));
    }
}

#[test]
fn grid_spans_follow_visible_widgets() {
    let app = load(
        "{ items: [1, 2], hidden: false }",
        "
  type: grid
  columns: 3
  square: true
  children:
    - { type: text, if: hidden, span: 3, text: Hidden }
    - { type: text, for: n in items, key: n, span: 2, text: '{{ n }}' }
    - { type: text, text: Last }
",
    );
    let Node::Grid { square, spans, .. } = app.unwrap().render().unwrap() else {
        panic!()
    };
    assert!(square);
    assert_eq!(spans, [2, 2, 1]);
    for body in [
        "{ type: grid, columns: 2, children: [{ type: text, span: 3, text: A }] }",
        "{ type: grid, columns: 2, children: [{ type: text, span: 0, text: A }] }",
        "{ type: column, children: [{ type: text, span: 2, text: A }] }",
    ] {
        assert!(load("{}", body).is_err(), "{body}");
    }
}

#[test]
fn hidden_widgets_cannot_edit() {
    let body = "{ type: column, children: [{ type: switch, if: shown, model: on, label: On }] }";
    let mut app = load("{ shown: false, on: false }", body).unwrap();
    assert!(app.edit("on", Value::Boolean(true)).is_err());
}

#[test]
fn invalid_widgets_fail_to_load() {
    for body in [
        "{ type: grid, columns: 0, children: [] }",
        "{ type: slider, model: n, min: 0, max: 10, step: 3 }",
        "{ type: slider, model: n, min: 0, max: 10, step: 0 }",
        "{ type: slider, model: s, min: 0, max: 10 }",
        "{ type: switch, model: n, label: N }",
        "{ type: select, model: n, label: N, options: [{ label: A, value: a }] }",
        "{ type: select, model: n, label: N, options: [{ label: A, value: 1 }, { label: B, value: 1 }] }",
    ] {
        assert!(load("{ n: 1, s: '' }", body).is_err(), "{body}");
    }
}

#[test]
fn images_only_show_embedded_data() {
    for (src, valid) in [
        ("data:image/png;base64,iVBORw==", true),
        ("data:image/png;base64,iVBORw=", false),
        ("data:image/png;base64,", false),
        ("data:image/svg+xml;base64,PHN2Zz4=", false),
        ("https://example.org/?value={{ n }}", false),
    ] {
        let body = format!("{{ type: image, src: '{src}', alt: Photo }}");
        let shown = if valid { src } else { "" };
        assert_eq!(
            load("{ n: 1 }", &body).unwrap().render().unwrap(),
            Node::Image {
                src: shown.into(),
                alt: "Photo".into()
            }
        );
    }
}

#[test]
fn buttons_resolve_their_icon_and_question() {
    let app = load(
        "{ n: 1 }",
        "{ type: button, id: go, text: Go, icon: 'a{{ n }}', confirm: 'Use {{ n }}?', on: { click: n += 1 } }",
    )
    .unwrap();
    let Node::Button { icon, confirm, .. } = app.render().unwrap() else {
        panic!()
    };
    assert_eq!(icon.as_deref(), Some("a1"));
    assert_eq!(confirm.as_deref(), Some("Use 1?"));
}

#[test]
fn the_gallery_shows_every_widget() {
    let gallery = include_str!("../../examples/gallery/screens/home.yaml");
    Runtime::load(gallery).unwrap();
    // The parser lists the widget types it knows.
    let error = load("{}", "{ type: unknown }").err().unwrap();
    let (_, known) = error.split_once("expected one of ").unwrap();
    let names: Vec<_> = known.split('`').skip(1).step_by(2).collect();
    assert!(names.len() >= 12, "{error}");
    for name in names {
        assert!(gallery.contains(&format!("type: {name}\n")), "{name}");
    }
}
