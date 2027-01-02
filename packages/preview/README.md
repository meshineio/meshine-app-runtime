# App Engine preview

A desktop app for building app engine apps: controls on the left, the app drawn on a phone on
the right with the same renderer and controller the mobile app uses. A fake desktop answers the phone's
calls, so no desktop or phone is needed.

```
(cd runtime && cargo build --locked)
cd packages/preview
flutter run -d linux
```

It opens the widget gallery, which shows every widget with its YAML.

- **App and screen**: any folder in `examples/` with an `app.yaml`.
- **Live reload**: save any file in `examples/` and the phone reloads. A broken file shows
  its error above the phone, which keeps the last good version.
- **Desktop supports**: a switch for each capability the app uses. Turn one off to see the
  app on a desktop without it.
- **YAML** and **Calls**: the files the app is made of, and each change or action with the
  fake desktop's answer.

The fake desktop offers Remote Control's services (volume, brightness, mute, lock and media)
and keeps their state, so a tap shows on the next read. An app that requires any other service
shows an error.

Renderer changes in `renderers/flutter` show with Flutter's hot reload (`r`).
