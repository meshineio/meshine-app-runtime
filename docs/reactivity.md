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

The [limited counter](../examples/runtime/limit.yaml) shows three ways to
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

Local state supports signed integers, Booleans, strings, lists and objects. Expressions can read
a name, use a literal, compare two integers with `>=` or invert a condition
with `not`. Use braces inside
text and write expressions directly under `bind`. Progress requires an
integer. A button's optional `disabled` binding requires a Boolean and
defaults to false. Loading checks hidden widgets and empty list templates. Row data and fields inside objects have no declared schema. They are
checked when used by a visible widget. Give conditional buttons distinct
IDs even when they cannot be visible at the same time. Slider IDs are
assigned by template order at load time, so identical models stay distinct.

Each successful click applies checked integer addition and renders the
whole screen. The runtime checks the disabled binding again before
dispatch so a delayed click cannot increment the counter past its limit.

### Widgets

The [widget gallery](../examples/gallery/screens/home.yaml) shows every
widget with YAML to copy. A test fails when a new widget is missing from it.

| Widget | Fields |
| --- | --- |
| `column`, `row` | `children`. A row wraps when it runs out of space. |
| `card` | `children`, in a framed column. It is left out while none of them is shown. |
| `grid` | `columns` from 1 to 6, `children`, optional `square`, where buttons look like cards. A child can take several columns with `span`. |
| `text` | `text` |
| `icon` | `name` from [the shared icons](../icons/names.txt) |
| `image` | `src`, `alt`. The source is a PNG, JPEG, GIF or WebP data URL. |
| `button` | `id`, `text`, `on.click`, optional `icon`, `confirm` and `bind.disabled` |
| `slider` | `model`, `min`, `max`, optional `label` and `step` |
| `switch` | `model`, `label` |
| `select` | `model`, `label`, `options` with a `label` and `value` each |
| `progress` | `bind.value`, a percentage |
| `component` | `id`, `name`, `bind`, `on`. See [components](#reusable-components). |

A slider edits an integer, a switch a Boolean and a select any single value.
Each can be local state or a writable service property. The runtime accepts an edit only through a
visible widget that offers the value. Components cannot contain editable
widgets. Images are embedded because a URL could send values from the
screen to another server. An invalid image shows its `alt` text.

### Conditional widgets and lists

The [shopping list](../examples/runtime/list.yaml) renders a button for
each available item. Each click adds that item's current price to the total.

```yaml
- type: button
  for: item in items
  key: item.id
  if: item.available
  id: add
  text: "Add {{ item.name }}"
  on:
    click: total += item.price
```

Use a stable, nonempty string or integer from the row as its key. For
a list of integers, use `for: price in prices` and `key: price`. Keys are
compared as text and must be unique among siblings, including hidden rows.
Nested loops can read outer row fields. Each `if` requires a Boolean.

Call `Runtime::update("items", Value::List(rows))` to replace the list.
The runtime returns a new tree with a `Node::Keyed` wrapper for each visible
row. A root widget with either directive renders inside a column.
Give each button template a distinct ID within its screen or component, even in separate loops.
Pass the rendered button ID unchanged to `dispatch`. The runtime reserves
IDs starting with `@` for keyed rows. Reordering preserves IDs, and hidden
or removed buttons reject clicks. A failed update preserves the previous
state and click handlers.

### Computed properties

The [computed counter](../examples/runtime/computed.yaml) uses one condition
to show a message and disable a button.

```yaml
state: { count: 0, limit: 2 }
computed:
  full: count >= limit
```

Use `if: full`, `bind: { disabled: full }` or `{{ full }}` in text.
Computed properties are read-only screen values. They use the same scalar
expressions as bindings, including service fields and request status helpers.
They can reference other computed properties in any order. The runtime
checks for cycles and name conflicts at load time and evaluates each
property once per full render. Loop variables are local to their rows.

### Reusable components

The [volume controls](../examples/runtime/components.yaml) declare a
screen-local component once and mount it twice using distinct IDs.
Each instance owns its initial state for the lifetime of the screen.
The parent supplies typed scalar props through `bind`. A child can read
those props and change its own state. To request a parent action, it
calls `emit(raise)`. The runtime resolves the instance's `on.raise` handler
in the parent scope. Events have no payload and do not bubble.
An unhandled event fails validation when the emitting button renders.

This prototype supports static instances. Nested components, components
inside loops and direct service access from a child are unsupported.
