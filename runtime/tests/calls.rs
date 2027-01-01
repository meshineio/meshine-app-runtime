use meshine_runtime::{Node, Runtime, Value, service::Grant};
use std::collections::BTreeMap;

const SCREEN: &str = include_str!("../../examples/runtime/directory.yaml");
const SERVICE: &str = include_str!("../../examples/runtime/directory.service.yaml");
const FIRST: &str = "{path: /, entries: [{name: Music, path: /Music}], next: 1, more: true}";
const SECOND: &str = "{path: /, entries: [{name: Books, path: /Books}], next: 2, more: false}";
const MUSIC: &str = "{path: /Music, entries: [], next: 0, more: false}";

fn load(screen: &str, service: &str) -> Result<Runtime, String> {
    let grant = Grant {
        service: serde_yaml_ng::from_str(service).unwrap(),
        snapshot: BTreeMap::new(),
    };
    Runtime::load_with_services(screen, BTreeMap::from([("files".into(), grant)]))
}

fn page(yaml: &str) -> Value {
    serde_yaml_ng::from_str(yaml).unwrap()
}

fn rows(tree: &Node) -> &[Node] {
    let Node::Column(rows) = tree else {
        panic!("Expected column")
    };
    rows
}

fn request(app: &mut Runtime, id: &str, path: &str, offset: i64) -> u64 {
    let tree = app.dispatch(id, "click").unwrap();
    assert!(rows(&tree).contains(&Node::Text("Loading…".into())));
    let calls = app.take_calls();
    let [call] = calls.as_slice() else {
        panic!("Expected one call")
    };
    assert_eq!(call.alias, "files");
    assert_eq!(call.method, "list");
    assert_eq!(
        call.args,
        [Value::String(path.into()), Value::Integer(offset)]
    );
    call.id
}

fn first_page() -> Runtime {
    let mut app = load(SCREEN, SERVICE).unwrap();
    let id = request(&mut app, "home", "/", 0);
    app.finish_call(id, Ok(page(FIRST))).unwrap();
    app
}

fn entry(tree: &Node, name: &str) -> String {
    let Node::Keyed { child, .. } = &rows(tree)[2] else {
        panic!("Expected entry")
    };
    let Node::Button { id, text, .. } = child.as_ref() else {
        panic!("Expected button")
    };
    assert_eq!(text, name);
    id.clone()
}

#[test]
fn next_page_replaces_entries_and_disables_paging_while_loading() {
    let mut app = first_page();
    let music = entry(&app.render().unwrap(), "Music");
    let id = request(&mut app, "next", "/", 1);
    assert!(app.dispatch("next", "click").is_err());
    let tree = app.finish_call(id, Ok(page(SECOND))).unwrap();
    entry(&tree, "Books");
    assert!(app.dispatch(&music, "click").is_err());
    assert!(app.dispatch("next", "click").is_err());
    assert!(app.take_calls().is_empty());
}

#[test]
fn navigation_supersedes_paging_in_either_completion_order() {
    for late in [false, true] {
        let mut app = first_page();
        let music = entry(&app.render().unwrap(), "Music");
        let next = request(&mut app, "next", "/", 1);
        let open = request(&mut app, &music, "/Music", 0);
        assert_ne!(next, open);
        if !late {
            let loading = app.render().unwrap();
            assert_eq!(
                app.finish_call(next, Err("timeout".into())).unwrap(),
                loading
            );
        }
        let done = app.finish_call(open, Ok(page(MUSIC))).unwrap();
        assert_eq!(&rows(&done)[1..], &[Node::Text("/Music".into())]);
        assert_eq!(app.finish_call(next, Ok(page(SECOND))).unwrap(), done);
        assert_eq!(
            app.finish_call(open, Err("duplicate".into())).unwrap(),
            done
        );
        assert!(app.take_calls().is_empty());
    }
}

