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
[description](../examples/runtime/files.service.yaml) and a complete
snapshot. The host checks the requested version and permissions. The core
checks the ID format, property names, types and integer ranges.

The [file browser](../examples/runtime/files.yaml) uses ordinary bindings.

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
property values through `Runtime::snapshot`. A rejected snapshot blocks stale actions. The host displays the error
and renders again. A valid replacement restores the controls. Lists and objects are checked
at the top level. Row fields are resolved when rendered.

Transient events have a name and payload type. Providers can validate
payloads with `Service::check_event`. Screen event handlers are outside this prototype.

Run `cargo test --test services` in `runtime/` to exercise the
[mock provider](../runtime/tests/services.rs) without a network connection.

## Two-way integer bindings

The [volume screen](../examples/runtime/volume.yaml) uses a writable
integer from the [audio description](../examples/runtime/audio.service.yaml).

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

On an invalid observation, show the host error and render the stale
slider. Replace the subscription before accepting another sample. If rollback
reveals invalid data, the session drops pending effects and requires a reload.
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

## Asynchronous method results

The [directory browser](../examples/runtime/directory.yaml) assigns the
result of [a listing request](../examples/runtime/directory.service.yaml)
to a local variable. The initial value gives the screen data to render
before the first click.

```yaml
state:
  root: /
  page: { path: /, entries: [], next: 0, more: false }
body:
  type: column
  children:
    - type: button
      id: home
      text: Home
      on:
        click: page = files.list(root, 0)
    - type: text
      if: loading(page)
      text: Loading…
    - type: text
      if: failed(page)
      text: "{{ error(page) }}"
```

The host drains `take_calls()` and returns each assigned result to the
same runtime with `finish_call(call.id, Ok(value))` or
`finish_call(call.id, Err(message))`. Use a display-safe message. The runtime caps provider errors at 1024 bytes. On
disconnect, report failures for outstanding calls. The runtime never
replays calls. A call without an assignment shows its progress and any
error on the button that started it, so finish it too.

A target must be a top-level local variable matching the method's declared
result type. Its previous value stays visible during loading and on failure.
A result that fails type checking or rendering also sets the error state.
If the failure view itself cannot render, the runtime displays a reload
message and disables controls. Otherwise, retrying clears the error. A successful result replaces the entire value.

Only the latest request per target can commit. The Next button requests
`page = files.list(page.path, page.next)`. Opening a directory requests
`page = files.list(entry.path, 0)` and supersedes pending paging. A direct
local update to the same target also invalidates pending results.
Other targets remain independent. The host may still execute a superseded
call, so this rule only controls which results appear on screen.

## Try Audio Control in a browser

With the Vue dependencies and WASM build tools installed, run
`npm run audio` from `renderers/vue`. The [screen](../renderers/vue/audio/main.yaml)
uses the shared Rust runtime. A simulated desktop delays each volume write
by 600 ms. It never changes system audio.

Drag the top slider rapidly and toggle mute. The latest edit stays visible
while the desktop catches up. Move the desktop slider during a pending
write to force a revision conflict. You should see the desktop value and
an error. A new edit clears the error. The checkbox simulates rejection.

Mute uses a method and a Boolean snapshot because the current two-way
binding supports integers only. The simulated mixer supplies the revisions
a real desktop provider would need to implement.
