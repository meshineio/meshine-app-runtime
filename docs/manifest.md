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
The first prototype reads a single [counter screen](../runtime/examples/counter.yaml).
See [component syntax](reactivity.md#reusable-components). Migration from include blocks remains open.
