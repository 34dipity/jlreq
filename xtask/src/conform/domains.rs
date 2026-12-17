// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match one distinguishing observation per rule to its passage and tested input.

use std::{collections::BTreeSet, io, path::Path};

use super::{Case, Json, Suite, is_skippable, read_if_present};

const FILE: &str = "docs/design/rule-domains.tsv";
const HEADER: &str = "rule\tline\tproduct\tcase\twhen\tobserve\tbefore";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Product {
    Adjustment,
    Breaks,
    Classification,
    Constructs,
    Expansion,
    Orientation,
    Paragraph,
    Ruby,
    Search,
    Sentence,
    Spacing,
    Tab,
}

impl Product {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "adjustment" => Some(Self::Adjustment),
            "breaks" => Some(Self::Breaks),
            "classification" => Some(Self::Classification),
            "constructs" => Some(Self::Constructs),
            "expansion" => Some(Self::Expansion),
            "orientation" => Some(Self::Orientation),
            "paragraph" => Some(Self::Paragraph),
            "ruby" => Some(Self::Ruby),
            "search" => Some(Self::Search),
            "sentence" => Some(Self::Sentence),
            "spacing" => Some(Self::Spacing),
            "tab" => Some(Self::Tab),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Domains {
    source: String,
    passages: BTreeSet<(String, String)>,
}

fn field<'a>(mut value: &'a Json, path: &str) -> Option<&'a Json> {
    for step in path.split('/') {
        if let Some(array) = value.as_array() {
            let Ok(index) = step.parse::<usize>() else {
                return None;
            };
            value = array.get(index)?;
        } else {
            value = value.get(step)?;
        }
    }
    Some(value)
}

fn matches<'a>(value: &'a Json, condition: &str) -> Option<&'a Json> {
    let (path, term) = condition.split_once('=')?;
    let observed = field(value, path)?;
    Json::parse(term)
        .is_ok_and(|expected| &expected == observed)
        .then_some(observed)
}

fn resolves(case: &Case, when: &str, observe: &str, before: &str) -> Option<()> {
    matches(case.supplied()?, when)?;
    let answer = matches(case.expected()?.1, observe)?;
    let Ok(other) = Json::parse(before) else {
        return None;
    };
    let comparable = matches!(
        (answer, &other),
        (Json::Text(_), Json::Text(_)) | (Json::Integer(_), Json::Integer(_))
    );
    (comparable && answer != &other).then_some(())
}

impl Domains {
    pub(super) fn read(root: &Path) -> io::Result<Self> {
        let roles = read_if_present(&root.join(super::passages::ROLES))?.unwrap_or_default();
        let mut passages = BTreeSet::new();
        for row in roles.lines() {
            let fields = row.split('\t').collect::<Vec<_>>();
            if let &[_, "paragraph", _, line, _, _, rule, _, _] = fields.as_slice() {
                passages.insert((rule.to_owned(), line.to_owned()));
            }
        }
        Ok(Self {
            source: read_if_present(&root.join(FILE))?.unwrap_or_default(),
            passages,
        })
    }

    fn valid(&self, row: &str, cases: &[Case], required: &mut BTreeSet<&str>) -> bool {
        let fields = row.split('\t').collect::<Vec<_>>();
        let &[rule, line, product, id, when, observe, before] = fields.as_slice() else {
            return false;
        };
        let Some(case) = cases.iter().find(|case| case.id == id) else {
            return false;
        };
        self.passages.contains(&(rule.to_owned(), line.to_owned()))
            && Product::parse(product).is_some()
            && case.credited().contains(&rule)
            && resolves(case, when, observe, before).is_some()
            && required.remove(rule)
    }

    pub(super) fn check(&self, suite: &Suite, cases: &[Case]) -> Vec<String> {
        let Some(rules) = &suite.rules else {
            return Vec::new();
        };
        let classified = suite.deferrals.classified();
        let mut required = rules
            .iter()
            .map(String::as_str)
            .filter(|rule| !classified.contains(rule))
            .collect::<BTreeSet<_>>();
        let mut rows = self.source.lines().filter(|line| !is_skippable(line));
        if rows.next() != Some(HEADER) {
            return vec![format!("missing rule domain header in {FILE}")];
        }
        let mut problems = Vec::new();
        for row in rows {
            if !self.valid(row, cases, &mut required) {
                problems.push(format!("invalid or repeated rule domain in {FILE}: {row}"));
            }
        }
        problems.extend(
            required
                .into_iter()
                .map(|rule| format!("missing rule domain for {rule}")),
        );
        problems
    }
}
