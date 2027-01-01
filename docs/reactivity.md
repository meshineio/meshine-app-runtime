# Reactivity · v0.1 draft

Each screen owns local state. Interpolation produces text. A bind expression
preserves the result type. A model reads a writable property and sends
changes back on the widget's edit event. Expressions are pure. Only event
handlers may mutate state or request service actions.

```yaml
type: column
children:
  - type: text
    if: files.loading
    text: Loading…
  - type: button
    for: file in files.entries
    key: file.id
    text: "{{ file.name }}"
    on:
      click: files.open(file.path)
```

Each iteration introduces a local name. Require distinct keys among siblings
and dispatch by key so sorting preserves identity. Reject stale events for
removed rows. Track subscriptions for mounted bindings and release them
when the last consumer disappears.

Initially support integer names in text and checked integer addition in
click handlers. Extend the grammar only with tested examples. Evaluate
read-only computed properties and component scopes after the basics work.
