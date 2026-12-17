//! Raw host imports — the Rust mirror of the Go template's `sdk_stub.go`.
//!
//! Do NOT modify by hand except to track the node. This list must match
//! `SdkNamespaces` in go-vsc-node's `modules/wasm/sdk/sdk.go`. A contract can
//! only call what the node it runs on actually provides: an import the node
//! does not export makes the module **fail to instantiate**, it does not
//! return an error. So adding a binding here that the target node lacks
//! breaks every call, including unrelated ones.
//!
//! The node's own `contract-deployer -h` prints the live list with arities.
//!
//! Covered here but MISSING from the Go template's `sdk_stub.go` as of
//! 2026-12-05: `contracts.call_as`, `crypto.bls_verify`,
//! `crypto.bls_verify_aggregate`.

#[link(wasm_import_module = "sdk")]
extern "C" {
    // ---- console ----
    #[link_name = "console.log"]
    pub fn log(s: i32) -> i32;

    // ---- persistent state ----
    #[link_name = "db.set_object"]
    pub fn state_set_object(key: i32, value: i32) -> i32;
    #[link_name = "db.get_object"]
    pub fn state_get_object(key: i32) -> i32;
    #[link_name = "db.rm_object"]
    pub fn state_rm_object(key: i32) -> i32;

    // ---- ephemeral (per-block) state ----
    #[link_name = "ephem_db.set_object"]
    pub fn ephem_set_object(key: i32, value: i32) -> i32;
    #[link_name = "ephem_db.get_object"]
    pub fn ephem_get_object(contract_id: i32, key: i32) -> i32;
    #[link_name = "ephem_db.rm_object"]
    pub fn ephem_rm_object(key: i32) -> i32;

    // ---- system ----
    #[link_name = "system.get_env"]
    pub fn get_env(arg: i32) -> i32;
    #[link_name = "system.get_env_key"]
    pub fn get_env_key(key: i32) -> i32;
    #[link_name = "system.verify_address"]
    pub fn verify_address(addr: i32) -> i32;
    #[link_name = "system.call"]
    pub fn system_call(name: i32, args: i32) -> i32;
    #[link_name = "system.pendulum_apply_swap_fees"]
    pub fn pendulum_apply_swap_fees(arg: i32) -> i32;

    // ---- ledger ----
    #[link_name = "hive.get_balance"]
    pub fn get_balance(account: i32, asset: i32) -> i32;
    #[link_name = "hive.draw"]
    pub fn hive_draw(amount: i32, asset: i32) -> i32;
    #[link_name = "hive.transfer"]
    pub fn hive_transfer(to: i32, amount: i32, asset: i32) -> i32;
    #[link_name = "hive.withdraw"]
    pub fn hive_withdraw(to: i32, amount: i32, asset: i32) -> i32;

    // ---- inter-contract ----
    #[link_name = "contracts.read"]
    pub fn contract_read(contract_id: i32, key: i32) -> i32;
    #[link_name = "contracts.call"]
    pub fn contract_call(contract_id: i32, method: i32, payload: i32, options: i32) -> i32;
    #[link_name = "contracts.call_as"]
    pub fn contract_call_as(
        contract_id: i32,
        method: i32,
        payload: i32,
        options: i32,
        as_addr: i32,
    ) -> i32;

    // ---- TSS ----
    #[link_name = "tss.create_key"]
    pub fn tss_create_key(key_id: i32, algo: i32) -> i32;
    #[link_name = "tss.sign_key"]
    pub fn tss_sign_key(key_id: i32, msg_id: i32) -> i32;
    #[link_name = "tss.get_key"]
    pub fn tss_get_key(key_id: i32) -> i32;
    #[link_name = "tss_v2.create_key"]
    pub fn tss_v2_create_key(key_id: i32, algo: i32, epochs: i32) -> i32;
    #[link_name = "tss_v2.renew_key"]
    pub fn tss_v2_renew_key(key_id: i32, epochs: i32) -> i32;

    // ---- crypto ----
    #[link_name = "crypto.keccak256"]
    pub fn keccak256(hex_data: i32) -> i32;
    #[link_name = "crypto.ecrecover"]
    pub fn ecrecover(hash_hex: i32, sig_hex: i32) -> i32;
    #[link_name = "crypto.rlp_decode"]
    pub fn rlp_decode(hex_data: i32) -> i32;
    #[link_name = "crypto.sp1_verify_groth16"]
    pub fn sp1_verify_groth16(
        proof: i32,
        public_inputs: i32,
        sp1_vkey_hash: i32,
        groth16_vk: i32,
        vk_root: i32,
    ) -> i32;
    /// drand Quicknet's scheme (`bls-unchained-g1-rfc9380`): signature a
    /// compressed G1 point (48 bytes), public key a compressed G2 point (96
    /// bytes) -- the MIRROR of `bls_verify` below. The domain separation tag
    /// is fixed on the host to the RFC 9380 NUL suite and cannot be supplied
    /// by the caller.
    ///
    /// ⚠️ AVAILABLE ONLY FROM CONSENSUS 0.21.0. Below that line the node does
    /// not export it, and a module importing it CANNOT BE INSTANTIATED -- so
    /// every entrypoint of the contract fails, not just the one that calls
    /// this. Binding it costs nothing (the linker drops it when uncalled);
    /// CALLING it is what pins your contract to 0.21.0.
    #[link_name = "crypto.bls_verify_g1"]
    pub fn bls_verify_g1(pubkey_hex: i32, msg_hex: i32, sig_hex: i32) -> i32;
    #[link_name = "crypto.bls_verify"]
    pub fn bls_verify(msg: i32, sig: i32, pubkey: i32) -> i32;
    #[link_name = "crypto.bls_verify_aggregate"]
    pub fn bls_verify_aggregate(msg: i32, sig: i32, pubkeys: i32) -> i32;
}

#[link(wasm_import_module = "env")]
extern "C" {
    /// `abort(msg, file *string, line, column *int32)` on the Go side — every
    /// argument is a POINTER, so `line`/`column` are pointers to i32 and `0`
    /// means null, not line zero.
    pub fn abort(msg: i32, file: i32, line: i32, column: i32);
    /// Reverts the transaction. `symbol` is passed through to the contract
    /// output verbatim (`runtime_ipc/wasm.go:367-380`), so a contract picks
    /// its own error codes.
    pub fn revert(msg: i32, symbol: i32);
}
