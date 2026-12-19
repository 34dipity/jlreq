// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fmt;

use crate::generate::{Emission, Table, Unit};

pub(crate) const RULE_ADDRESSES: Unit = Unit {
    input: "spec/derived/anchors.tsv",
    generator: &["xtask/src/rule_address.rs"],
    output: "crates/jlreq-core/src/generated/rule_address.rs",
    summary: "The JLReq addresses emitted by the core library.",
    emit: |table| emit(table).map_err(|error| error.to_string().into()),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddressError {
    Columns,
    Count,
    Missing(&'static str),
}

impl fmt::Display for AddressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Columns => formatter.write_str(
                "expected the address, anchor, title_en and title_ja columns in that order",
            ),
            Self::Count => formatter.write_str("the address count exceeds usize"),
            Self::Missing(address) => {
                write!(
                    formatter,
                    "uses `{address}`, which the section inventory does not hold"
                )
            },
        }
    }
}

const SECTIONS: &[(&str, &str)] = &[
    ("2.5.1", "SECTION_2_5_1"),
    ("3.1.2", "SECTION_3_1_2"),
    ("3.2.5", "SECTION_3_2_5"),
    ("3.3.5", "SECTION_3_3_5"),
    ("3.3.6", "SECTION_3_3_6"),
    ("3.3.7", "SECTION_3_3_7"),
    ("3.3.8", "SECTION_3_3_8"),
    ("3.3.9", "SECTION_3_3_9"),
    ("3.4.1", "SECTION_3_4_1"),
    ("3.5.4", "SECTION_3_5_4"),
    ("3.6.2", "SECTION_3_6_2"),
    ("3.7.1", "SECTION_3_7_1"),
    ("3.7.2", "SECTION_3_7_2"),
    ("3.7.3", "SECTION_3_7_3"),
    ("3.8.1", "SECTION_3_8_1"),
    ("3.8.3", "SECTION_3_8_3"),
    ("3.8.4", "SECTION_3_8_4"),
    ("3.9.2", "SECTION_3_9_2"),
    ("4.2.3", "SECTION_4_2_3"),
    ("C", "SECTION_C"),
];

const TABLES: &[(&str, &str)] = &[("B.1", "TABLE_1")];

const TYPE_SOURCE: &str = r"use core::fmt;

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

";

const DISPLAY_SOURCE: &str = r#"/// Build an address from a generated table identifier.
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
"#;

fn emit(table: &Table) -> Result<Emission, AddressError> {
    if table.columns != ["address", "anchor", "title_en", "title_ja"] {
        return Err(AddressError::Columns);
    }
    let addresses: BTreeSet<&str> = table
        .records
        .iter()
        .filter_map(|record| record.fields.first().map(String::as_str))
        .collect();
    for (address, _) in SECTIONS.iter().chain(TABLES) {
        if !addresses.contains(address) {
            return Err(AddressError::Missing(address));
        }
    }

    let mut items = String::from(TYPE_SOURCE);
    for (address, name) in SECTIONS {
        items.push_str("/// §");
        items.push_str(address);
        items.push_str(".\n");
        items.push_str("pub(crate) const ");
        items.push_str(name);
        items.push_str(": RuleAddress = RuleAddress {\n    address: \"");
        items.push_str(address);
        items.push_str("\",\n    before: None,\n    after: None,\n};\n\n");
    }
    for (address, name) in TABLES {
        items.push_str("/// Table address ");
        items.push_str(address);
        items.push_str(".\n");
        items.push_str("pub(crate) const ");
        items.push_str(name);
        items.push_str(": TableAddress = TableAddress(\"");
        items.push_str(address);
        items.push_str("\");\n\n");
    }
    items.push_str(DISPLAY_SOURCE);
    let entries = SECTIONS
        .len()
        .checked_add(TABLES.len())
        .ok_or(AddressError::Count)?;
    Ok(Emission { items, entries })
}
