//! Address classification. Mirrors the Go template's `sdk/address.go`.
//!
//! These are GUEST-side string checks, cheap and network-blind. When the
//! network actually matters — above all for BTC, where mainnet and testnet
//! differ only in the chain id — ask the host with
//! [`crate::sdk::verify_address`] instead.

use alloc::string::String;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum AddressDomain {
    User,
    Contract,
    System,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum AddressType {
    Evm,
    Hive,
    Btc,
    Contract,
    System,
    Bls,
    Unknown,
}

/// BTC addresses are `did:pkh:bip122:<genesis-hash>:`. The node classifies the
/// one matching its own network as `user:btc` and the other as `unknown`; the
/// guest cannot tell which network it is on, so both prefixes are accepted
/// here.
const BTC_MAINNET_DID_PREFIX: &str = "did:pkh:bip122:000000000019d6689c085ae165831e93:";
const BTC_TESTNET_DID_PREFIX: &str = "did:pkh:bip122:000000000933ea01ad0ee984209779ba:";

/// A Magi address, e.g. `hive:alice`, `contract:vsc1...`, `did:pkh:eip155...`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Address(pub String);

impl Address {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn domain(&self) -> AddressDomain {
        let s = self.as_str();
        if s.starts_with("system:") {
            AddressDomain::System
        } else if s.starts_with("contract:") {
            AddressDomain::Contract
        } else {
            AddressDomain::User
        }
    }

    pub fn kind(&self) -> AddressType {
        let s = self.as_str();
        if s.starts_with("did:pkh:eip155") {
            AddressType::Evm
        } else if s.starts_with(BTC_MAINNET_DID_PREFIX) || s.starts_with(BTC_TESTNET_DID_PREFIX) {
            AddressType::Btc
        } else if s.starts_with("hive:") {
            AddressType::Hive
        } else if s.starts_with("contract:") {
            AddressType::Contract
        } else if s.starts_with("system:") {
            AddressType::System
        } else {
            AddressType::Unknown
        }
    }

    pub fn is_valid(&self) -> bool {
        self.kind() != AddressType::Unknown
    }
}
