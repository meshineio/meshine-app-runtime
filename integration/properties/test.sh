#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export RUNTIME_ROOT=$PWD
export MESHINE_RUNTIME="$PWD/runtime/target/debug/libmeshine_runtime.so"
remote=$(cd "${REMOTE_CONTROL_DIR:-../meshine-remote-control}" && pwd)
(cd runtime && cargo build --locked)
(cd bindings/js && npm test)
(cd bindings/dart && dart test)
overlay=$(mktemp)
trap 'rm -f "$overlay"' EXIT
node -e 'const [dest,src,path]=process.argv.slice(1);require("node:fs").writeFileSync(path,JSON.stringify({Replace:{[dest]:src}}))' \
  "$remote/runtime_property_test.go" "$PWD/integration/properties/provider_test.go" "$overlay"
(cd "$remote" && go test -count=1 -overlay="$overlay" . -run '^TestRuntime(Property|Actions|Sample)$')
