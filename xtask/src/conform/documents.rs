// SPDX-FileCopyrightText: 2026 jlreq contributors

// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep document examples separate from paragraph rule coverage.

use std::collections::{BTreeMap, BTreeSet};
use std::{io, path::Path};

use super::{Case, Json, read_if_present};

const INVENTORY: &str = "docs/design/document-cases.tsv";
const SOURCE: &str = "crates/jlreq-conformance/tests/builtin_protocol.rs";

#[derive(Debug)]
pub(super) struct Origins {
    rows: String,
    tests: BTreeSet<String>,
}

impl Origins {
    #[cfg(test)]
    pub(super) const fn empty() -> Self {
        Self {
            rows: String::new(),
            tests: BTreeSet::new(),
        }
    }

    pub(super) fn read(root: &Path) -> io::Result<Self> {
        let rows = read_if_present(&root.join(INVENTORY))?.unwrap_or_default();
        let source = read_if_present(&root.join(SOURCE))?.unwrap_or_default();
        let file = crate::syntax::parse_file(&source)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        let mut tests = BTreeSet::new();
        for item in file.items {
            let syn::Item::Fn(function) = item else {
                continue;
            };
            let name = function.sig.ident.to_string();
            let test = function
                .attrs
                .iter()
                .any(|attr| attr.path().is_ident("test"));
            if test && name.starts_with("wire_document_") {
                tests.insert(name);
            }
        }
        Ok(Self { rows, tests })
    }

    pub(super) fn verify<'a>(
        &self,
        cases: impl Iterator<Item = &'a Case>,
        problems: &mut Vec<String>,
    ) {
        let mut remaining: BTreeMap<_, _> = cases.map(|case| (case.id.as_str(), case)).collect();
        for row in self.rows.lines().filter(|row| !row.starts_with('#')) {
            let columns = row.split('\t').collect::<Vec<_>>();
            let [id, sections, result, sources] = columns.as_slice() else {
                problems.push(format!("{INVENTORY}: expected four columns"));
                continue;
            };
            let Some(case) = remaining.remove(*id) else {
                problems.push(format!("{INVENTORY}: missing or repeated case {id}"));
                continue;
            };
            let rules = case.rules();
            if id.split_once('/').map(|(first, _)| first) != rules.first().copied()
                || *sections != rules.join(" ")
                || *result != outcome(case)
                || !sources.split(' ').all(|name| self.tests.contains(name))
            {
                problems.push(format!(
                    "{INVENTORY}: check sections, outcome and source tests for {id}"
                ));
            }
        }
        for id in remaining.keys() {
            problems.push(format!("{INVENTORY}: missing entry for {id}"));
        }
    }
}

fn outcome(case: &Case) -> &str {
    case.body
        .get("expected")
        .and_then(|response| response.get("refusal"))
        .and_then(|refusal| refusal.get("code"))
        .and_then(Json::as_text)
        .unwrap_or("layout")
}

pub(super) const LIMITS: &str = "crates/jlreq-conformance/document-limits.ndjson";

pub(super) fn check(
    documents: &[Case],
    limits: &[Case],
    anchors: Option<&BTreeSet<String>>,
    problems: &mut Vec<String>,
) {
    for (path, cases) in [(super::PROTOCOL_CASES_FILE, documents), (LIMITS, limits)] {
        if !cases.iter().any(Case::is_document) {
            problems.push(format!("{path}: no document cases to check"));
        }
    }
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
