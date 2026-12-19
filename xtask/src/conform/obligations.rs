// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match the published examples to their rule assignments before crediting them.

use std::collections::BTreeMap;
use std::io;

use super::{Case, Json, difference_between};

const ASSIGNMENTS: &str = include_str!("../../../docs/design/rule-cases.tsv");

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// The common fixture gives each Unicode scalar one full-em cluster at 1,000 units.
/// Any deviation, including the absence of an optional break or role, matters.
fn request(row: &str) -> io::Result<Json> {
    let Json::Object(mut fields) = Json::parse(row).map_err(|error| invalid(error.message()))?
    else {
        return Err(invalid("request conditions must be an object"));
    };
    let source = fields
        .iter()
        .find(|(key, _)| key == "source")
        .and_then(|(_, value)| value.as_text())
        .ok_or_else(|| invalid("missing source text"))?;
    if !fields.iter().any(|(key, _)| key == "clusters") {
        let offsets = source
            .char_indices()
            .map(|(at, _)| at)
            .chain([source.len()]);
        let mut entries = Vec::new();
        for (start, end) in offsets.clone().zip(offsets.skip(1)) {
            let offset = |at| {
                i64::try_from(at).map_err(|error| invalid(format!("byte offset {at}: {error}")))
            };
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
                Json::parse(value).map_err(|error| invalid(error.message()))?,
            ));
        }
    }
    Ok(Json::Object(fields))
}

struct Obligation<'a> {
    rules: &'a str,
    input: Json,
    outcome: &'a str,
}

/// Section 3.1.6 withdraws a whole em when the sentence ends at a wrap.
pub(super) fn sentence_end(input: &Json, measure: i64) -> Option<i64> {
    let [_, mark, _] = input.get("clusters")?.as_array()? else {
        return None;
    };
    if mark.get("role")?.as_text()? != "sentence-terminator" {
        return None;
    }
    let em = input.get("size")?.get("inline")?.as_integer()?;
    let body = em.checked_mul(2)?;
    let padded = body.checked_add(em)?;
    let whole = padded.checked_add(em)?;
    Some(if whole <= measure {
        whole
    } else if padded <= measure {
        padded
    } else {
        body
    })
}

/// Both spaces lose the same number of units until either reaches a quarter em.
/// The default remainder policy gives the first space the odd unit.
pub(super) fn middle_letter(input: &Json, measure: i64) -> Option<i64> {
    if input.get("source")?.as_text()? != "A B C" || input.get("style")?.as_text()? != "jlreq-2020"
    {
        return None;
    }
    let clusters = input.get("clusters")?.as_array()?;
    let [first, left, _, right, _] = clusters else {
        return None;
    };
    let advance = |cluster: &Json| cluster.get("advance")?.as_integer();
    let capacity = |cluster: &Json| {
        let em = cluster
            .get("size")
            .unwrap_or(input.get("size")?)
            .get("inline")?
            .as_integer()?;
        let quarter = em.checked_add(3)?.checked_div(4)?;
        Some(advance(cluster)?.checked_sub(quarter)?.max(0))
    };
    let full = clusters
        .iter()
        .try_fold(0_i64, |sum, cluster| sum.checked_add(advance(cluster)?))?;
    let demand = full.checked_sub(measure)?.max(0);
    let leading = demand.checked_add(1)?.checked_div(2)?;
    let taken = leading
        .max(demand.checked_sub(capacity(right)?)?)
        .min(capacity(left)?);
    advance(first)?
        .checked_add(advance(left)?)?
        .checked_sub(taken)
}

/// Under D.1, Table 4 keeps the half em even when the line overflows.
fn full_stop(input: &Json, measure: i64) -> Option<i64> {
    let table = input
        .get("style")?
        .get("adjustment.reduction_table")?
        .as_text()?;
    let [first, stop] = input.get("clusters")?.as_array()? else {
        return None;
    };
    let body = first
        .get("advance")?
        .as_integer()?
        .checked_add(stop.get("advance")?.as_integer()?)?;
    let padded = body.checked_add(stop.get("advance")?.as_integer()?)?;
    match table {
        "table-3" if measure < padded => Some(body),
        "table-3" | "table-4" => Some(padded),
        _ => None,
    }
}

fn boundary(input: &Json) -> Option<(&'static str, i64)> {
    let measure = input.get("line_extent")?.as_integer()?;
    match input.get("source")?.as_text()? {
        "日？日" => Some(("3.1.6", sentence_end(input, measure)?)),
        "亜。" => Some(("D.1", full_stop(input, measure)?)),
        _ => None,
    }
}

impl<'a> Obligation<'a> {
    fn read(row: &'a str) -> io::Result<(&'a str, Self)> {
        let (id, rest) = row
            .split_once('\t')
            .ok_or_else(|| invalid("missing case ID"))?;
        let (rules, rest) = rest
            .split_once('\t')
            .ok_or_else(|| invalid("missing outcome"))?;
        let (outcome, conditions) = rest
            .split_once('\t')
            .ok_or_else(|| invalid("missing request conditions"))?;
        if rules.is_empty() || id.is_empty() || outcome.is_empty() {
            return Err(invalid("missing rules, case ID or outcome"));
        }
        let input = request(conditions)?;
        Ok((
            id,
            Self {
                rules,
                input,
                outcome,
            },
        ))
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
        let measured = case
            .expected()
            .and_then(|(_, result)| super::observations::observe(&self.input, result));
        (measured.as_deref() != Some(self.outcome)).then(|| {
            format!(
                "rule {rules} outcome: expected {}, got {} (just conform)",
                self.outcome,
                measured
                    .as_deref()
                    .unwrap_or("invalid source partition or observation")
            )
        })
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
