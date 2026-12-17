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

# Optional cargo features, and where the artifact lands. Both default to the
# plain build, so `./build.sh` with no environment is unchanged. Used to build
# the 0.21.0 BLS probe into its OWN artifact, so that the deployable
# artifacts/main.wasm never carries a host import the network may not have:
#   MAGI_RUST_FEATURES=bls-probe MAGI_RUST_OUT=artifacts/blsprobe.wasm ./build.sh
FEATURES="${MAGI_RUST_FEATURES:-}"
OUT="${MAGI_RUST_OUT:-artifacts/main.wasm}"
FEATURE_ARG=""
if [ -n "$FEATURES" ]; then
	FEATURE_ARG="--features $FEATURES"
fi

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
	echo "==> building $IMAGE (rust + binaryen)"
	docker build -t "$IMAGE" .
fi

mkdir -p artifacts

echo "==> cargo build + wasm-opt"
docker run --rm -v "$PWD":/work -w /work "$IMAGE" bash -c "
set -e
cargo build --release --target wasm32-unknown-unknown $FEATURE_ARG
wasm-opt -Oz --enable-bulk-memory --enable-sign-ext \
  target/wasm32-unknown-unknown/release/${CRATE}.wasm \
  -o $OUT
"

RAW="target/wasm32-unknown-unknown/release/${CRATE}.wasm"
echo
echo "raw      : $(stat -c%s "$RAW") bytes  (NOT deployable)"
echo "artifact : $OUT  $(stat -c%s "$OUT") bytes"
echo "sha256   : $(sha256sum "$OUT" | cut -d' ' -f1)"
echo
echo "Next: verify admission, then deploy."
echo "  ./scripts/guardcheck.sh            # must print ADMITTED"
echo "  ./deploy.sh testnet \"my-contract\"  # costs 10 HBD/TBD on L1"
