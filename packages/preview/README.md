# App Engine preview

A desktop app for building app engine apps: controls on the left, the app drawn on a phone on
the right with the same renderer the mobile app uses. A fake desktop answers the phone's
calls, so no desktop or phone is needed.

```
(cd runtime && cargo build --locked)
cd packages/preview
flutter run -d linux
```

It opens the widget gallery, which shows every widget of the Rust runtime with its YAML. Apps with
`uses` in their `app.yaml` run in the Rust runtime, and other apps use blocks. The preview can't
simulate services yet, so an app that uses one, such as Remote Control, shows an error.

- **App and screen**: any folder in `examples/` with an `app.yaml`.
- **Live reload**: save any file in `examples/` and the phone reloads. A broken file shows
  its error above the phone, which keeps the last good version.
- **Desktop supports**: a switch for each `context.capabilities.<name>` the app checks. Turn
  one off to see the app on a desktop without that feature.
- **YAML** and **Calls**: the files the app is made of, and each procedure call with the fake
  desktop's answer.

For apps that use blocks, the fake desktop knows Remote Control's procedures (lock, brightness, mute, media) and keeps
their state, so a tap shows on the next read. Any other procedure answers null.

Renderer changes in `renderers/flutter` show with Flutter's hot reload (`r`). Block
templates are built into the renderer (`lib/src/blocks.dart`), so a change in `blocks/` needs
the same change there, then a hot reload.
