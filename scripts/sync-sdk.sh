#!/usr/bin/env bash
# sync-sdk.sh — copy this repo's src/sdk/ into a downstream Rust contract
# repo, verbatim.
#
# rust-contract-template is the PRIMARY copy of the Rust contract SDK, exactly
# as go-contract-template is for Go. Every Rust contract repo carries a
# byte-identical src/sdk/ directory, so a host function added here reaches all
# of them by running this script — never by hand-editing a downstream copy.
#
# That works because src/sdk/ imports from its own crate only `crate::runtime`
# (for the bump allocator). Keep it that way: no contract-specific types in
# the SDK.
#
# Usage:
#   scripts/sync-sdk.sh /path/to/my-contract          # copy, then verify
#   scripts/sync-sdk.sh --check /path/to/my-contract  # verify only (CI)
set -euo pipefail

CHECK_ONLY=0
if [[ "${1:-}" == "--check" ]]; then
	CHECK_ONLY=1
	shift
fi

TARGET="${1:-}"
if [[ -z "$TARGET" ]]; then
	echo "usage: $0 [--check] <path-to-contract-repo>" >&2
	exit 2
fi

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/src/sdk"
DST="$TARGET/src/sdk"

if [[ ! -d "$DST" ]]; then
	echo "error: $DST does not exist (is $TARGET a Rust contract repo?)" >&2
	exit 2
fi

if [[ "$CHECK_ONLY" -eq 0 ]]; then
	rm -f "$DST"/*.rs
	cp "$SRC"/*.rs "$DST"/
fi

if diff -r "$SRC" "$DST" >/dev/null; then
	echo "OK: $DST is identical to the template src/sdk/"
else
	echo "DRIFT: $DST differs from the template src/sdk/" >&2
	diff -r "$SRC" "$DST" >&2 || true
	exit 1
fi

if [[ "$CHECK_ONLY" -eq 0 ]]; then
	cat <<'NOTE'

Next steps in the target repo:
  1. ./build.sh                 (cargo + the MANDATORY wasm-opt pass)
  2. ./scripts/guardcheck.sh    (must print ADMITTED)
  3. cd test && go test ./...

If the target's contract calls a host function its node does not provide, the
module will FAIL TO INSTANTIATE rather than return an error — every call
breaks, including unrelated ones. Check the node's `contract-deployer -h`,
which prints the live SdkNamespaces list.
NOTE
fi
