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
