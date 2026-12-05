//! The Magi contract SDK for Rust.
//!
//! **Do NOT modify.** This directory is meant to be byte-identical across
//! every Rust contract repo — see `scripts/sync-sdk.sh`. Fix things here and
//! propagate, never hand-edit a downstream copy.
//!
//! Layout mirrors the Go template's `sdk/`:
//!
//! | here | Go template |
//! |---|---|
//! | `stub.rs`    | `sdk_stub.go`    (raw host imports) |
//! | `abi.rs`     | (implicit in TinyGo's `*string`)    |
//! | `mod.rs`     | `sdk.go`         (safe wrappers)    |
//! | `address.rs` | `address.go`                        |
//! | `asset.rs`   | `asset.go`                          |
//! | `crypto.rs`  | `crypto.go`                         |
//! | `env.rs`     | `env.go`                            |
//! | `trycall.rs` | `trycall.go`                        |
//! | `json.rs`    | (replaces tinyjson)                 |
//!
//! Every wrapper here is a thin shim over `stub.rs`. The host returns one
//! string for everything, including numbers and booleans, so parsing happens
//! guest-side.

// The SDK deliberately exposes the WHOLE host surface, so a contract that
// uses three functions still carries bindings for all of them. Unused ones
// are dropped by the linker, not compiled into the artifact.
#![allow(dead_code)]

pub mod abi;
pub mod address;
pub mod asset;
pub mod crypto;
pub mod env;
pub mod json;
pub mod stub;
pub mod trycall;

// Convenience re-exports for contract code. `allow(unused_imports)` because
// the demo contract in src/lib.rs only uses some of them.
#[allow(unused_imports)]
pub use address::{Address, AddressDomain, AddressType};
#[allow(unused_imports)]
pub use asset::Asset;
#[allow(unused_imports)]
pub use env::Env;
#[allow(unused_imports)]
pub use trycall::TryResult;

use abi::{str_in, str_in_opt, str_out};
use alloc::string::{String, ToString};

// ===================================
// Event logs
// ===================================

/// Emit a log line into the contract output.
pub fn log(s: &str) {
    unsafe {
        stub::log(str_out(s));
    }
}

// ===================================
// Abort / Revert
// ===================================

/// Abort execution. Does not return.
///
/// The host reports this as a runtime abort. Prefer [`revert`] when you want
/// to hand a machine-readable error code back to the caller.
pub fn abort(msg: &str) -> ! {
    unsafe {
        // line/column are POINTERS on the Go side; 0 is null, not line 0.
        stub::abort(str_out(msg), str_out("contract.rs"), 0, 0);
        core::arch::wasm32::unreachable()
    }
}

/// Revert the transaction with a contract-chosen error `symbol`, which is
/// passed through to the contract output verbatim. Does not return.
pub fn revert(msg: &str, symbol: &str) -> ! {
    unsafe {
        stub::revert(str_out(msg), str_out(symbol));
        core::arch::wasm32::unreachable()
    }
}

// ===================================
// Persistent state
// ===================================

/// Write a key into persistent contract state.
pub fn state_set_object(key: &str, value: &str) {
    unsafe {
        stub::state_set_object(str_out(key), str_out(value));
    }
}

/// Read a key from persistent contract state.
///
/// An absent key and a stored empty string are indistinguishable — the host
/// returns `""` for both. Same limitation as the Go SDK.
pub fn state_get_object(key: &str) -> String {
    unsafe { String::from(str_in(stub::state_get_object(str_out(key)))) }
}

/// Read a key, distinguishing a null host result from an empty one. In
/// practice the node returns empty rather than null; use
/// [`state_get_object`] unless you have a reason not to.
pub fn state_get_object_opt(key: &str) -> Option<String> {
    unsafe { str_in_opt(stub::state_get_object(str_out(key))).map(String::from) }
}

/// Delete a key from persistent contract state.
pub fn state_rm_object(key: &str) {
    unsafe {
        stub::state_rm_object(str_out(key));
    }
}

