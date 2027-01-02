# Runtime bindings

Both clients send JSON commands to a session that owns one Rust runtime.
Load once with `{ "op": "load", "yaml": "..." }` and optional host grants.
Each grant contains a service description and snapshot. A successful command
returns `tree`, `calls` and `writes`, plus `screen_id` and `title` when supplied. Deliver effects once. A failed command
returns `error`. Use integers within JavaScript's safe integer range across
clients. See the [commands](../runtime/src/bridge.rs) and the shared
[counter trace](../runtime/fixtures/counter.json).

Commands use integer JSON numbers. Null and floating-point method results
fail the assigned request. Malformed write confirmations require a new
subscription. Return completions only to their originating session. If a
payload cannot be encoded or exceeds the host limit, send a small
`{"Err":"Result unavailable"}` for the same call ID instead.

Use the exported `sendRuntime(session, command)` helper in JavaScript or
`RuntimeSession.send` in Dart. They replace oversized payloads and handle parser rejections for
completions, snapshots and observations. The raw bridge rejects commands
over 1 MiB. Raw callers must handle size limits and `invalid_command`
errors by sending a small failure with the same ID, alias or model. If a service snapshot fails, show the error and render
again to replace the old controls until a valid snapshot arrives.

## JavaScript

Install the Rust target with `rustup target add wasm32-unknown-unknown`
and the matching CLI with `cargo install wasm-bindgen-cli --version 0.2.130 --locked`.
In `bindings/js/`, run `npm test` to build and test the browser module in Node.

```js
import init, { Session } from './dist/meshine_runtime.js'
import { sendRuntime } from './index.js'
await init()
const session = new Session()
try {
  const response = sendRuntime(session, { op: 'load', yaml })
  console.log(response)
} finally {
  session.free()
}
```

## Vue

Pass the response tree to `<RuntimeTree :tree="tree" @command="send" />`.
Controls use Bootstrap 5 class names, so load Bootstrap or style those classes.
The parent owns the session and passes emitted commands to `sendRuntime`. Replace the tree on success and handle the returned effects.
Run `npm run test:runtime` in `renderers/vue/` for the WebAssembly trace and Vue
integration tests. The existing manifest renderer remains available.

## Dart

Import `package:meshine_runtime/runtime_session.dart`. Pass a dynamic library
to `RuntimeSession`, call `send` with a command map and dispose the session
in a finally block or the owning widget's dispose method. Native errors
surface as Dart `StateError`s. Applications package the Rust library for
their target platform. To run the native integration tests on Linux from
the repository root, use the following commands.

```sh
(cd runtime && cargo build --locked)
export MESHINE_RUNTIME="$PWD/runtime/target/debug/libmeshine_runtime.so"
(cd bindings/dart && dart pub get && dart test)
```

## Flutter

Import `package:app_engine/runtime_tree.dart` and render
`RuntimeTree(tree: response['tree'], onCommand: send)`. The parent sends
commands to the session and updates the tree in response. Keyed rows use
Flutter value keys. The [widget tests](../renderers/flutter/integration/tree_test.dart)
exercise the native bridge with real Rust screens. With the same
`MESHINE_RUNTIME` environment variable, run `flutter pub get` and
`flutter test integration/tree_test.dart` in `renderers/flutter/`.

## Revisioned providers

A writable property is an integer, a Boolean or a string of up to 1,024 bytes.

For each approved model, supply an exact route in the host. A route accepts
`null` for an empty read or an edit object and returns decoded JSON. It
must check current authorization, enforce a timeout and use the provider's
encrypted connection. Never turn a model name into a procedure URI.

After loading, send `{"op":"poll_property","model":"audio.volume"}` and
repeat while visible. Route every response's optional `properties` array
once, including responses to edits and completions. In JS and Dart,
`await completeProperty(request, routes)` returns the next command to send
to the originating session if still mounted. Keep rendering the returned
tree. Disconnect on revocation or backgrounding, then poll on resume.
Use this protocol exclusively for that model. Other models can still use
the lower-level observe and finish_write commands.

The Rust bridge sends edits as `{epoch,base_revision,value}`. Providers
return `{epoch,revision,value}`, adding `conflict:true` when the edit was
stale. A definite refusal can return `{"rejected":true}`. Transport failures
and malformed replies disable editing until a fresh poll. Duplicate polls
are suppressed while a request is pending. A new epoch drops queued edits.
Late replies after disconnect are ignored. The host owns the polling timer.

