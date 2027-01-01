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

## Supported in the Rust prototype

The [limited counter](../runtime/examples/limit.yaml) shows three ways to
display the same state.

```yaml
- type: text
  text: "{{ count }} of {{ limit }}"
- type: progress
  bind:
    value: count
- type: button
  id: next
  text: Next
  bind:
    disabled: count >= limit
  on:
    click: count += 1
```

Local state supports signed integers and Booleans. Expressions can read
a name, use a literal or compare two integers with `>=`. Use braces inside
text and write expressions directly under `bind`. Progress requires an
integer. A button's optional `disabled` binding requires a Boolean and
defaults to false. Loading fails for unknown names or mismatched types.

Each successful click applies checked integer addition and renders the
whole screen. The runtime checks the disabled binding again before
dispatch so a delayed click cannot increment the counter past its limit.
