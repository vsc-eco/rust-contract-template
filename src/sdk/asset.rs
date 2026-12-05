//! Ledger assets. Mirrors the Go template's `sdk/asset.go`.

/// An asset on the Magi ledger. The wire form is the lowercase string.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Asset {
    Hive,
    HiveConsensus,
    Hbd,
    HbdSavings,
}

impl Asset {
    pub const fn as_str(self) -> &'static str {
        match self {
            Asset::Hive => "hive",
            Asset::HiveConsensus => "hive_consensus",
            Asset::Hbd => "hbd",
            Asset::HbdSavings => "hbd_savings",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "hive" => Some(Asset::Hive),
            "hive_consensus" => Some(Asset::HiveConsensus),
            "hbd" => Some(Asset::Hbd),
            "hbd_savings" => Some(Asset::HbdSavings),
            _ => None,
        }
    }
}
