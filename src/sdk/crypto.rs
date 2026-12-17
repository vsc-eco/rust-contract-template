//! Cryptographic host calls. Mirrors the Go template's `sdk/crypto.go`.
//!
//! These run on the HOST, not in wasm — that is the whole point, since a
//! keccak or a pairing check in metered wasm would be ruinously expensive.
//! All host marshalling is hex, which these wrappers handle for you.

use super::abi::{str_in, str_out};
use super::stub;
use alloc::string::String;
use alloc::vec::Vec;

/// Lowercase hex of `data`.
pub fn to_hex(data: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(data.len() * 2);
    for b in data {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 0xf) as usize] as char);
    }
    s
}

/// Decode hex, ignoring a leading `0x`. Returns None on odd length or a
/// non-hex digit.
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    if s.len() % 2 != 0 {
        return None;
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(s.len() / 2);
    let mut i = 0;
    while i < b.len() {
        let hi = hex_val(b[i])?;
        let lo = hex_val(b[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Some(out)
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Keccak-256 over raw bytes.
pub fn keccak256(data: &[u8]) -> Vec<u8> {
    from_hex(&keccak256_hex(&to_hex(data))).unwrap_or_default()
}

/// Keccak-256 where you already hold hex in and want hex out.
pub fn keccak256_hex(hex_data: &str) -> String {
    unsafe { String::from(str_in(stub::keccak256(str_out(hex_data)))) }
}

/// Recover the 20-byte Ethereum address that signed `hash`.
/// `hash` must be 32 bytes and `sig` 65 bytes (r‖s‖v).
pub fn ecrecover(hash: &[u8], sig: &[u8]) -> Option<Vec<u8>> {
    let h = to_hex(hash);
    let s = to_hex(sig);
    let out = unsafe { String::from(str_in(stub::ecrecover(str_out(&h), str_out(&s)))) };
    if out.is_empty() {
        return None;
    }
    from_hex(&out)
}

/// RLP-decode, returning the host's JSON rendering of the decoded items.
pub fn rlp_decode(data: &[u8]) -> String {
    let h = to_hex(data);
    unsafe { String::from(str_in(stub::rlp_decode(str_out(&h)))) }
}

/// Verify an SP1 Groth16 proof. Every argument is hex.
pub fn sp1_verify_groth16(
    proof: &str,
    public_inputs: &str,
    sp1_vkey_hash: &str,
    groth16_vk: &str,
    vk_root: &str,
) -> bool {
    unsafe {
        let out = str_in(stub::sp1_verify_groth16(
            str_out(proof),
            str_out(public_inputs),
            str_out(sp1_vkey_hash),
            str_out(groth16_vk),
            str_out(vk_root),
        ));
        out == "true"
    }
}

/// Verify a BLS12-381 signature in drand Quicknet's scheme
/// (`bls-unchained-g1-rfc9380`). Every argument is hex.
///
/// * `pubkey_hex` -- the group public key, a compressed **G2** point, 96 bytes.
/// * `msg_hex`    -- the message that was signed, raw bytes, NOT a round number.
/// * `sig_hex`    -- the signature, a compressed **G1** point, 48 bytes.
///
/// Note the group assignment is the MIRROR of [`bls_verify`]: signature in G1,
/// key in G2. Swapping them is rejected, not silently accepted. The domain
/// separation tag is fixed on the host (`BLS_SIG_BLS12381G1_XMD:SHA-256_SSWU_RO_NUL_`)
/// and is never taken from the caller.
///
/// Returns false for a bad signature; the host aborts the contract on
/// malformed input (wrong length, non-canonical encoding, a point off the
/// curve or outside the prime-order subgroup, or the identity point in either
/// argument -- the identity signature verifies against every key).
///
/// **This computes no hashes.** For a drand round the message is SHA-256 of
/// the round number as 8 big-endian bytes, and your contract must build that
/// itself from a round number it trusts: a signature proves which MESSAGE was
/// signed, never which ROUND the caller meant.
///
/// ⚠️ Needs chain consensus version >= 0.21.0. See the note on
/// [`stub::bls_verify_g1`] -- below that line the module will not instantiate
/// at all, which takes down every entrypoint of the contract.
///
/// One call costs 201 RC (a 200 RC base, plus len(msg)/256).
pub fn bls_verify_g1(pubkey_hex: &str, msg_hex: &str, sig_hex: &str) -> bool {
    unsafe {
        let out = str_in(stub::bls_verify_g1(
            str_out(pubkey_hex),
            str_out(msg_hex),
            str_out(sig_hex),
        ));
        out == "true"
    }
}

/// Verify a single BLS signature. Arguments are hex.
///
/// Not present in the Go template's SDK as of 2026-12-05.
pub fn bls_verify(msg: &str, sig: &str, pubkey: &str) -> bool {
    unsafe {
        let out = str_in(stub::bls_verify(
            str_out(msg),
            str_out(sig),
            str_out(pubkey),
        ));
        out == "true"
    }
}

/// Verify an aggregate BLS signature against a set of public keys.
///
/// Not present in the Go template's SDK as of 2026-12-05.
pub fn bls_verify_aggregate(msg: &str, sig: &str, pubkeys: &str) -> bool {
    unsafe {
        let out = str_in(stub::bls_verify_aggregate(
            str_out(msg),
            str_out(sig),
            str_out(pubkeys),
        ));
        out == "true"
    }
}
