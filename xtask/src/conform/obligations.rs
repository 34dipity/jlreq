// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match the published examples to their rule assignments before crediting them.

use std::collections::BTreeMap;

use super::{Case, Json, difference_between};

const ASSIGNMENTS: &str = include_str!("../../../docs/design/rule-cases.tsv");

/// The common fixture gives each Unicode scalar one full-em cluster at 1,000 units.
/// Any deviation, including the absence of an optional break or role, matters.
fn request(row: &str) -> Option<Json> {
    let Json::Object(mut fields) = Json::parse(row).ok()? else {
        return None;
    };
    let source = fields
        .iter()
        .find(|(key, _)| key == "source")?
        .1
        .as_text()?;
    if !fields.iter().any(|(key, _)| key == "clusters") {
        let offsets = source
            .char_indices()
            .map(|(at, _)| at)
            .chain([source.len()]);
        let mut entries = Vec::new();
        for (start, end) in offsets.clone().zip(offsets.skip(1)) {
            let range = [i64::try_from(start).ok()?, i64::try_from(end).ok()?];
            entries.push(Json::Object(vec![
                (
                    "range".into(),
                    Json::Array(range.map(Json::Integer).to_vec()),
                ),
                ("advance".into(), Json::Integer(1000)),
            ]));
        }
        fields.push(("clusters".into(), Json::Array(entries)));
    }
    for (key, value) in [
        ("size", r#"{"inline":1000,"block":1000}"#),
        ("frame", r#""full-em""#),
        ("style", r#""jlreq-2020""#),
    ] {
        if !fields.iter().any(|(name, _)| name == key) {
            fields.push((key.into(), Json::parse(value).ok()?));
        }
    }
    Some(Json::Object(fields))
}

pub(super) fn assigned(read: Vec<Case>, violations: &mut Vec<String>) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut required = BTreeMap::new();
    for row in ASSIGNMENTS.lines() {
        if row.starts_with('#') {
            continue;
        }
        if let Some((id, rest)) = row.split_once('\t')
            && let Some((rules, conditions)) = rest.split_once('\t')
            && !rules.is_empty()
            && let Some(input) = request(conditions)
            && required.insert(id, (rules, input)).is_none()
        {
            continue;
        }
        violations.push(format!("invalid or duplicate rule assignment: {row}"));
    }
    for case in read {
        match required.remove(case.id.as_str()) {
            Some((rules, input)) if rules.split_whitespace().eq(case.rules()) => {
                if let Some(at) = difference_between(Some(&input), case.supplied(), &[], "request")
                {
                    violations.push(format!(
                        "{}: {} rule {rules} differs at {at}: expected {input:?}, got {:?}",
                        case.file,
                        case.id,
                        case.supplied()
                    ));
                } else {
                    cases.push(case);
                }
            },
            expected => violations.push(format!(
                "{}: {} expected rules {:?}, got {:?}",
                case.file,
                case.id,
                expected.map(|(rules, _)| rules),
                case.rules()
            )),
        }
    }
    violations.extend(required.keys().map(|id| format!("missing rule case {id}")));
    cases
}
