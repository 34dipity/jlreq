// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Look up each independently transcribed cell by its two class labels.

extern crate std;

use alloc::collections::BTreeSet;
use alloc::{format, string::String};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Key {
    table: u8,
    before: u8,
    after: u8,
}

fn required() -> BTreeSet<Key> {
    let mut keys = BTreeSet::new();
    for table in 1..=6 {
        let first = u8::from(matches!(table, 2 | 6));
        let axis = (first..=16).chain(19..=30);
        for before in axis.clone() {
            for after in axis.clone() {
                keys.insert(Key {
                    table,
                    before,
                    after,
                });
            }
        }
    }
    keys
}

fn coordinate(label: &str, edge: &str) -> Option<u8> {
    if label == edge {
        return Some(0);
    }
    let number = label.strip_prefix("cl-")?.parse::<u8>().ok()?;
    (number > 0 && label == format!("cl-{number:02}")).then_some(number)
}

fn examine(pending: &mut BTreeSet<Key>, table: u8, line: &str) -> Result<(), String> {
    let mut fields = line.split('\t');
    let Some([_source, number, left, right, _token, _note]) = (|| {
        Some([
            fields.next()?,
            fields.next()?,
            fields.next()?,
            fields.next()?,
            fields.next()?,
            fields.next()?,
        ])
    })() else {
        return Err(format!("missing columns in {line}"));
    };
    if fields.next().is_some() || number != format!("{table}") {
        return Err(format!("wrong table or column count in {line}"));
    }
    let key = Key {
        table,
        before: coordinate(left, "line-head").ok_or("invalid preceding class")?,
        after: coordinate(right, "line-end").ok_or("invalid following class")?,
    };
    if !pending.remove(&key) {
        return Err(format!("duplicate or unknown {key:?}"));
    }
    Ok(())
}

#[test]
fn equal_cell_counts_cannot_conceal_a_swapped_spacing_rule() {
    let mut pending = required();
    let wrong = "table_en2.pdf\t1\tcl-01\tcl-01\t1/4 af\t";
    assert!(examine(&mut pending, 1, wrong).is_err(), "accepted {wrong}");
}

#[test]
#[ignore = "just conform-tables reads both transcriptions from the repository"]
fn every_lookup_matches_both_transcriptions() {
    for language in ["en", "ja"] {
        let mut pending = required();
        assert_eq!(pending.len(), 4_932);
        for table in 1..=6 {
            let path = format!("../../spec/captured/table{table}.{language}.tsv");
            let capture = std::fs::read_to_string(&path).expect("published table");
            for (line, row) in (1..).zip(capture.lines()) {
                if !row.starts_with('#') && !row.starts_with("source\t") {
                    examine(&mut pending, table, row).unwrap_or_else(|error| {
                        panic!("{path}:{line} {row}: {error}, rerun just conform-tables")
                    });
                }
            }
        }
        assert!(
            pending.is_empty(),
            "missing {language} cell {:?}",
            pending.first()
        );
    }
}
