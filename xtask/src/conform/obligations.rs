// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match the published examples to their rule assignments before crediting them.

use std::collections::BTreeMap;

use super::{Case, Json, difference_between};

const ASSIGNMENTS: &str = include_str!("../../../docs/design/rule-cases.tsv");

/// The common fixture gives each Unicode scalar one full-em cluster at 1,000 units.
/// Any deviation, including the absence of an optional break or role, matters.
fn request(row: &str) -> Result<Json, String> {
    let Json::Object(mut fields) = Json::parse(row).map_err(|error| error.message())? else {
        return Err("request conditions must be an object".into());
    };
    let source = fields
        .iter()
        .find(|(key, _)| key == "source")
        .and_then(|(_, value)| value.as_text())
        .ok_or("missing source text")?;
    if !fields.iter().any(|(key, _)| key == "clusters") {
        let offsets = source
            .char_indices()
            .map(|(at, _)| at)
            .chain([source.len()]);
        let mut entries = Vec::new();
        for (start, end) in offsets.clone().zip(offsets.skip(1)) {
            let offset =
                |at| i64::try_from(at).map_err(|error| format!("byte offset {at}: {error}"));
            let range = [offset(start)?, offset(end)?];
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
            fields.push((
                key.into(),
                Json::parse(value).map_err(|error| error.message())?,
            ));
        }
    }
    Ok(Json::Object(fields))
}

struct Obligation<'a> {
    rules: &'a str,
    input: Json,
}

/// Section 3.1.6 withdraws a whole em at wrap.
/// Under D.1, Table 4 keeps the half em even when the line overflows.
fn boundary(input: &Json) -> Option<(&'static str, i64)> {
    let measure = input.get("line_extent")?.as_integer()?;
    match input.get("source")?.as_text()? {
        "日？日" => {
            let [_, mark, _] = input.get("clusters")?.as_array()? else {
                return None;
            };
            if mark.get("role")?.as_text()? != "sentence-terminator" {
                return None;
            }
            Some((
                "3.1.6",
                match measure {
                    ..3000 => 2000,
                    3000..4000 => 3000,
                    _ => 4000,
                },
            ))
        },
        "亜。" => match input
            .get("style")?
            .get("adjustment.reduction_table")?
            .as_text()?
        {
            "table-3" if measure < 2000 => Some(("D.1", 1500)),
            "table-3" | "table-4" => Some(("D.1", 2000)),
            _ => None,
        },
        _ => None,
    }
}

impl<'a> Obligation<'a> {
    fn read(row: &'a str) -> Result<(&'a str, Self), String> {
        let (id, rest) = row.split_once('\t').ok_or("missing case ID")?;
        let (rules, conditions) = rest.split_once('\t').ok_or("missing request conditions")?;
        if rules.is_empty() || id.is_empty() {
            return Err("missing rules or case ID".into());
        }
        let input = request(conditions)?;
        Ok((id, Self { rules, input }))
    }

    fn mismatch(&self, case: &Case) -> Option<String> {
        let rules = self.rules;
        if !rules.split_whitespace().eq(case.rules()) {
            return Some(format!("expected rules {rules}, got {:?}", case.rules()));
        }
        if let Some(at) = difference_between(Some(&self.input), case.supplied(), &[], "request") {
            return Some(format!(
                "rule {rules} differs at {at}: expected {:?}, got {:?}",
                self.input,
                case.supplied()
            ));
        }
        if let Some((address, width)) = boundary(&self.input) {
            let actual = case.expected().and_then(|(_, answer)| {
                answer
                    .get("lines")?
                    .as_array()?
                    .first()?
                    .get("inline_extent")?
                    .as_integer()
            });
            if actual != Some(width) {
                return Some(format!(
                    "{address} outcome: expected first extent {width}, got {actual:?} (just conform)"
                ));
            }
        }
        None
    }
}

pub(super) fn assigned(read: Vec<Case>, violations: &mut Vec<String>) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut required = BTreeMap::new();
    for row in ASSIGNMENTS.lines().filter(|line| !line.starts_with('#')) {
        match Obligation::read(row) {
            Ok((id, obligation)) => {
                if required.insert(id, obligation).is_some() {
                    violations.push(format!("duplicate rule assignment: {id}"));
                }
            },
            Err(error) => violations.push(format!("invalid rule assignment: {error}: {row}")),
        }
    }
    for case in read {
        let Some(obligation) = required.remove(case.id.as_str()) else {
            violations.push(format!("{}: unexpected rule case {}", case.file, case.id));
            continue;
        };
        if let Some(problem) = obligation.mismatch(&case) {
            violations.push(format!("{}: {} {problem}", case.file, case.id));
        } else {
            cases.push(case);
        }
    }
    violations.extend(required.keys().map(|id| format!("missing rule case {id}")));
    cases
}
