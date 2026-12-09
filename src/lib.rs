//! Example Magi contract in Rust.
//!
//! THIS IS WHERE YOUR CONTRACT CODE GOES. Everything under `src/sdk/` and
//! `src/runtime.rs` is infrastructure — leave it alone.
//!
//! Build (see also `./build.sh`, which is the supported path):
//!   cargo build --release --target wasm32-unknown-unknown
//!   wasm-opt -Oz --enable-bulk-memory --enable-sign-ext \
//!     target/wasm32-unknown-unknown/release/rust_contract_template.wasm \
//!     -o artifacts/main.wasm
//!
//! ⚠️ The `wasm-opt` step is NOT optional. Raw wasm-ld output is refused by
//! the node's consensus admission guard. See the readme.
//!
//! Caveats, the Rust analogues of the Go template's:
//!   * `#![no_std]` — no std, no threads, no filesystem, no network. `alloc`
//!     (String, Vec, format!) works and runs on the leaking bump allocator.
//!   * panics trap; there is no unwinding and nothing to catch them.
//!   * an entrypoint must be `#[no_mangle] pub extern "C" fn name(i32) -> i32`.
//!     Rust does not have Go's `//go:wasmexport`, so `#[no_mangle]` plus
//!     `extern "C"` IS the export.
//!   * entrypoint names must avoid the node's denylist
//!     (`runtime_ipc/forbidden_entrypoint.go`): no `__`, `runtime.` or
//!     `syscall.` prefix, and not one of alloc/free/malloc/realloc/_start/
//!     _initialize.

#![no_std]

extern crate alloc;

mod runtime;
mod sdk;

use alloc::format;
use alloc::string::String;

#[global_allocator]
static ALLOC: runtime::LeakingBump = runtime::LeakingBump;

/// Contracts are built with `panic = "abort"`; trap like TinyGo's
/// `-panic=trap` so the host reports a runtime abort.
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

/// Strip one layer of surrounding JSON double quotes.
///
/// ⚠️ Worth understanding before you copy it: the PRODUCTION path
/// json-unquotes a string payload before execution
/// (`state-processing/transactions.go`: `json.Unmarshal(t.Payload, &payload)`)
/// but the `ContractTest` harness passes the raw bytes straight through
/// (`lib/test_utils/contract_test_utils.go:305`). A contract that must behave
/// the same in tests and on chain cannot assume either, so normalise.
fn unquote(s: &str) -> &str {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        &t[1..t.len() - 1]
    } else {
        t
    }
}

/// Echo the payload back and log it — the minimum proof that the string ABI
/// works in both directions.
#[no_mangle]
pub extern "C" fn entrypoint(arg: i32) -> i32 {
    let payload = unquote(unsafe { sdk::abi::str_in(arg) });
    sdk::log(&format!("rust entrypoint got: {}", payload));
    unsafe { sdk::abi::str_out(payload) }
}

/// Exercise the host functions that prove this is really talking to the node
/// and not a stub. The Rust counterpart of the Go template's `sdkprobe`.
///
/// A template demo, not a required entrypoint — delete it in a real contract.
#[no_mangle]
pub extern "C" fn sdkprobe(_arg: i32) -> i32 {
    // crypto.keccak256 — known-answer test.
    // keccak256("abc") = 4e03657aea45a94fc7d47ba826c8d667c0d1e6e33a64a036ec44f58fa12d6c45
    let hash = sdk::crypto::keccak256_hex("616263");

    // system.verify_address — host-side classification
    let kind = sdk::verify_address("hive:someone");

    // db round trip through the u64 helpers
    sdk::state_set_u64("probe:counter", 4096);
    let counter = sdk::state_get_u64("probe:counter", 0);

    // ephem_db — per-block scratch, dropped at the end of the block
    let env = sdk::get_env();
    sdk::ephem_set_object("probe:ephem", "ok");
    let ephem = sdk::ephem_get_object(&env.contract_id(), "probe:ephem");

    // system.get_env — note the DOTTED keys
    let env_ok = !env.contract_id().is_empty() && env.block_height() > 0;

    let out = format!(
        "{}|{}|{}|{}|env_ok={}",
        hash, kind, counter, ephem, env_ok
    );
    sdk::log(&out);
    unsafe { sdk::abi::str_out(&out) }
}

/// Persistent counter: proves state survives across calls, and shows a
/// checked_add guarding a revert with a contract-chosen error symbol.
#[no_mangle]
pub extern "C" fn bump_counter(arg: i32) -> i32 {
    let payload = unquote(unsafe { sdk::abi::str_in(arg) });
    let by: u64 = payload.parse().unwrap_or(1);

    let cur = sdk::state_get_u64("counter", 0);
    let next = match cur.checked_add(by) {
        Some(v) => v,
        None => sdk::revert("counter overflow", "contract_error"),
    };

    sdk::state_set_u64("counter", next);
    sdk::log(&format!("counter {} -> {}", cur, next));
    unsafe { sdk::abi::str_out(&format!("{}", next)) }
}

/// Read the counter without writing, so a caller can verify persistence.
#[no_mangle]
pub extern "C" fn read_counter(_arg: i32) -> i32 {
    let v = sdk::state_get_u64("counter", 0);
    unsafe { sdk::abi::str_out(&format!("{}", v)) }
}

/// Prove the abort path reaches the host and is reported as a runtime abort.
#[no_mangle]
pub extern "C" fn abort_me(arg: i32) -> i32 {
    sdk::abort(unquote(unsafe { sdk::abi::str_in(arg) }))
}

/// Demonstrate the ONLY safe way to authorize a state change: return the
/// caller when the call carries that caller's active authority, and abort when
/// it was signed with a posting key only.
///
/// `msg.caller` on its own is not an authorization — the node fills it in from
/// `required_posting_auths` when no active auth is present, so a dApp holding a
/// user's posting key would otherwise pass. See `sdk/env.rs`.
///
/// A template demo — in a real contract, call `require_active_caller()` at the
/// top of every entrypoint that writes state or moves value.
#[no_mangle]
pub extern "C" fn authprobe(_arg: i32) -> i32 {
    let caller = sdk::get_env().require_active_caller();
    unsafe { sdk::abi::str_out(&caller) }
}

/// Prove the revert path reaches the host with a contract error symbol.
#[no_mangle]
pub extern "C" fn revert_me(arg: i32) -> i32 {
    let msg = unquote(unsafe { sdk::abi::str_in(arg) });
    sdk::revert(msg, "contract_error")
}

/// Show the typed env accessors. Handy when wiring up a new contract.
#[no_mangle]
pub extern "C" fn whoami(_arg: i32) -> i32 {
    let env = sdk::get_env();
    let out: String = format!(
        "contract={} owner={} caller={} sender={} height={} tx={}",
        env.contract_id(),
        env.contract_owner(),
        env.caller(),
        env.sender(),
        env.block_height(),
        env.tx_id(),
    );
    unsafe { sdk::abi::str_out(&out) }
}
