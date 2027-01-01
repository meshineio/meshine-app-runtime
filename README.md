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

- `blocks/`: the ready-made blocks
- `examples/`: example apps
- `icons/`: the icon names blocks can use
- `packages/renderer-dart/`: the Flutter renderer
- `web/`: the Vue renderer

## Test

```bash
(cd web && npm install && npm test)
(cd packages/renderer-dart && flutter test)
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

The example prints the resolved tree before and after two clicks. It accepts
trusted local screens only. Remote bundles and service calls are future work.
