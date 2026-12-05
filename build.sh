#!/usr/bin/env bash
# build.sh — build a deployable Magi contract wasm.
#
# The wasm-opt step is NOT optional. wasm-ld encodes call_indirect's table
# index as a padded LEB128, which the node's consensus admission guard
# refuses; wasm-opt re-encodes every LEB canonically. A contract built without
# it DEPLOYS FINE and then fails every call with
# "wasm admission refused: instruction not admitted". See readme.md.
set -euo pipefail
cd "$(dirname "$0")"

IMAGE="${MAGI_RUST_IMAGE:-magi-rustwasm:2}"
CRATE=rust_contract_template

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
	echo "==> building $IMAGE (rust + binaryen)"
	docker build -t "$IMAGE" .
fi

mkdir -p artifacts

echo "==> cargo build + wasm-opt"
docker run --rm -v "$PWD":/work -w /work "$IMAGE" bash -c "
set -e
cargo build --release --target wasm32-unknown-unknown
wasm-opt -Oz --enable-bulk-memory --enable-sign-ext \
  target/wasm32-unknown-unknown/release/${CRATE}.wasm \
  -o artifacts/main.wasm
"

RAW="target/wasm32-unknown-unknown/release/${CRATE}.wasm"
echo
echo "raw      : $(stat -c%s "$RAW") bytes  (NOT deployable)"
echo "artifact : artifacts/main.wasm  $(stat -c%s artifacts/main.wasm) bytes"
echo "sha256   : $(sha256sum artifacts/main.wasm | cut -d' ' -f1)"
echo
echo "Next: verify admission, then deploy."
echo "  ./scripts/guardcheck.sh            # must print ADMITTED"
echo "  ./deploy.sh testnet \"my-contract\"  # costs 10 HBD/TBD on L1"
