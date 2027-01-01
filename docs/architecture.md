# Shared runtime · v0.1 draft

An app registers a bundle with the Meshine daemon. Web and mobile clients
fetch it at startup. The host verifies the publisher and resolves resources
inside the bundle. Transport, encryption and key exchange stay in host code.

The proposed synchronous Rust core accepts three inputs.

- Load a validated screen with initial state and allowed service descriptions.
- Dispatch a widget event by stable identity with an optional value.
- Update a property or complete a pending request from the host.

Each step returns a resolved widget tree and any requested host operations.
Start with full screen evaluation. Vue and Flutter retain native focus and
scroll state by key and own layout, painting and input. Measure the cost of
large lists before introducing incremental updates.

Treat bundles as untrusted. Before connecting to the daemon, bound input
bytes, YAML expansion, depth, nodes, expression work and effects. Render
plain text and restrict external URLs. The daemon checks grants on every
operation. The host confirms sensitive actions using trusted UI.

## Iteration plan

Start with the local [counter](../runtime/examples/counter.yaml). Then run
identical input sequences and compare trees and effects across Rust, Vue
and Flutter for an audio slider, paged file browser and reconnecting sensor.
Keep the current clients working during evaluation. Decide how to migrate
existing blocks after these examples work.

See [manifest](manifest.md), [reactivity](reactivity.md) and
[services](services.md). These proposals may change as examples reveal gaps.
