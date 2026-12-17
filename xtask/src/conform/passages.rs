// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match every reading to a distinct passage in the bilingual snapshot.

use std::{io, path::Path};

use crate::inventory::PASSAGES;

use super::read_if_present;

const ROLES: &str = "docs/design/passage-roles.tsv";
const HEADER: &str = "address\tkind\tanchor\tfirst\tlast\tparent\trule\ten\tja";

struct Passage<'a> {
    key: [&'a str; 5],
}

impl<'a> Passage<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let fields: Vec<_> = line.split('\t').collect();
        let &[address, kind, anchor, first, last, _, _, _] = fields.as_slice() else {
            return None;
        };
        Some(Self {
            key: [address, kind, anchor, first, last],
        })
    }

    fn matches(&self, reading: &str) -> bool {
        let fields: Vec<_> = reading.split('\t').collect();
        fields.len() == 9 && !fields.contains(&"") && fields.get(..5) == Some(&self.key)
    }

    fn label(&self) -> String {
        let [address, kind, anchor, first, last] = self.key;
        format!("{address} {kind} {anchor} {first}-{last}")
    }
}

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
    Ok(compare(&index, &roles))
}

fn compare(index: &str, roles: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut readings = rows(roles);
    if readings.next() != Some(HEADER) {
        errors.push(format!("{ROLES} has an invalid header"));
    }
    for record in rows(index).skip(1) {
        let Some(passage) = Passage::parse(record) else {
            errors.push(format!("malformed passage {record}"));
            continue;
        };
        if !readings
            .next()
            .is_some_and(|reading| passage.matches(reading))
        {
            errors.push(format!("unclassified passage {}", passage.label()));
        }
    }
    if let Some(extra) = readings.next() {
        errors.push(format!("extra passage reading {extra}"));
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::{PASSAGES, ROLES, compare};
    use std::fs;

    fn readings() -> (String, String) {
        let root = crate::shared::workspace_root().expect("workspace");
        (
            fs::read_to_string(root.join(PASSAGES.output)).expect("inventory"),
            fs::read_to_string(root.join(ROLES)).expect("roles"),
        )
    }

    #[test]
    fn a_nested_paragraph_inherits_its_nearest_parent_and_numbered_rule() {
        let (index, readings) = readings();
        assert!(compare(&index, &readings).is_empty());
        for (original, edited) in [
            ("2840\t2841\t2839", "2840\t2841\t2835"),
            ("23143\t23144\t23142\tB.2#1", "23143\t23144\t23142\tB.2#2"),
        ] {
            let changed = readings.replacen(original, edited, 1);
            assert_ne!(readings, changed);
            assert!(!compare(&index, &changed).is_empty(), "accepted {edited}");
        }
    }
}