/// Store a u64 as decimal text.
///
/// ⚠️ NOT wire-compatible with the Go SDK's `StateSetU64`, which writes a
/// trimmed little-endian byte string. Two contracts sharing a key must agree
/// on one encoding; decimal is the readable choice, the Go one is compact.
/// Use [`state_set_object`] with your own encoding to interoperate.
pub fn state_set_u64(key: &str, value: u64) {
    state_set_object(key, &value.to_string());
}

/// Read a u64 written by [`state_set_u64`], or `default` if absent/unparsable.
pub fn state_get_u64(key: &str, default: u64) -> u64 {
    let s = state_get_object(key);
    if s.is_empty() {
        return default;
    }
    s.trim().parse().unwrap_or(default)
}

// ===================================
// Ephemeral state (dropped at end of block)
// ===================================

pub fn ephem_set_object(key: &str, value: &str) {
    unsafe {
        stub::ephem_set_object(str_out(key), str_out(value));
    }
}

/// Read ephemeral state. Note this takes a contract id, so it can read
/// another contract's per-block scratch space.
pub fn ephem_get_object(contract_id: &str, key: &str) -> String {
    unsafe {
        String::from(str_in(stub::ephem_get_object(
            str_out(contract_id),
            str_out(key),
        )))
    }
}

pub fn ephem_rm_object(key: &str) {
    unsafe {
        stub::ephem_rm_object(str_out(key));
    }
}

// ===================================
// Env
// ===================================

/// Full execution environment, typed. See [`Env`] for the dotted-key warning.
pub fn get_env() -> Env {
    Env::from_raw(get_env_str())
}

/// Full execution environment as raw JSON.
pub fn get_env_str() -> String {
    unsafe { String::from(str_in(stub::get_env(str_out("")))) }
}

/// One env value by its dotted key, e.g. `"contract.id"`.
pub fn get_env_key(key: &str) -> Option<String> {
    unsafe { str_in_opt(stub::get_env_key(str_out(key))).map(String::from) }
}

// ===================================
// System
// ===================================

/// Classify an address ON THE CURRENT NETWORK. Returns e.g. `"user:hive"`,
/// `"user:evm"`, `"user:btc"`, `"contract"`, `"system"` or `"unknown"`.
///
/// Prefer this over [`Address::kind`] whenever mainnet vs testnet matters —
/// the guest cannot tell the two BTC chain ids apart, the host can.
pub fn verify_address(address: &str) -> String {
    unsafe { String::from(str_in(stub::verify_address(str_out(address)))) }
}

/// Escape hatch: invoke any host method by `"namespace.method"` with a single
/// JSON argument object, e.g. `{"arg0":"..."}`. Returns `{"result":"..."}`.
pub fn system_call(name: &str, args: &str) -> Option<String> {
    unsafe { str_in_opt(stub::system_call(str_out(name), str_out(args))).map(String::from) }
}

/// Magi pendulum fee engine for an HBD-paired pool swap. In and out are JSON
/// per the contract integration spec. The host aborts the contract on error,
/// so this only returns on success.
pub fn pendulum_apply_swap_fees(input: &str) -> String {
    unsafe { String::from(str_in(stub::pendulum_apply_swap_fees(str_out(input)))) }
}

// ===================================
// Ledger
// ===================================

/// Balance of `address` in `asset`, in the asset's smallest unit.
pub fn get_balance(address: &str, asset: Asset) -> i64 {
    let raw = unsafe {
        String::from(str_in(stub::get_balance(
            str_out(address),
            str_out(asset.as_str()),
        )))
    };
    match raw.trim().parse::<i64>() {
        Ok(v) => v,
        // A non-numeric balance means the host contract changed under us;
        // fail loudly rather than treating it as zero.
        Err(_) => abort("get_balance: host returned a non-numeric balance"),
    }
}

/// Pull assets from the caller into this contract, up to the limit the caller
/// granted via `intents`. Needs active authority for Hive accounts.
pub fn hive_draw(amount: i64, asset: Asset) {
    unsafe {
        stub::hive_draw(str_out(&amount.to_string()), str_out(asset.as_str()));
    }
}

/// Send assets from this contract to another Magi account.
pub fn hive_transfer(to: &str, amount: i64, asset: Asset) {
    unsafe {
        stub::hive_transfer(
            str_out(to),
            str_out(&amount.to_string()),
            str_out(asset.as_str()),
        );
    }
}

