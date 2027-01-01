# Services · v0.1 draft

A service exposes observable properties, callable methods and transient
events. Generate versioned descriptions from registered APIs where possible.
Include types, ranges, units and writability. A manifest requests access.
Only the host supplies approved capabilities. Local and mock providers can
implement the same contract.

## Rust prototype

The host resolves manifest aliases against approved service IDs such as
`io.meshine.files/1`. It passes a map of aliases to `Grant` values into
`Runtime::load_with_services`. Each grant contains a versioned
[description](../runtime/examples/files.service.yaml) and a complete
snapshot. The host checks the requested version and permissions. The core
checks the ID format, property names, types and integer ranges.

The [file browser](../runtime/examples/files.yaml) uses ordinary bindings.

```yaml
- type: button
  for: file in files.entries
  key: file.path
  id: open
  text: "{{ file.name }}"
  on:
    click: files.open(file.path)
```

After dispatch, the host drains `Runtime::take_calls()` once and routes
each call by alias and method. Rendering alone never queues a call.
Arguments currently support scalar expressions. The host supplies new
property values through `Runtime::snapshot`. A rejected snapshot leaves
the previous screen and handlers intact. Lists and objects are checked
at the top level. Row fields are resolved when rendered.

Transient events have a name and payload type. Providers can validate
payloads with `Service::check_event`. Screen event handlers and asynchronous
method results are outside this prototype.

Run `cargo test --test services` in `runtime/` to exercise the
[mock provider](../runtime/tests/services.rs) without a network connection.

## Two-way integer bindings

The [volume screen](../runtime/examples/volume.yaml) uses a writable
integer from the [audio description](../runtime/examples/audio.service.yaml).

```yaml
type: slider
model: audio.volume
min: 0
max: 100
```

The host renders the initial value as stale and disables editing until
`observe("audio.volume", 20, 4)` supplies a value and revision. Use
`observe` for subsequent updates to any property referenced by a slider.
Unversioned service snapshots still update other properties.

Pass slider input to `edit(model, value)`. Render the returned tree and
drain `take_writes()` after edits and completions. Each write carries an ID,
model, value and base revision. Complete it with
`finish_write(id, Ok((actual_value, revision)))` or
`finish_write(id, Err(message))`. A rejection discards queued edits.
Each slider reports `Stale`, `Ready`, `Pending` or `Error(message)`.

Slider bounds restrict edits. Renderers clamp the thumb and retain the real
service value in bindings. An invalid acknowledgement (including a revision
that fails to advance) cancels pending and queued edits and marks the model
stale. Replace the subscription and obtain a fresh sample before editing.

Call `disconnect(model)` when the subscription ends. The host must
discard messages from the previous subscription and resubscribe. The first
fresh observation starts a new revision sequence. Late write completions
are ignored by ID.

These semantics require increasing provider revisions per property and
a resulting revision on each successful write. The checked-out Meshine
daemon exposes no verified contract for these revisions. The prototype
exercises the host boundary with simulated provider responses in
[`tests/model.rs`](../runtime/tests/model.rs).

## Example write sequence

1. A slider reads volume 20 at revision 4.
2. The user drags to 35 and then 80. Display 80 while the write of 35
   is pending. Keep only the latest queued value for this slider.
3. When 35 is acknowledged at revision 5, send 80. Keep displaying 80.
4. If the provider rejects 80, show the latest confirmed value and error.
   Ignore older revisions. A successful acknowledgement must identify
   the resulting revision so delayed snapshots cannot undo the edit.

## Planned method results

Methods have request IDs, arguments and success or failure results.
Never replay calls automatically on reconnect. For a paged directory
listing, ignore late results after navigation. Decide how screens declare
result handling by prototyping that example.
