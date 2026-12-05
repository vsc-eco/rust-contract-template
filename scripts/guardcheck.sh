#!/usr/bin/env bash
# guardcheck.sh — run the node's consensus wasm admission guard over our
# artifact BEFORE paying the deploy fee.
#
# Why this exists: a module the guard refuses still deploys successfully and
# still charges you 10 HBD. Only its calls fail, and they fail with
# "wasm admission refused: instruction not admitted" in the contract output.
#
# guard.Check lives in go-vsc-node >= 0.19.0 (modules/wasm/guard). Point
# NODE_REPO at a checkout that has it.
set -euo pipefail
cd "$(dirname "$0")/.."

WASM="${1:-$PWD/artifacts/main.wasm}"
NODE_REPO="${NODE_REPO:-$HOME/magi/testnet/go-vsc-node}"
WT="${GUARD_WORKTREE:-/tmp/magi-guard-wt}"

if [[ ! -f "$WASM" ]]; then
	echo "no artifact at $WASM — run ./build.sh first" >&2
	exit 2
fi

if [[ ! -d "$NODE_REPO/.git" ]]; then
	echo "NODE_REPO=$NODE_REPO is not a go-vsc-node checkout" >&2
	exit 2
fi

if [[ ! -d "$WT/modules/wasm/guard" ]]; then
	echo "==> preparing guard worktree at $WT"
	rm -rf "$WT"
	git -C "$NODE_REPO" fetch origin develop
	git -C "$NODE_REPO" worktree add "$WT" origin/develop
fi

mkdir -p "$WT/cmd/guardcheck"
cat > "$WT/cmd/guardcheck/main.go" <<'GO'
package main

import (
	"fmt"
	"os"

	"vsc-node/modules/wasm/guard"
)

func main() {
	b, err := os.ReadFile(os.Args[1])
	if err != nil {
		fmt.Println("read error:", err)
		os.Exit(2)
	}
	fmt.Printf("size: %d bytes\n", len(b))
	if err := guard.Check(b); err != nil {
		fmt.Println("REFUSED:", err)
		os.Exit(1)
	}
	fmt.Println("ADMITTED")
}
GO

export CGO_CFLAGS="${CGO_CFLAGS:--I$HOME/.wasmedge/include}"
export CGO_LDFLAGS="${CGO_LDFLAGS:--L$HOME/.wasmedge/lib -lwasmedge}"
export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:-$HOME/.wasmedge/lib}"

cd "$WT"
go run ./cmd/guardcheck "$WASM"
