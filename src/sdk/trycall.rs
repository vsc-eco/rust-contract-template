//! try/catch inter-contract calls. Mirrors the Go template's `sdk/trycall.go`.

use super::json;
use alloc::string::String;

/// Structured outcome of [`super::try_contract_call`].
#[derive(Clone, Debug, Default)]
pub struct TryResult {
    /// True when the callee returned normally.
    pub ok: bool,
    /// The callee's return value, when `ok`.
    pub result: String,
    /// The callee's error code, when `!ok`.
    pub error_code: String,
    /// The callee's error message, when `!ok`.
    pub error: String,
}

impl TryResult {
    /// Parse the host's try-call envelope:
    /// `{"ok":bool,"result":str,"error_code":str,"error":str}`.
    pub fn parse(raw: &str) -> Self {
        TryResult {
            ok: json::field_bool(raw, "ok").unwrap_or(false),
            result: json::field_str(raw, "result").unwrap_or_default(),
            error_code: json::field_str(raw, "error_code").unwrap_or_default(),
            error: json::field_str(raw, "error").unwrap_or_default(),
        }
    }
}
