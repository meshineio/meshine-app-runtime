# Manifest · v0.1 draft

A proposed app.yaml names the entry screen and any required service versions.

```yaml
id: io.meshine.audio
name: Audio
version: 1.0.0
entry: main
screens:
  main: screens/main.yaml
uses:
  audio: io.meshine.audio/1
```

The corresponding screen could be written as follows.

```yaml
title: Audio
body:
  type: column
  children:
    - type: slider
      model: audio.volume
      min: 0
      max: 100
    - type: button
      id: mute
      text: Mute
      bind:
        disabled: audio.muted
      on:
        click: audio.mute()
```

Validate entry references, unique widget IDs, widget properties and service
members before dispatch. Resolve paths only within the registered bundle.
The first prototype reads a single [counter screen](../examples/runtime/counter.yaml).
See [component syntax](reactivity.md#reusable-components). Migration from include blocks remains open.

## Meshine registration today

The current daemon expects a different registration envelope from the
proposal above. The [integration test](../integration/manifest_test.go)
registers this shape in an isolated instance of Meshine's user daemon.

```yaml
app: { id: runtime-volume, name: Volume }
api: { key_exchange: com.deskconn.example.key.exchange }
entry_screen: main
screens: [main.yaml]
uses: { audio: io.meshine.audio/1 }
```

The key exchange is an example registration value. A working provider
must supply its own. Put `id: main` at the top of
[the volume screen](../examples/runtime/volume.yaml) for `main.yaml`.
Meshine resolves the file list into a map keyed by screen ID before
returning the enabled app. The registration envelope stays outside the
screen language.

The web and mobile clients open any manifest that has `uses` with the shared
[property app](bridges.md#property-apps) controller. It fetches the resolved
JSON and passes it to `load_bundle`. Reserve `load` for trusted local YAML.

The host must authenticate the source and approve each grant for this
device and app. Only include permitted members in the service description.
Never construct grants from the bundle's own declarations. Rust requires
matching app and entry IDs and exact service aliases and versions. It renders
plain text and accepts no paths or executable scripts as widgets. The host
must authorize each effect and dispose the session on revocation. The
prototype does not verify publisher signatures or implement a permission UI.

The bridge caps each JSON command at 1 MiB. A resolved manifest may contain
10,000 JSON values at depth up to 32, with keys up to 256 bytes and string
values up to 8 KiB. The runtime caps computed properties at 256 and component
instances at 64. A per-render budget charges widget visits, row expansion,
lookups and text copying. This limits nested loop expansion even on later
updates. These prototype limits do not replace host resource controls.

### Integration check

On Linux, install the [bridge prerequisites](bridges.md), run `npm install`
in `renderers/vue/`, `dart pub get` in `bindings/dart/` and `flutter pub get`
in `renderers/flutter/`. With the
Meshine Go checkout in `../meshine` or `MESHINE_DIR`, run
`./integration/test-meshine.sh` from the repository root.

The script uses a Go test overlay and temporary daemon storage. It
registers, fetches and disables four apps. It replays the fetched
manifests through the JavaScript binding, simulates audio, file and sensor
provider responses, then compares the native Dart and WebAssembly trees,
errors and effects for every command. It leaves the running daemon alone.

### Read-only Resource Monitor pilot

The [process count screen](../examples/runtime/processes.yaml) reads only
aggregate data from a [read-only service](../examples/runtime/processes.service.yaml).
During the integration test, the isolated daemon serves real machine data
through its encrypted process list API. The test requests the smallest
page and retains only the total and availability flags. It disables Resource
Monitor in the temporary daemon, verifies the request fails, then restores
access and requests a fresh count.

Vue and Flutter replay those samples and check the displayed text across
all three states. The count disappears while access is unavailable.
The test removes the temporary samples and traces on exit. It exercises
discrete reads and permission changes. Continuous subscriptions and
network reconnection remain outside this pilot.

### Live system service

The [system screen](../examples/runtime/system.yaml) uses the read-only
[system service](../examples/runtime/system.service.yaml), which Meshine's
daemon provides while Resource Monitor is enabled. It returns the
machine-wide process count and the 20 processes using the most resident
memory, as a PID, name and whole MiB value. The daemon leaves out command
lines, executable paths, owners and process controls. Register the screen
with this `app.yaml`.

```yaml
app: { id: processes, name: Processes }
api: { key_exchange: com.deskconn.key.exchange }
requires: [resource-monitor]
uses: { system: io.meshine.system/1 }
entry_screen: main
screens: [main.yaml]
```

`./integration/test-meshine.sh` also runs the JS and Dart controllers
against this service in the isolated daemon. Each approves the app, shows
real process data, then loses access when Resource Monitor is disabled.
Process details pass through pipes and are never written to disk.
