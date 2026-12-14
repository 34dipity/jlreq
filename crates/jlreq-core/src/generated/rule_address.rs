// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The JLReq addresses emitted by the core library.
//!
//! Source: `spec/derived/anchors.tsv` (`9ec976baf12ea1a22fe8f7fae700c46055cd1d2b4c968b27e8f2082472a47d72`).
//! Generator: `xtask/src/generate.rs`, `xtask/src/rule_address.rs` (`424e96e52bd7e18f94fb7c8aee494cc799879e1f0f1210e5b59843ed16c3a02c`).
//! JLReq 2020-08-11; 21 entries.

use core::fmt;

/// A JLReq 2020 rule address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuleAddress {
    /// Section or table address.
    address: &'static str,
    /// First table class.
    before: Option<u8>,
    /// Second table class.
    after: Option<u8>,
}

/// A generated table address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TableAddress(&'static str);

impl RuleAddress {
    /// Return the section, if this addresses one.
    #[must_use]
    pub const fn section(self) -> Option<&'static str> {
        if self.before.is_none() && self.after.is_none() {
            Some(self.address)
        } else {
            None
        }
    }

    /// Return the table cell, if this addresses one.
    #[must_use]
    pub const fn cell(self) -> Option<(&'static str, u8, u8)> {
        match (self.before, self.after) {
            (Some(before), Some(after)) => Some((self.address, before, after)),
            _ => None,
        }
    }
}

/// §2.5.1.
pub(crate) const SECTION_2_5_1: RuleAddress = RuleAddress {
    address: "2.5.1",
    before: None,
    after: None,
};

/// §3.1.2.
pub(crate) const SECTION_3_1_2: RuleAddress = RuleAddress {
    address: "3.1.2",
    before: None,
    after: None,
};

/// §3.2.5.
pub(crate) const SECTION_3_2_5: RuleAddress = RuleAddress {
    address: "3.2.5",
    before: None,
    after: None,
};

/// §3.3.5.
pub(crate) const SECTION_3_3_5: RuleAddress = RuleAddress {
    address: "3.3.5",
    before: None,
    after: None,
};

/// §3.3.6.
pub(crate) const SECTION_3_3_6: RuleAddress = RuleAddress {
    address: "3.3.6",
    before: None,
    after: None,
};

/// §3.3.7.
pub(crate) const SECTION_3_3_7: RuleAddress = RuleAddress {
    address: "3.3.7",
    before: None,
    after: None,
};

/// §3.3.8.
pub(crate) const SECTION_3_3_8: RuleAddress = RuleAddress {
    address: "3.3.8",
    before: None,
    after: None,
};

/// §3.3.9.
pub(crate) const SECTION_3_3_9: RuleAddress = RuleAddress {
    address: "3.3.9",
    before: None,
    after: None,
};

/// §3.4.1.
pub(crate) const SECTION_3_4_1: RuleAddress = RuleAddress {
    address: "3.4.1",
    before: None,
    after: None,
};

/// §3.5.4.
pub(crate) const SECTION_3_5_4: RuleAddress = RuleAddress {
    address: "3.5.4",
    before: None,
    after: None,
};

/// §3.6.2.
pub(crate) const SECTION_3_6_2: RuleAddress = RuleAddress {
    address: "3.6.2",
    before: None,
    after: None,
};

/// §3.7.1.
pub(crate) const SECTION_3_7_1: RuleAddress = RuleAddress {
    address: "3.7.1",
    before: None,
    after: None,
};

/// §3.7.2.
pub(crate) const SECTION_3_7_2: RuleAddress = RuleAddress {
    address: "3.7.2",
    before: None,
    after: None,
};

/// §3.7.3.
pub(crate) const SECTION_3_7_3: RuleAddress = RuleAddress {
    address: "3.7.3",
    before: None,
    after: None,
};

/// §3.8.1.
pub(crate) const SECTION_3_8_1: RuleAddress = RuleAddress {
    address: "3.8.1",
    before: None,
    after: None,
};

/// §3.8.3.
pub(crate) const SECTION_3_8_3: RuleAddress = RuleAddress {
    address: "3.8.3",
    before: None,
    after: None,
};

/// §3.8.4.
pub(crate) const SECTION_3_8_4: RuleAddress = RuleAddress {
    address: "3.8.4",
    before: None,
    after: None,
};

/// §3.9.2.
pub(crate) const SECTION_3_9_2: RuleAddress = RuleAddress {
    address: "3.9.2",
    before: None,
    after: None,
};

/// §4.2.3.
pub(crate) const SECTION_4_2_3: RuleAddress = RuleAddress {
    address: "4.2.3",
    before: None,
    after: None,
};

/// §C.
pub(crate) const SECTION_C: RuleAddress = RuleAddress {
    address: "C",
    before: None,
    after: None,
};

/// Table address B.1.
pub(crate) const TABLE_1: TableAddress = TableAddress("B.1");

/// Build an address from a generated table identifier.
pub(crate) const fn table_cell(table: TableAddress, before: u8, after: u8) -> RuleAddress {
    RuleAddress {
        address: table.0,
        before: Some(before),
        after: Some(after),
    }
}

impl fmt::Display for RuleAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.cell() {
            Some((table, before, after)) => {
                write!(formatter, "{table}@cl-{before:02},cl-{after:02}")
            },
            None => formatter.write_str(self.address),
        }
    }
}
