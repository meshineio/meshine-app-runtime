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

The web and mobile clients provide `loadMeshineApp`. Use it with an authenticated
host connection, a new runtime session, the selected app ID and host
grants. The adapters call `com.deskconn.manifest.get`. They pass the
resolved JSON to `load_bundle`. Reserve `load` for trusted local YAML.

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

### Live Resource Monitor adapter

The [system screen](../examples/runtime/system.yaml) uses the read-only
[system service](../examples/runtime/system.service.yaml). This is a separate
grant from the count-only pilot because it discloses process names and PIDs.
The host decides which app may see them. The adapters in
`meshine-web/src/services/resourceMonitor.ts` and
`meshine-mobile/lib/core/runtime/resource_monitor.dart`
call Meshine's encrypted process list procedure, requesting up to 20 rows
in descending resident memory order. Each publishes the machine-wide
process count and a list of PID, name and whole MiB values. Neither exposes
command lines, executable paths, owners or process controls to the screen.

After authorizing the app, use the current host session to load the bundle.
For example, the web host can wire its existing encrypted caller as follows.

```ts
const initial = await loadMeshineApp(host, runtime, appId, {
  system: resourceMonitorGrant(),
})
render(initial.tree)
const stop = subscribeResourceMonitor(
  async (procedure, args) => {
    const session = await sessionCacheStore.acquire(realm)
    if (!session) throw new Error('Offline')
    return encryptedCall(session, procedure, args)
  },
  command => render(sendRuntime(runtime, command).tree),
)
```

In Dart, import `package:deskconn_mobile_app/core/runtime/resource_monitor.dart`. Supply
`{'system': resourceMonitorGrant()}` to `loadMeshineApp`. Pass the
authorized encrypted reader and a callback that renders
`session.send(command)['tree']` to `subscribeResourceMonitor`.

Meshine currently exposes this data through reads. The adapters read
immediately and wait two seconds after each completion before polling
again. Failed or malformed reads clear the list. A read that takes ten
seconds clears the view and its eventual reply is ignored. The host must
set a finite transport timeout because the next read waits for the previous
one to settle. Acquire the current authorized connection on each read.
Call `stop()` before disposing the runtime, switching devices or revoking
the grant. Drop the old screen and create a new session on a device switch.

To include both live adapters, run `./integration/test-meshine.sh --live`
after installing dependencies in the pilot checkouts of `../meshine-web`
and `../meshine-mobile`. Override those paths with `MESHINE_WEB_DIR` and
`MESHINE_MOBILE_DIR` if needed. The daemon runs in isolation. A Go test host performs encrypted calls over a local Meshine
session. Each client fetches the registered manifest, polls, observes
permission loss, then reads again through a replacement connection. The
test exchanges data through pipes without writing process details to disk.
