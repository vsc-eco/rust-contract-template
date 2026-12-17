# Magi Rust Contracts Template

A Magi smart contract written in **Rust**, running on the node's existing
`go` runtime with **zero node changes**.

Contracts are WASM, and the `runtime` field in a contract's creation
transaction (`assembly-script` or `go`,
`modules/wasm/runtime/runtime.go:20-21`) selects a **host ABI**, not a source
language. Reproduce the `go` ABI and the node cannot tell what compiler
produced the module. This repo does that in Rust.

Proven on testnet 2026-12-05 — contract
[`vsc1BbP3nxvwXRpuWdMX5MyidfqsBTv1xRwDmM`](https://magi-test.techcoderx.com)
executes `entrypoint`, `sdkprobe` and a persistent counter, with `runtime: go`
recorded on chain.

| | TinyGo template | this repo |
|---|---|---|
| artifact | 90,435 bytes | **12,197 bytes** |
| toolchain | tinygo 0.39 (needs go <= 1.25) | rustc stable + binaryen |
| host surface | 27 of 30 host fns | **30 of 30** |

### Structure

```
./rust-contract-template
├── artifacts/
│   └── main.wasm          // the DEPLOYABLE artifact (wasm-opt'd)
├── build.sh               // cargo + the mandatory wasm-opt pass
├── deploy.sh              // guardcheck, then contract-deployer
├── examples/
│   └── token/             // port of the Go template's token example
├── scripts/
│   ├── guardcheck.sh      // run the consensus admission guard locally
│   └── sync-sdk.sh        // copy src/sdk/ into a downstream contract repo
├── src/
│   ├── lib.rs             // THIS IS WHERE YOUR CONTRACT CODE GOES
│   ├── runtime.rs         // leaking bump allocator. Do NOT modify
│   └── sdk/               // SDK implementation. Do NOT modify
│       ├── abi.rs         //   Go string-header marshalling
│       ├── address.rs     //   address domains and types
│       ├── asset.rs       //   hive / hbd / hbd_savings
│       ├── crypto.rs      //   keccak, ecrecover, rlp, sp1, bls
│       ├── env.rs         //   execution env (DOTTED keys)
│       ├── json.rs        //   tiny JSON reader (replaces tinyjson)
│       ├── mod.rs         //   safe wrappers
│       ├── stub.rs        //   raw host imports
│       └── trycall.rs     //   try/catch inter-contract calls
└── test/                  // Go test harness, runs the real node runtime
```

## Quick start

```sh
./build.sh                 # docker: cargo build + wasm-opt
./scripts/guardcheck.sh    # must print ADMITTED
cd test && go test ./...   # 8 tests against the real WasmEdge runtime
```

Then see [Deployment](#deployment).

## 🚨 wasm-opt is mandatory

`./build.sh` runs `wasm-opt` for you. If you build by hand, you must too.

The node runs a **consensus 0.19.0** admission check
(`modules/wasm/guard/guard.go`, row 5c, NATIVE-P2P-KEYSHARE-REACH-1) in pure
Go before WasmEdge ever sees a module — contract code is attacker-chosen, and
WasmEdge 0.13.4 (C++) runs inside the process that holds the TSS key shares
and the BLS key.

**Raw `cargo build` output is refused.** The contract still *deploys*, and the
fee is still charged; every call then fails with:

```
wasm admission refused: instruction not admitted      RcUsed:100
```

### Why

`wasm-ld` encodes `call_indirect`'s table index as a **5-byte padded LEB128**
of zero — `80 80 80 80 00` — because the table reference is a relocation
(`R_WASM_TABLE_NUMBER_LEB`) that never gets compacted. The guard reads that
immediate with a single `byte1()` and demands exactly `0x00`
(`guard.go:552-556`):

```go
case op == 0x11: // call_indirect typeidx table
    r.u32()
    if r.byte1() != 0x00 {
        return ReasonInstruction
    }
```

A padded LEB is **spec-legal**. WasmEdge accepts it, and the guard's *own*
wazero validation pass accepts it — only the hand-written structural pass
rejects it. TinyGo and AssemblyScript emit the canonical single `0x00`, which
is why nobody hit this: the guard admits "only what Magi's compilers emit",
and LLVM is not one of them.

This affects **every LLVM-based language** — Rust, C, C++, Zig. This contract
had 14 such sites; with them tolerated the module was otherwise *fully*
admitted, so this one encoding detail is the whole barrier.

`wasm-opt` re-encodes every LEB canonically, and shrinks the artifact on the
way (14,518 → 12,197 bytes).

### Fixing it node-side

If Magi wants LLVM languages first-class, read the value instead of the byte:

```go
case op == 0x11:
    r.u32()
    if r.u32() != 0 { return ReasonInstruction }   // was: r.byte1() != 0x00
```

The same single-byte assumption sits at `guard.go:560-563`
(`memory.size`/`memory.grow`) and in the `0xfc` subops for `memory.init`,
`memory.copy` and `memory.fill`. Any change there is a **consensus change**
and needs a new consensus line — the guard's own doc comment says so.

## How the ABI is satisfied

Four obligations. Only the last two are language-specific, which is why no
node change is needed.

| # | Obligation | Where the node requires it | Here |
|---|---|---|---|
| 1 | Import from module `sdk`, names `"namespace.method"`; every param and result is `i32` | `sdk/types/sdk_types.go:98` maps every Go type to `ValType_I32` unconditionally | `src/sdk/stub.rs` |
| 2 | Entrypoints of shape `fn(i32) -> i32`; export `memory` | `runtime_ipc/wasm.go:625` | `#[no_mangle] pub extern "C"` + `crate-type = ["cdylib"]` |
| 3 | Export `alloc(i32) -> i32`, which the **host** calls inside the guest | `runtime_ipc/wasm.go:202-210` | `src/runtime.rs` |
| 4 | Strings are a pointer to an 8-byte LE `{ptr,len}` header, UTF-8 | `goAllocString` / `goReadString` | `src/sdk/abi.rs` |

Two things worth internalising:

**The allocator must never free.** The host calls `alloc` *inside* the guest to
make room for arguments, keeps the pointer, and writes through it. Anything
crossing the boundary must stay valid and unmoved for the rest of the call.
`src/runtime.rs` is a bump allocator wired up as Rust's `#[global_allocator]`
— the direct analogue of TinyGo's `-gc=custom` leaking collector. A contract
call is short-lived and gas-metered, so never freeing is both correct and
cheaper than bookkeeping.

**This is the Go string ABI, not AssemblyScript's.** AssemblyScript uses
`__new` with UTF-16 and an object header (`wasm.go:99`). The two are not
interchangeable, which is why this repo only works with `runtime: "go"`.

## Writing a contract

Everything you write goes in `src/lib.rs`. An entrypoint is:

```rust
#[no_mangle]
pub extern "C" fn my_action(arg: i32) -> i32 {
    let payload = unsafe { sdk::abi::str_in(arg) };
    sdk::log(payload);
    unsafe { sdk::abi::str_out("done") }
}
```

Rust has no equivalent of `//go:wasmexport`: `#[no_mangle]` plus `extern "C"`
**is** the export.

Constraints, the Rust analogues of the Go template's:

* `#![no_std]`. No threads, no filesystem, no network. `alloc` (`String`,
  `Vec`, `format!`) works, on the leaking allocator.
* panics trap. There is no unwinding and nothing to catch them.
* entrypoint names must avoid the node's denylist
  (`runtime_ipc/forbidden_entrypoint.go`): no `__`, `runtime.` or `syscall.`
  prefix, and not one of `alloc`/`free`/`malloc`/`realloc`/`_start`/
  `_initialize`. `alloc` is exported for the host and is **refused** as a user
  action — `test/contract_test.go:TestAllocIsReserved` pins that.

### Gotchas that cost real time

**🚨 `msg.caller` is not an authorization.** It says *who* is calling, never
*with which key*. Since go-vsc-node `f351a775` (2025-10-08) the node fills the
caller in from `required_posting_auths` when there is no active auth, so a
transaction signed with only a **posting** key — the low-value key users hand to
every dApp and bot — arrives with a perfectly valid `caller()`. Every other VSC
transaction type (transfer, withdraw, stake) still enforces active authority in
the node; for contract calls that enforcement is **your contract's job**:

```rust
#[no_mangle]
pub extern "C" fn transfer(arg: i32) -> i32 {
    let caller = sdk::get_env().require_active_caller();  // aborts on posting-only
    ...
}
```

| method on `Env` | behaviour |
| --- | --- |
| `require_active_caller() -> String` | the caller, or abort. The right default for anything that writes state. |
| `active_caller() -> Option<String>` | `None` instead of aborting. |
| `caller_is_active() -> bool` | branch on it, or abort with your own message. |

A `contract:` caller always passes: it holds no Hive keys of its own, and the
authority of the user who began the chain was already checked by the contract
doing the calling. Read-only entrypoints may use `caller()` freely.
`test/active_caller_test.go` proves both directions against the pinned node.

**Env keys are dotted.** `contract.id`, `block.height`, `tx.id` — not
`contract_id` (`execution-context/execution-context.go:331-360`). Getting it
wrong yields an empty string, not an error. Use the typed accessors on
[`sdk::Env`].

**Payload quoting differs between tests and production.** The production path
json-unquotes a string payload (`state-processing/transactions.go`) but the
`ContractTest` harness passes raw bytes
(`lib/test_utils/contract_test_utils.go:305`). A contract that must behave the
same in both cannot assume either — see `unquote()` in `src/lib.rs`.

**`state_set_u64` is not wire-compatible with the Go SDK's.** This repo writes
decimal text; the Go SDK writes a trimmed little-endian byte string. Two
contracts sharing a key must agree on one.

**A missing import breaks everything.** If the SDK binds a host function the
target node does not export, the module fails to **instantiate** — every call
fails, including unrelated ones. The node's `contract-deployer -h` prints the
live `SdkNamespaces` list.

## The SDK lives here

This repo holds the **primary** copy of the Rust contract SDK, exactly as
`go-contract-template` does for Go. Downstream Rust contract repos carry a
byte-identical `src/sdk/`:

```sh
scripts/sync-sdk.sh /path/to/my-contract           # copy + verify
scripts/sync-sdk.sh --check /path/to/my-contract   # verify only (CI)
```

That works because `src/sdk/` imports only `crate::runtime` from its own
crate. Keep it that way: no contract-specific types in the SDK.

`src/sdk/stub.rs` mirrors `SdkNamespaces` from the node's
`modules/wasm/sdk/sdk.go`. It covers all 30, including three the Go
template's `sdk_stub.go` is missing as of 2026-12-05: `contracts.call_as`,
`crypto.bls_verify`, `crypto.bls_verify_aggregate`.

⚠️ `stub.rs` is hand-written, and that is how the AssemblyScript SDK rotted.
Generating it from `SdkNamespaces` is the right long-term fix.

### No dependencies, on purpose

The crate has zero dependencies. `src/sdk/json.rs` is a ~200-line top-level
JSON field reader standing in for tinyjson, because serde would cost more wasm
than everything else here combined — and artifact size is much of the reason
to use Rust at all. Its limits are documented in the file. If you need real
JSON, add serde and accept the size, but prefer a compact payload format.

## Testing

`test/` is a separate Go module, because the harness runs the **real node**
(WasmEdge via cgo). It is the same `test_utils.ContractTest` the Go template
uses, so a passing test means the module instantiated and the host functions
answered.

```sh
export CGO_CFLAGS="-I$HOME/.wasmedge/include"
export CGO_LDFLAGS="-L$HOME/.wasmedge/lib -lwasmedge"
export LD_LIBRARY_PATH="$HOME/.wasmedge/lib"
cd test && go test ./... -v
```

The `replace vsc-node` pin in `test/go.mod` decides which host functions the
tests can exercise. Bump it when the SDK gains a binding.

⚠️ **The tests do not run the admission guard.** A module they pass can still
be refused on chain. Always run `./scripts/guardcheck.sh` as well — that is
exactly how the first testnet deploy of this contract got a dead contract and
a spent fee.

## Deployment

### 0. Prerequisites

```sh
# the deployer binary, from a go-vsc-node checkout
cd $NODE_REPO && go build -o /tmp/contract-deployer ./cmd/contract-deployer

# a data-dir holding the deploying account's ACTIVE key
mkdir -p ~/magi-deploy/config
cat > ~/magi-deploy/config/identityConfig.json <<'JSON'
{ "HiveUsername": "youraccount", "HiveActiveKey": "5...WIF" }
JSON
cat > ~/magi-deploy/config/hiveConfig.json <<'JSON'
{ "HiveURIs": ["https://testnet.techcoderx.com"] }
JSON
chmod 600 ~/magi-deploy/config/*.json
```

The deployer reads the WIF from that file rather than argv, so it never
appears in a process list or your shell history.

### 1. Fund the deployer — on L1, which is the part that trips people

The fee is **10 HBD** (10 TBD on testnet) and it is charged on **L1**, as a
liquid balance of the Hive account. An L2 Magi ledger balance does **not**
pay it.

```sh
# L1 balance (testnet)
curl -s https://testnet.techcoderx.com -H 'content-type: application/json' \
  --data-binary '{"jsonrpc":"2.0","method":"condenser_api.get_accounts",
                  "params":[["youraccount"]],"id":1}' \
  | python3 -c 'import sys,json; print(json.load(sys.stdin)["result"][0]["hbd_balance"])'
```

Short on L1 but holding HBD on L2? Withdraw it. `vsc.withdraw` lets `to`
differ from `from` (only `from` must be in `required_auths`,
`transactions.go:448-455`), so one op can move another account's L2 balance
straight onto the deployer's L1 account:

```sh
vsc-cj -data-dir ~/magi-deploy -id vsc.withdraw \
  -payload '{"from":"hive:funder","to":"hive:youraccount",
             "amount":"50.000","asset":"hbd"}'
```

Testnet L1 is the Hive **testnet** at `https://testnet.techcoderx.com`
(address prefix `STM`, not `TST`); the assets are TBD and TESTS.

### 2. Build, verify, deploy

```sh
./build.sh
./scripts/guardcheck.sh                 # MUST print ADMITTED
./deploy.sh testnet "my-contract" "what it does"
```

`deploy.sh` re-runs the guard check and refuses to spend the fee on a module
that would be rejected.

On success it prints the contract id and the L1 tx id:

```
tx id: 7028d5b510beb4f140f6f1e301420ce5efa2136e
contract id: vsc1BbP3nxvwXRpuWdMX5MyidfqsBTv1xRwDmM
```

### 3. Confirm creation

Creation is asynchronous — the L1 op has to be streamed and anchored (roughly
30 L1 blocks, ~90 s).

```sh
curl -s https://magi-test.techcoderx.com/api/v1/graphql \
  -H 'content-type: application/json' \
  --data-binary '{"query":"{ findContract(id: \"vsc1B...\")
                             { id name code creation_height } }"}'
```

🚨 **If the fee was missing, there is no error anywhere.** The dispatcher
checks it and does a bare `continue` (`state_engine.go:714-722`), so the
transaction is dropped **silently** — no error, no log line, no contract. A
confirmed L1 custom_json with no contract behind it almost always means the
fee op was absent or malformed. `hasFeePaymentOp` (`utils.go:95-127`) requires
it at **op index 1**, type `transfer`, nai `@@000000013`, amount >= the fee,
and `to` == the gateway wallet. On a failed creation the fee is refunded to
your **L2** balance (`state_engine.go:739-749`).

### 4. Call it

```sh
vsc-call -data-dir ~/magi-deploy \
  -contractId vsc1B... -action entrypoint \
  -payload '"hello"' -rc-limit 20000
```

### RC gotchas — these cost three failed call batches on the first deploy

1. **`getAccountRC.amount` is AVAILABLE RC, not used RC.** A reading of
   `{amount: 76, max_rcs: 30086}` means 76 left, nearly dry. A call needs
   **>= 100 available** or it fails before your contract runs
   (`transactions.go:105-109`).

2. **RC comes from the L2 ledger HBD balance; the fee is paid on L1.** These
   pull in opposite directions: withdrawing L2 → L1 to afford the fee drains
   the RC you need to then call the contract. Topping up the account's **L1**
   does not restore RC.

3. **`gas = min(availableRC, rc_limit)`** (`transactions.go:111`). Too low an
   `rc_limit` gives `cost limit exceeded`, and the failed attempt still burns
   the RC. 2000 is not enough for these entrypoints; 20000 is comfortable
   (actual use: 100–203).

4. **A withdrawal in flight appears to reserve the balance** — RC read exactly
   `0` while one was pending, and recovered once it settled.

Simplest fix when the deploying account is dry: **call from a different
account that has L2 HBD.** The RC payer is the *caller*, not the contract
owner.

### Updating a contract

`./deploy.sh` always creates a new contract. To replace the code of an
existing one, pass `-contractId` to `contract-deployer` directly. An update
also costs the fee, and on mainnet code updates sit behind a **48 h
timelock**.
