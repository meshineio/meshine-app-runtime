# Shared runtime · v0.1 draft

An app registers a bundle with the Meshine daemon. Web and mobile clients
fetch it at startup. The host verifies the publisher and resolves resources
inside the bundle. Transport, encryption and key exchange stay in host code.

The synchronous Rust core accepts three kinds of input.

- Load a validated screen with initial state and allowed service descriptions.
- Dispatch a widget event by stable identity with an optional value.
- Update a property or complete a pending request from the host.

Each step returns a resolved widget tree and any requested host operations.
Start with full screen evaluation. Vue and Flutter retain native focus and
scroll state by key and own layout, painting and input. Measure the cost of
large lists before introducing incremental updates.

Treat bundles as untrusted. See the [host boundary and
limits](manifest.md#meshine-registration-today). The host must confirm
sensitive actions using trusted UI. Providers must check permissions on
every operation.

## Prototype coverage

The [bridges](bridges.md) share a counter fixture. Vue and Flutter tests
exercise clicks and keyed row reordering. The Meshine integration check
compares the two Rust builds for an audio slider, paged file browser and
reconnecting sensor. The Resource Monitor pilot lives in the web and mobile clients.
The JavaScript and Dart bindings have no UI framework dependency.

See [manifest](manifest.md), [reactivity](reactivity.md) and
[services](services.md). These proposals may change as examples reveal gaps.
