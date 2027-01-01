#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$PWD
daemon=${MESHINE_DIR:-"$root/../meshine"}
daemon=$(cd "$daemon" && pwd)
export EXAMPLES="$root/examples/runtime"
BUNDLES=$(mktemp -d)
export BUNDLES
trap 'rm -rf "$BUNDLES"' EXIT
node -e 'const [dest,src]=process.argv.slice(1);require("node:fs").writeFileSync(process.env.BUNDLES+"/overlay.json",JSON.stringify({Replace:{[dest]:src}}))' \
  "$daemon/internal/userd/runtime_bundle_test.go" "$root/integration/manifest_test.go"
(cd "$daemon" && go test -count=1 -overlay="$BUNDLES/overlay.json" ./internal/userd -run '^TestRuntimeBundles$')
(cd bindings/js && npm test)
(cd renderers/vue && node integration/meshine.mjs && npm exec --offline -- vitest run integration/runtime.spec.ts)
(cd runtime && cargo build --locked)
export MESHINE_RUNTIME="$root/runtime/target/debug/libmeshine_runtime.so"
(cd bindings/dart && dart test)
(cd renderers/flutter && flutter test --no-pub --reporter expanded integration/meshine_test.dart integration/tree_test.dart)

# The live adapters belong to the client repositories.
if [ "${1:-}" = --live ]; then
  export MESHINE_WEB_DIR="${MESHINE_WEB_DIR:-$root/../meshine-web}"
  export MESHINE_MOBILE_DIR="${MESHINE_MOBILE_DIR:-$root/../meshine-mobile}"
  (cd "$MESHINE_WEB_DIR" && npm run runtime:build)
  (cd "$daemon" && go test -count=1 -overlay="$BUNDLES/overlay.json" ./internal/userd -run '^TestLiveResourceMonitor$')
fi
