//! Example token contract — the Rust port of the Go template's
//! `examples/token/main.go`.
//!
//! To run it: copy this over `src/lib.rs`, then `./build.sh`.
//!
//! Cargo builds ONE cdylib per crate, so unlike Go there is no `./examples`
//! target that produces a second wasm. One contract, one crate.
//!
//! Differences from the Go version worth noting:
//!   * `safe_add`/`safe_sub` use `checked_add`/`checked_sub` instead of
//!     detecting wrap after the fact. The crate also sets
//!     `overflow-checks = true`, so a plain `a + b` would already trap in
//!     release — but trapping gives the caller nothing, so we abort with a
//!     message.
//!   * balances are stored as decimal text, same key layout
//!     (`accs/<addr>/bal`), so the two implementations are state-compatible.

#![no_std]

extern crate alloc;

mod runtime;
mod sdk;

use alloc::format;
use alloc::string::{String, ToString};

#[global_allocator]
static ALLOC: runtime::LeakingBump = runtime::LeakingBump;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const MAX_SUPPLY: u64 = 1_000_000;
const PRECISION: u32 = 3;
const SYMBOL: &str = "TOKEN";
const CREATOR: &str = "hive:vaultec.vsc";

fn arg(a: i32) -> &'static str {
    let s = unsafe { sdk::abi::str_in(a) }.trim();
    // See the note on unquote() in src/lib.rs: the test harness and the
    // production path disagree about quoting.
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn is_init() -> bool {
    !sdk::state_get_object("isInit").is_empty()
}

fn assert_init() {
    if !is_init() {
        sdk::abort("Token not initialized");
    }
}

/// Returns (owner, caller_is_owner).
fn get_owner() -> (String, bool) {
    let owner = sdk::state_get_object("owner");
    let caller = sdk::get_env().caller();
    let is_owner = !owner.is_empty() && owner == caller;
    (owner, is_owner)
}

fn safe_add(a: u64, b: u64) -> u64 {
    match a.checked_add(b) {
        Some(v) => v,
        None => sdk::abort("safeAdd overflow"),
    }
}

fn safe_sub(a: u64, b: u64) -> u64 {
    match a.checked_sub(b) {
        Some(v) => v,
        None => sdk::abort("safeSub overflow"),
    }
}

fn bal_key(account: &str) -> String {
    format!("accs/{}/bal", account)
}

fn get_balance_of(account: &str) -> u64 {
    let v = sdk::state_get_object(&bal_key(account));
    if v.is_empty() {
        0
    } else {
        v.trim().parse().unwrap_or(0)
    }
}

fn inc_balance(account: &str, amount: u64) {
    let next = safe_add(get_balance_of(account), amount);
    sdk::state_set_object(&bal_key(account), &next.to_string());
}

fn dec_balance(account: &str, amount: u64) {
    let cur = get_balance_of(account);
    if cur < amount {
        sdk::abort("Insufficient balance");
    }
    let next = safe_sub(cur, amount);
    sdk::state_set_object(&bal_key(account), &next.to_string());
}

fn supply() -> u64 {
    let s = sdk::state_get_object("supply");
    if s.is_empty() {
        0
    } else {
        s.trim().parse().unwrap_or(0)
    }
}

/// Initialize the token. Must be called by CREATOR.
#[no_mangle]
pub extern "C" fn init(_a: i32) -> i32 {
    if is_init() {
        sdk::abort("Already initialized");
    }
    if sdk::get_env().caller() != CREATOR {
        sdk::abort("Caller must be creator to initialize");
    }
    sdk::state_set_object("isInit", "1");
    sdk::state_set_object("supply", "0");
    sdk::state_set_object("owner", CREATOR);
    sdk::log(&format!("{} initialized, precision {}", SYMBOL, PRECISION));
    0
}

/// Mint new tokens to the owner. Caller must be the owner.
#[no_mangle]
pub extern "C" fn mint(a: i32) -> i32 {
    let (owner, is_owner) = get_owner();
    if !is_init() || !is_owner {
        sdk::abort("Must be owner");
    }
    let to_mint: u64 = match arg(a).parse() {
        Ok(v) => v,
        Err(_) => sdk::abort("Invalid amount"),
    };
    let new_supply = safe_add(to_mint, supply());
    if new_supply > MAX_SUPPLY {
        sdk::abort("Exceeded max supply");
    }
    sdk::state_set_object("supply", &new_supply.to_string());
    inc_balance(&owner, to_mint);
    0
}

/// Burn tokens from the caller, reducing total supply.
#[no_mangle]
pub extern "C" fn burn(a: i32) -> i32 {
    assert_init();
    let to_burn: u64 = match arg(a).parse() {
        Ok(v) => v,
        Err(_) => sdk::abort("Invalid amount"),
    };
    let caller = sdk::get_env().caller();
    dec_balance(&caller, to_burn);
    let next = safe_sub(supply(), to_burn);
    sdk::state_set_object("supply", &next.to_string());
    0
}

/// Transfer tokens. Payload is `<to>,<amount>`.
#[no_mangle]
pub extern "C" fn transfer(a: i32) -> i32 {
    assert_init();
    let payload = arg(a);
    let mut parts = payload.splitn(2, ',');
    let to = match parts.next() {
        Some(t) if !t.is_empty() => t,
        _ => sdk::abort("Invalid number of parameters"),
    };
    let amt_str = match parts.next() {
        Some(v) => v,
        None => sdk::abort("Invalid number of parameters"),
    };
    let amt: u64 = match amt_str.trim().parse() {
        Ok(v) => v,
        Err(_) => sdk::abort("Invalid amount"),
    };

    // Reject an unroutable destination before moving anything. The Go version
    // does not do this; ask the HOST, because only it knows the network.
    let kind = sdk::verify_address(to);
    if kind == "unknown" {
        sdk::abort("Invalid destination address");
    }

    let from = sdk::get_env().caller();
    dec_balance(&from, amt);
    inc_balance(to, amt);
    0
}

/// Read a balance. Payload is the address.
#[no_mangle]
pub extern "C" fn balance_of(a: i32) -> i32 {
    let bal = get_balance_of(arg(a));
    unsafe { sdk::abi::str_out(&bal.to_string()) }
}

/// Total supply.
#[no_mangle]
pub extern "C" fn total_supply(_a: i32) -> i32 {
    unsafe { sdk::abi::str_out(&supply().to_string()) }
}

/// Hand ownership to another address. Caller must be the current owner.
#[no_mangle]
pub extern "C" fn change_owner(a: i32) -> i32 {
    assert_init();
    let (_, is_owner) = get_owner();
    if !is_owner {
        sdk::abort("Not owner");
    }
    sdk::state_set_object("owner", arg(a));
    0
}
