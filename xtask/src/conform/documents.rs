// SPDX-FileCopyrightText: 2026 jlreq contributors

// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep document examples separate from paragraph rule coverage.

use std::collections::BTreeSet;

use super::Case;

pub(super) const LIMITS: &str = "crates/jlreq-conformance/document-limits.ndjson";

pub(super) fn check(
    documents: &[Case],
    limits: &[Case],
    anchors: Option<&BTreeSet<String>>,
    problems: &mut Vec<String>,
) {
    for case in documents {
        for section in case.rules() {
            if anchors.is_none_or(|known| !known.contains(section)) {
                problems.push(format!("{}: unknown document section {section}", case.id));
            }
        }
    }
    for case in limits {
        if !case.is_document()
            || case.rules() != ["document-limits"]
            || !case.id.starts_with("document-limits/")
        {
            problems.push(format!(
                "{}: {LIMITS} is reserved for document limits",
                case.id
            ));
        }
    }
}
