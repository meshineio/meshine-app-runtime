# App Engine preview

A desktop app for building app engine apps: controls on the left, the app drawn on a phone on
the right with the same renderer the mobile app uses. A fake desktop answers the phone's
calls, so no desktop or phone is needed.

## Try it

1. Install Flutter 3.41 or newer with Linux desktop support.
2. From this repository, run:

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

- **App and screen**: any folder in `examples/` with an `app.yaml`.
- **Live reload**: save any file in `examples/` and the phone reloads. A broken file shows
  its error above the phone, which keeps the last good version.
- **Desktop supports**: a switch for each `context.capabilities.<name>` the app checks. Turn
  one off to see the app on a desktop without that feature.
- **YAML** and **Calls**: the files the app is made of, and each procedure call with the fake
  desktop's answer.

The fake desktop knows Remote Control's procedures (lock, brightness, mute, media) and keeps
their state, so a tap shows on the next read. Any other procedure answers null.

Renderer changes in `packages/renderer-dart` show with Flutter's hot reload (`r`). Block
templates are built into the renderer (`lib/src/blocks.dart`), so a change in `blocks/` needs
the same change there, then a hot reload.
