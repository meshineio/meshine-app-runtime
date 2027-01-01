#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$PWD
daemon=${MESHINE_DIR:-"$root/../meshine"}
daemon=$(cd "$daemon" && pwd)
export EXAMPLES="$root/runtime/examples"
BUNDLES=$(mktemp -d)
export BUNDLES
trap 'rm -rf "$BUNDLES"' EXIT
node -e 'const [dest,src]=process.argv.slice(1);require("node:fs").writeFileSync(process.env.BUNDLES+"/overlay.json",JSON.stringify({Replace:{[dest]:src}}))' \
  "$daemon/internal/userd/runtime_bundle_test.go" "$root/integration/manifest_test.go"
(cd "$daemon" && go test -count=1 -overlay="$BUNDLES/overlay.json" ./internal/userd -run '^TestRuntimeBundles$')
cd web
npm run build:wasm
node integration/meshine.mjs
npm exec --offline -- vitest run integration/runtime.spec.ts
cd ../runtime
cargo build --locked
export MESHINE_RUNTIME="$PWD/target/debug/libmeshine_runtime.so"
(cd "$daemon" && go test -count=1 -overlay="$BUNDLES/overlay.json" ./internal/userd -run '^TestLiveResourceMonitor$')
cd ../packages/renderer-dart
flutter test --no-pub --reporter expanded integration/meshine_test.dart
