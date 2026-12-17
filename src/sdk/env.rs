//! Execution environment. Mirrors the Go template's `sdk/env.go`.
//!
//! ⚠️ The env keys are **dotted**: `contract.id`, `block.height`, `tx.id`
//! (`modules/contract/execution-context/execution-context.go:331-360`). They
//! are not `contract_id`. Getting this wrong is a silent empty string, not an
//! error.

use super::json;
use alloc::string::String;
use alloc::vec::Vec;

/// Typed view over the env JSON. Fields are pulled lazily from the raw text,
/// so constructing this is cheap and you only pay for what you read.
pub struct Env {
    raw: String,
}

impl Env {
    pub fn from_raw(raw: String) -> Self {
        Env { raw }
    }

    /// The whole env as JSON, for fields without a typed accessor.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Any top-level field, by its dotted key.
    pub fn get(&self, key: &str) -> Option<String> {
        json::field_str(&self.raw, key)
    }

    pub fn contract_id(&self) -> String {
        self.get("contract.id").unwrap_or_default()
    }
    pub fn contract_owner(&self) -> String {
        self.get("contract.owner").unwrap_or_default()
    }
    pub fn tx_id(&self) -> String {
        self.get("tx.id").unwrap_or_default()
    }
    pub fn tx_index(&self) -> u64 {
        json::field_u64(&self.raw, "tx.index").unwrap_or(0)
    }
    pub fn op_index(&self) -> u64 {
        json::field_u64(&self.raw, "tx.op_index").unwrap_or(0)
    }
    pub fn block_id(&self) -> String {
        self.get("block.id").unwrap_or_default()
    }
    pub fn block_height(&self) -> u64 {
        json::field_u64(&self.raw, "block.height").unwrap_or(0)
    }
    pub fn timestamp(&self) -> String {
        self.get("block.timestamp").unwrap_or_default()
    }

    /// The address that called this contract — may be a user OR a contract.
    pub fn caller(&self) -> String {
        self.get("msg.caller").unwrap_or_default()
    }

    /// The original signer of the transaction. Always a user address.
    pub fn sender(&self) -> String {
        self.get("msg.sender").unwrap_or_default()
    }

    /// Who pays the RC for this call.
    pub fn payer(&self) -> String {
        self.get("msg.payer").unwrap_or_default()
    }

    pub fn required_auths(&self) -> Vec<String> {
        string_array(&self.raw, "msg.required_auths")
    }

    pub fn required_posting_auths(&self) -> Vec<String> {
        string_array(&self.raw, "msg.required_posting_auths")
    }

    /// Raw JSON of the `intents` array, for a contract that needs to inspect
    /// transfer allowances. Parse it with [`super::json::field_raw`] per item.
    pub fn intents_raw(&self) -> Option<&str> {
        json::field_raw(&self.raw, "intents")
    }

    // =====================================================================
    // Caller authority
    // =====================================================================
    //
    // `msg.caller` says WHO is calling. It does NOT say WITH WHICH KEY.
    // Since go-vsc-node f351a775 (2025-10-08, "Intercontract call (#40)")
    // the node resolves the caller as:
    //
    //     if !required_auths.is_empty()         -> caller = required_auths[0]
    //     else if !required_posting_auths.is_empty() -> caller = required_posting_auths[0]
    //
    // so a transaction signed with only a POSTING key — the low-value key
    // users hand to every dApp and bot — arrives with a perfectly valid
    // `msg.caller`. A contract that authorizes state changes on `caller()`
    // alone lets anyone holding that key act as the user, or as the owner.
    //
    // Every other VSC transaction type (transfer, withdraw, stake) still
    // enforces active authority inside the node. For contract calls that
    // enforcement is the CONTRACT's job.

    /// Whether this call carries the caller's ACTIVE authority.
    ///
    /// A `contract:` caller always passes: it holds no Hive keys of its own,
    /// and the authority of the user who began the chain was already checked
    /// by the contract that is calling. Returns false when there is no caller.
    pub fn caller_is_active(&self) -> bool {
        let caller = self.caller();
        if caller.is_empty() {
            return false;
        }
        if caller.starts_with("contract:") {
            return true;
        }
        self.required_auths().iter().any(|a| *a == caller)
    }

    /// The caller when the call carries that caller's ACTIVE authority,
    /// `None` when it does not.
    ///
    /// Unlike [`Env::require_active_caller`] this never aborts, so use it when
    /// you want to branch on the answer or abort with your own message.
    pub fn active_caller(&self) -> Option<String> {
        if self.caller_is_active() {
            Some(self.caller())
        } else {
            None
        }
    }

    /// The caller, or abort. This is the right default at the top of any
    /// entrypoint that writes state, moves value or changes ownership.
    ///
    /// ```ignore
    /// let caller = sdk::get_env().require_active_caller();
    /// ```
    pub fn require_active_caller(&self) -> String {
        match self.active_caller() {
            Some(c) => c,
            None => {
                if self.caller().is_empty() {
                    super::abort("caller required")
                } else {
                    super::abort(
                        "active authority required: a posting-authority call cannot change contract state",
                    )
                }
            }
        }
    }
}

/// Pull a flat `["a","b"]` array of strings out of a top-level field.
fn string_array(raw: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let arr = match json::field_raw(raw, key) {
        Some(a) => a,
        None => return out,
    };
    let b = arr.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'"' {
            let mut j = i + 1;
            let mut item = String::new();
            while j < b.len() {
                match b[j] {
                    b'\\' => {
                        if let Some(c) = b.get(j + 1) {
                            item.push(*c as char);
                        }
                        j += 2;
                    }
                    b'"' => break,
                    _ => {
                        item.push(b[j] as char);
                        j += 1;
                    }
                }
            }
            out.push(item);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}
