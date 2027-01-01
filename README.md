# Meshine App Runtime

Renders Meshine apps from YAML manifests on web (Vue) and mobile (Flutter).

An app is a folder with an `app.yaml` and its screens. Screens are built from ready-made blocks, which call
procedures on your machine:

```yaml
id: home
title: Remote Control

layout:
  type: grid
  columns: 2
  children:
    - id: lock
      include: app-engine/blocks/confirm.yaml
      label: Lock screen
      confirm: Lock the screen now?
      icon: lock
      call: com.deskconn.remotecontrol.screen.lock
```

See [`examples/`](examples) for complete apps, and [`blocks/`](blocks) for each block and its fields.

## Layout

- `runtime/` contains the Rust crate and its native and WebAssembly entry points.
- `bindings/js/` and `bindings/dart/` expose sessions without a UI framework.
- `renderers/vue/` and `renderers/flutter/` render the resolved tree and support existing manifest apps.
- `examples/runtime/` contains shared YAML screens and service descriptions. Other example folders contain complete apps.
- `blocks/` and `icons/` contain the existing manifest blocks and icon names.
- `packages/preview/` contains the Flutter desktop preview.
- `integration/` tests the runtime against an isolated Meshine daemon.

## Test

See the [binding prerequisites](docs/bridges.md) for Rust targets and wasm-bindgen.
Run the following from the repository root on Linux.

```sh
(cd runtime && cargo build --locked && cargo test --locked)
export MESHINE_RUNTIME="$PWD/runtime/target/debug/libmeshine_runtime.so"
(cd bindings/js && npm test)
(cd bindings/dart && dart pub get && dart test)
(cd renderers/vue && npm install && npm test)
(cd renderers/flutter && flutter pub get && flutter test)
```

## Experimental Rust runtime

See the [v0.1 design](docs/architecture.md) for the proposed shared core.
The existing Vue and Flutter clients still use the format above.

Run the local counter from the repository root.

```sh
cd runtime
cargo run --example counter
cargo test
```

The counter prints the tree before and after two clicks. Explore
[bindings and components](docs/reactivity.md), [services](docs/services.md),
[JavaScript and Dart bindings](docs/bridges.md) and
[Meshine integration](docs/manifest.md#meshine-registration-today).
The shared renderers are opt-in. The isolated daemon integration test reads a real
[process count](docs/manifest.md#read-only-resource-monitor-pilot) and
simulates the audio, directory and temperature providers.

The [live Resource Monitor adapters](docs/manifest.md#live-resource-monitor-adapter)
live in the client repositories. They poll an isolated daemon in the optional
`./integration/test-meshine.sh --live` check and feed the same
YAML screen through WebAssembly and native Dart.
