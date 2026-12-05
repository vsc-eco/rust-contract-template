#!/usr/bin/env bash
# deploy.sh — deploy artifacts/main.wasm to Magi.
#
#   ./deploy.sh testnet "my-contract" "what it does"
#   ./deploy.sh mainnet "my-contract" "what it does"
#
# Requires the contract-deployer binary from go-vsc-node:
#   cd $NODE_REPO && go build -o /tmp/contract-deployer ./cmd/contract-deployer
#
# and a data-dir holding the deploying account's ACTIVE key:
#   $DATA_DIR/config/identityConfig.json  {"HiveUsername":..,"HiveActiveKey":..}
#   $DATA_DIR/config/hiveConfig.json      {"HiveURIs":["https://..."]}
#
# COSTS 10 HBD (10 TBD on testnet), charged on **L1**, and the deployer must
# hold it as a liquid L1 balance. The fee is consensus-enforced in the
# dispatcher (state_engine.go) which does a bare `continue` when it is
# missing — a fee-less deploy is dropped SILENTLY, with no error and no log.
set -euo pipefail
cd "$(dirname "$0")"

NETWORK="${1:-testnet}"
NAME="${2:-}"
DESCRIPTION="${3:-Rust contract on the Magi go runtime}"

if [[ -z "$NAME" ]]; then
	echo "usage: $0 <testnet|mainnet> <name> [description]" >&2
	exit 2
fi

DEPLOYER="${CONTRACT_DEPLOYER:-/tmp/contract-deployer}"
DATA_DIR="${DATA_DIR:-$HOME/magi/testnet/go-vsc-node/deployer-data}"

case "$NETWORK" in
	testnet) GQL="${GQL_URL:-https://magi-test.techcoderx.com/api/v1/graphql}" ;;
	mainnet) GQL="${GQL_URL:-https://api.okinoko.io/api/v1/graphql}" ;;
	*) echo "network must be testnet or mainnet" >&2; exit 2 ;;
esac

if [[ ! -x "$DEPLOYER" ]]; then
	echo "no contract-deployer at $DEPLOYER" >&2
	echo "build it: cd \$NODE_REPO && go build -o $DEPLOYER ./cmd/contract-deployer" >&2
	exit 2
fi

if [[ ! -f artifacts/main.wasm ]]; then
	echo "no artifacts/main.wasm — run ./build.sh" >&2
	exit 2
fi

echo "==> verifying admission before paying the fee"
if ! ./scripts/guardcheck.sh; then
	echo >&2
	echo "REFUSED — do NOT deploy this; you would pay the fee for a contract" >&2
	echo "whose every call fails. Run ./build.sh (it applies wasm-opt)." >&2
	exit 1
fi

echo
echo "==> deploying to $NETWORK"
echo "    name   : $NAME"
echo "    wasm   : $(stat -c%s artifacts/main.wasm) bytes"
echo "    sha256 : $(sha256sum artifacts/main.wasm | cut -d' ' -f1)"
echo "    fee    : 10 HBD/TBD, charged on L1"
echo

export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:-$HOME/.wasmedge/lib}"
"$DEPLOYER" \
	-network "$NETWORK" \
	-wasmPath "$PWD/artifacts/main.wasm" \
	-name "$NAME" \
	-description "$DESCRIPTION" \
	-gqlUrl "$GQL" \
	-data-dir "$DATA_DIR"