/// Unmap assets from this contract out to a Hive L1 account.
pub fn hive_withdraw(to: &str, amount: i64, asset: Asset) {
    unsafe {
        stub::hive_withdraw(
            str_out(to),
            str_out(&amount.to_string()),
            str_out(asset.as_str()),
        );
    }
}

// ===================================
// Inter-contract
// ===================================

/// Read a key out of ANOTHER contract's state.
pub fn contract_state_get(contract_id: &str, key: &str) -> Option<String> {
    unsafe { str_in_opt(stub::contract_read(str_out(contract_id), str_out(key))).map(String::from) }
}

/// Call another contract. `options` is a JSON object — pass `""` for none.
///
/// If the callee reverts, THIS contract traps too. Use
/// [`try_contract_call`] when you want to handle the failure.
pub fn contract_call(
    contract_id: &str,
    method: &str,
    payload: &str,
    options: &str,
) -> Option<String> {
    unsafe {
        str_in_opt(stub::contract_call(
            str_out(contract_id),
            str_out(method),
            str_out(payload),
            str_out(options),
        ))
        .map(String::from)
    }
}

/// Call another contract on behalf of `as_addr`.
///
/// Not present in the Go template's SDK as of 2026-12-05.
pub fn contract_call_as(
    contract_id: &str,
    method: &str,
    payload: &str,
    options: &str,
    as_addr: &str,
) -> Option<String> {
    unsafe {
        str_in_opt(stub::contract_call_as(
            str_out(contract_id),
            str_out(method),
            str_out(payload),
            str_out(options),
            str_out(as_addr),
        ))
        .map(String::from)
    }
}

/// Call another contract in try/catch mode: a reverting callee yields
/// `TryResult { ok: false, .. }` instead of trapping us, and every state and
/// ledger write it made is rolled back to a savepoint.
///
/// RC and gas are charged either way — the callee really ran, so this is
/// never a free probe. Requires chain consensus version >= 0.2.0; below that
/// the `try` flag is ignored and a revert traps the caller.
pub fn try_contract_call(contract_id: &str, method: &str, payload: &str) -> TryResult {
    match contract_call(contract_id, method, payload, "{\"try\":true}") {
        Some(raw) => TryResult::parse(&raw),
        None => TryResult::default(),
    }
}

// ===================================
// TSS
// ===================================

/// Create a TSS key with the maximum 365-epoch lifespan.
///
/// Deprecated by the node in favour of [`tss_create_key_for_epochs`].
pub fn tss_create_key(key_id: &str, algo: &str) -> String {
    require_algo(algo);
    unsafe { String::from(str_in(stub::tss_create_key(str_out(key_id), str_out(algo)))) }
}

/// Create a TSS key that expires after `epochs`.
pub fn tss_create_key_for_epochs(key_id: &str, algo: &str, epochs: u64) -> String {
    require_algo(algo);
    unsafe {
        String::from(str_in(stub::tss_v2_create_key(
            str_out(key_id),
            str_out(algo),
            str_out(&epochs.to_string()),
        )))
    }
}

/// Extend an active or deprecated key's expiry. Returns `"renewed"`.
pub fn tss_renew_key(key_id: &str, additional_epochs: u64) -> String {
    unsafe {
        String::from(str_in(stub::tss_v2_renew_key(
            str_out(key_id),
            str_out(&additional_epochs.to_string()),
        )))
    }
}

/// Key details as `status,pubkey,algo`.
pub fn tss_get_key(key_id: &str) -> String {
    unsafe { String::from(str_in(stub::tss_get_key(str_out(key_id)))) }
}

/// Ask the committee to sign a digest with a key this contract owns.
pub fn tss_sign_key(key_id: &str, bytes: &[u8]) -> String {
    let hex = crypto::to_hex(bytes);
    unsafe { String::from(str_in(stub::tss_sign_key(str_out(key_id), str_out(&hex)))) }
}

fn require_algo(algo: &str) {
    if algo != "ecdsa" && algo != "eddsa" {
        abort("algo must be ecdsa or eddsa");
    }
}
