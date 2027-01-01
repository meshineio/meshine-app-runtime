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
- `packages/preview/`: the desktop preview app
- `packages/renderer-dart/`: the Flutter renderer
- `web/`: the Vue renderer

## Try the preview app

The preview app shows an app on a phone with the same renderer the mobile app uses, next to a
fake desktop, so no desktop or phone is needed.

1. Install Flutter 3.41 or newer with Linux desktop support.
2. Run the preview from this repository:

   ```bash
   cd packages/preview
   flutter run -d linux
   ```

3. Pick `Remote Control` in the **App** list.
4. Tap a block on the phone, for example **Lock screen**, and confirm the dialog. The **Calls**
   tab shows the procedure call and the fake desktop's answer.
5. Edit `examples/remote-control/screens/home.yaml` in your editor and save. The phone reloads;
   a broken file shows its error while the phone keeps the last good version.
6. Turn off a capability under **Desktop supports** to see the app on a desktop without it.

## Test

```bash
(cd web && npm install && npm test)
(cd packages/renderer-dart && flutter test)
```