#[test]
fn failures_keep_previous_page_and_allow_explicit_retry() {
    let mut app = first_page();
    let id = request(&mut app, "next", "/", 1);
    let failed = app.finish_call(id, Err("Offline".into())).unwrap();
    assert_eq!(rows(&failed)[2], Node::Text("Offline".into()));
    assert!(matches!(&rows(&failed)[3],Node::Keyed {key,..} if key == "/Music"));
    assert_eq!(app.render().unwrap(), failed);
    assert!(app.take_calls().is_empty());
    let retry = request(&mut app, "next", "/", 1);
    assert_ne!(id, retry);
    entry(&app.finish_call(retry, Ok(page(SECOND))).unwrap(), "Books");
}

#[test]
fn malformed_results_do_not_commit_partial_state() {
    for bad in [Value::Integer(1), page("{path: /bad}")] {
        let mut app = first_page();
        let id = request(&mut app, "next", "/", 1);
        let failed = app.finish_call(id, Ok(bad)).unwrap();
        assert_eq!(rows(&failed)[1], Node::Text("/".into()));
        assert!(
            matches!(&rows(&failed)[2],Node::Text(msg) if !msg.is_empty() && msg != "Loading…")
        );
        request(&mut app, "next", "/", 1);
    }
}

#[test]
fn assignment_requires_compatible_local_state_and_a_declared_result() {
    assert!(load(SCREEN, &SERVICE.replace("result: object", "result: list")).is_err());
    assert!(load(SCREEN, &SERVICE.replace(", result: object", "")).is_err());
    for name in ["missing", "files", "page.path"] {
        assert!(load(&SCREEN.replace("page =", &format!("{name} =")), SERVICE).is_err());
    }
}

#[test]
fn local_navigation_invalidates_pending_results() {
    let mut app = first_page();
    let id = request(&mut app, "next", "/", 1);
    let moved = app.update("page", page(MUSIC)).unwrap();
    assert_eq!(app.finish_call(id, Ok(page(SECOND))).unwrap(), moved);
}

#[test]
fn independent_targets_complete_out_of_order() {
    let mut app = load(
        "
state: {left: 0, right: 0}
body:
  type: column
  children:
    - type: text
      text: '{{ left }} {{ loading(left) }} / {{ right }} {{ loading(right) }}'
    - type: button
      id: a
      text: Left
      on: {click: left = files.count()}
    - type: button
      id: b
      text: Right
      on: {click: right = files.count()}
",
        "id: io.meshine.files/1\nmethods: {count: {result: integer}}",
    )
    .unwrap();
    app.dispatch("a", "click").unwrap();
    app.dispatch("b", "click").unwrap();
    let calls = app.take_calls();
    assert_eq!(calls.len(), 2);
    let partial = app.finish_call(calls[1].id, Ok(Value::Integer(7))).unwrap();
    assert_eq!(rows(&partial)[0], Node::Text("0 true / 7 false".into()));
    let done = app.finish_call(calls[0].id, Ok(Value::Integer(3))).unwrap();
    assert_eq!(rows(&done)[0], Node::Text("3 false / 7 false".into()));
}

#[test]
fn provider_errors_are_bounded_at_character_boundaries() {
    let mut app = first_page();
    let id = request(&mut app, "next", "/", 1);
    let tree = app.finish_call(id, Err("€".repeat(1000))).unwrap();
    assert_eq!(rows(&tree)[2], Node::Text("€".repeat(341)));
}

#[test]
fn failure_view_errors_cannot_restore_a_completed_request() {
    let mut app = load(
        "
state: { page: { hint: Retry } }
body:
  type: column
  children:
    - { type: button, id: go, text: Go, on: { click: page = files.list() } }
    - { type: text, if: loading(page), text: Loading }
    - { type: text, if: failed(page), text: '{{ page.hint }}' }
",
        "id: files/1\nmethods: {list: {result: object}}",
    )
    .unwrap();
    app.dispatch("go", "click").unwrap();
    let first = app.take_calls()[0].id;
    app.finish_call(first, Ok(page("{}"))).unwrap();
    app.dispatch("go", "click").unwrap();
    let second = app.take_calls()[0].id;
    let tree = app.finish_call(second, Err("offline".into())).unwrap();
    assert!(matches!(&tree,Node::Text(text) if text.contains("Reload")));
    assert_eq!(app.render().unwrap(), tree);
    assert!(app.dispatch("go", "click").is_err());
    assert_eq!(app.finish_call(second, Ok(page("{}"))).unwrap(), tree);
}
