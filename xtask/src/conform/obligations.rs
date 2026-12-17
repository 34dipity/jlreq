// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match the published examples to their rule assignments before crediting them.

use std::collections::BTreeMap;

use super::Case;

const ASSIGNMENTS: &str = include_str!("../../../docs/design/rule-cases.tsv");

pub(super) fn assigned(read: Vec<Case>, violations: &mut Vec<String>) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut required = BTreeMap::new();
    for row in ASSIGNMENTS.lines() {
        if row.starts_with('#') {
            continue;
        }
        if let Some((id, rules)) = row.split_once('\t')
            && !rules.is_empty()
            && required.insert(id, rules).is_none()
        {
            continue;
        }
        violations.push(format!("invalid or duplicate rule assignment: {row}"));
    }
    for case in read {
        match required.remove(case.id.as_str()) {
            Some(rules) if rules.split_whitespace().eq(case.rules()) => cases.push(case),
            expected => violations.push(format!(
                "{}: {} expected rules {expected:?}, got {:?}",
                case.file,
                case.id,
                case.rules()
            )),
        }
    }
    violations.extend(required.keys().map(|id| format!("missing rule case {id}")));
    cases
}