Run `integration/properties/test.sh` on Linux with the Remote Control
checkout containing the revisioned provider in `../meshine-remote-control`
(or set `REMOTE_CONTROL_DIR`). Use its matching native XConn SDK and the
usual Rust, WASM and Dart build tools. The test overlays a Go test file
without modifying the checkout. JS and Dart send property requests over
stdio to a test host, which performs encrypted calls through an in-memory
router against Remote Control with a fake PulseAudio device. Both clients
verify the initial read, a successful edit and a competing external change.

## Discover slider routes

An authenticated host can pass approved catalogs as `providers` alongside
`bundle` in `load_bundle`, as an object keyed by the catalog procedure. First send the device's
capability list as `{"op":"request_access","id":"...","capabilities":[...],"optional":[...]}`,
with the manifest's `optional` list.
The response's `access` lists each available capability with its key exchange
and catalog procedure. Use this instead of
explicit grants for a screen composed of writable controls.
The provider supplies the service ID and schema, its capability ID and
opaque property routes. The manifest supplies aliases and versioned IDs
in `uses`. An alias can differ from the provider name.

A provider with the key exchange `org.example.climate.key.exchange` serves
its encrypted catalog at `org.example.climate.runtime.describe`. The
runtime uses only the entries for approved capabilities of that provider, and only routes
in that namespace ending in `.property`, `.snapshot` or `.method`. The manifest's own key exchange
is ignored. An enabled capability alone does not establish authorization,
so ask the user first. Never copy providers from YAML.

The load response includes routes for the writable properties the screen
binds or displays. Pass that response
and an authorized transport callback to `propertyRoutes` in JS or Dart.
The callback receives the capability, route and payload. Before sending, get a
fresh capability list and repeat `request_access`. It fails if the app or an approved
capability was disabled or its provider changed. An optional capability that
becomes available later waits until the app is opened again. Poll each model in the returned map. Until its first
sample arrives, the model is stale and uses a placeholder within its
declared range. Hide placeholder readings in the host until ready.

The [integration fixture](../integration/properties/load.json) uses
`output.volume` without embedding a procedure or a service schema. The
test host approves one provider and verifies the target on every call.

In provider mode each successful response includes `properties_ready`.
Render the screen only while this is true. A malformed first reply leaves
the screen unready, as does losing a previously confirmed binding.

`openPropertyApp` in JS and `PropertyApp` in Dart keep the user's approval
when a request fails, and recover on a later poll. Access ends when
`request_access` fails, the host closes the app, or about 30 seconds pass
without a full reading.

## Read-only services

A provider can offer a service without writable properties. Its catalog
entry has one `snapshot` route in place of `routes`. Properties can be
integers, Booleans, strings, lists or objects.

```json
{
  "capability": "climate",
  "service": {
    "id": "org.example.status/1",
    "properties": {"occupied": {"type": "boolean"}, "rooms": {"type": "list"}}
  },
  "snapshot": "org.example.climate.status.snapshot"
}
```

The route takes an empty payload and returns every property in one object,
so values that belong together stay consistent. It appears in the load
response under the service's alias. Poll that alias with `poll_property`
like a model. An incomplete or invalid reply leaves the screen unready
until a later poll succeeds.

## Actions

A provider can add methods to any service, or offer only methods. Each has
its own route ending in `.method`, in the provider's namespace.

```json
{
  "capability": "climate",
  "service": {
    "id": "org.example.vent/1",
    "properties": {"open": {"type": "boolean"}},
    "methods": {"open": {"args": ["integer"]}, "close": {}}
  },
  "snapshot": "org.example.climate.status.snapshot",
  "methods": {
    "open": "org.example.climate.vent.open.method",
    "close": "org.example.climate.vent.close.method"
  }
}
```

A route takes a JSON array with the arguments. The load response's `methods`
lists only the ones the screen calls. Route each entry of `calls` once and
answer with `finish_call`. Never retry a call, because it may have run
without an answer. Until it finishes, its button is disabled. A failure
shows below the button until the next click.

The load response's `permission` says what to ask the user, such as "read
climate and run its actions". It covers every capability the screen uses and
is null if there are none.

## Property apps

`openPropertyApp` in JS and `PropertyApp` in Dart run this whole sequence,
so a client has no provider-specific code. The client supplies three
authenticated calls with timeouts (`capabilities`, `manifest` and
`invoke`), shows the permission prompt and renders each state.

| State | Show |
| --- | --- |
| loading | A progress indicator |
| consent | A prompt asking to allow `permission`. Call `allow` once approved |
| ready | `RuntimeTree` with the tree and `send` |
| failed | A retry action that opens the app again |
| outdated | That the app needs updating, because it has no `uses` |

Before approval it only reads the catalog and manifest. Close it when the screen closes or goes to the background. That ends the
approval, including for calls still in flight. Capabilities are checked
before every read, write and action. Values refresh as soon as an action finishes.
