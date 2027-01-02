# Meshine App Runtime

Renders Meshine apps from YAML manifests on web (Vue) and mobile (Flutter).

An app is a folder with an `app.yaml` and its screens. A screen is made of widgets. They show and
change values of services that your machine offers, and run their actions:

```yaml
id: home
title: Sound

body:
  type: column
  children:
    - type: slider
      model: output.volume
      label: "Volume: {{ output.volume }}%"
      min: 0
      max: 100
    - type: switch
      model: sound.muted
      label: Mute
```

See the [widget gallery](examples/gallery/screens/home.yaml) for every widget, with YAML to copy, and
[Remote Control](examples/remote-control) for an app that uses services. The [preview](packages/preview)
runs them on your computer without a phone.

## Layout

- `runtime/` contains the Rust crate and its native and WebAssembly entry points.
- `bindings/js/` and `bindings/dart/` expose sessions without a UI framework.
- `renderers/vue/` and `renderers/flutter/` render the resolved tree.
- `examples/runtime/` contains shared YAML screens and service descriptions. Other example folders contain complete apps.
- `icons/` contains the icon names both renderers share.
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

## Rust runtime

See the [v0.1 design](docs/architecture.md) for the shared core.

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
The isolated daemon integration test reads a real
[process count](docs/manifest.md#read-only-resource-monitor-pilot) and
simulates the audio, directory and temperature providers.
