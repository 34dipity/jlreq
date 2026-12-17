// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match every reading to a distinct passage in the bilingual snapshot.

use std::{io, path::Path};

use crate::inventory::PASSAGES;

use super::read_if_present;

const ROLES: &str = "docs/design/passage-roles.tsv";

fn rows(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

pub(super) fn check(root: &Path) -> io::Result<Vec<String>> {
    let Some(index) = read_if_present(&root.join(PASSAGES.output))? else {
        return Ok(vec![format!(
            "missing passage inventory {}",
            PASSAGES.output
        )]);
    };
    let Some(roles) = read_if_present(&root.join(ROLES))? else {
        return Ok(vec![format!("missing passage roles {ROLES}")]);
    };
    let mut errors = Vec::new();
    let mut readings = rows(&roles);
    if readings.next() != Some("address\tkind\tanchor\tfirst\tlast\tparent\trule\ten\tja") {
        errors.push(format!("{ROLES} has an invalid header"));
    }
    for record in rows(&index).skip(1) {
        let fields: Vec<_> = record.split('\t').collect();
        let [address, kind, anchor, first, last, _, _, _] = fields.as_slice() else {
            errors.push(format!("malformed passage {record}"));
            continue;
        };
        let reading: Vec<_> = readings.next().unwrap_or_default().split('\t').collect();
        if reading.len() != 9 || reading.get(..5) != fields.get(..5) || reading.contains(&"") {
            errors.push(format!(
                "unclassified passage {address} {kind} {anchor} {first}-{last}"
            ));
        }
    }
    if let Some(extra) = readings.next() {
        errors.push(format!("extra passage reading {extra}"));
    }
    Ok(errors)
}
