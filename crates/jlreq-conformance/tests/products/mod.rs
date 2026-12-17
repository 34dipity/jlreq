// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cross each observable rule's line measure with both writing modes.

use std::{collections::BTreeMap, io};

use serde_json::Value;

use super::{cases, common::parse_json};

type Key = (&'static str, &'static str, i64);

#[derive(Debug)]
struct Reading {
    case: &'static str,
    field: &'static str,
    value: Value,
}

fn rows() -> impl Iterator<Item = &'static str> {
    include_str!("measurements.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
}

fn required() -> io::Result<BTreeMap<Key, Reading>> {
    let mut keys = BTreeMap::new();
    for row in rows() {
        let fields = row.split('\t').collect::<Vec<_>>();
        let &[rule, _, case, stated, default_field, ref values @ ..] = fields.as_slice() else {
            return Err(io::Error::other(format!("invalid measurements: {row}")));
        };
        let width: i64 = stated.parse().map_err(io::Error::other)?;
        let low = width
            .checked_sub(1)
            .ok_or_else(|| io::Error::other("lower measure"))?;
        let high = width
            .checked_add(1)
            .ok_or_else(|| io::Error::other("upper measure"))?;
        let readings: &[&str; 6] = values.try_into().map_err(io::Error::other)?;
        let (horizontal, vertical) = readings.split_at(3);
        for (mode, triple) in [("horizontal-tb", horizontal), ("vertical-rl", vertical)] {
            for (measure, &term) in [low, width, high].into_iter().zip(triple) {
                let key = (rule, mode, measure);
                let (field, text) = term.split_once('=').unwrap_or((default_field, term));
                let value = parse_json(text)?;
                if keys.insert(key, Reading { case, field, value }).is_some() {
                    return Err(io::Error::other(format!("duplicate {key:?}")));
                }
            }
        }
    }
    Ok(keys)
}

fn answer(request: &Value) -> io::Result<Value> {
    match super::parse_request(request) {
        Ok((paragraph, style)) => {
            let layout = jlreq_core::compose(&paragraph, &style).map_err(io::Error::other)?;
            if !jlreq_core::verify::inspect(&layout, &paragraph).is_sound() {
                return Err(io::Error::other(format!("unsound layout for {request}")));
            }
            Ok(super::layout_json(&layout))
        },
        Err(super::Unanswered::Refused { code, range }) => Ok(super::refusal_json(code, &range)),
        Err(super::Unanswered::Invalid(error)) => Err(io::Error::other(format!(
            "invalid request {request}: {error}"
        ))),
    }
}

fn compare(
    pending: &mut BTreeMap<Key, Reading>,
    key: Key,
    id: &str,
    actual: &Value,
) -> io::Result<()> {
    let reading = pending
        .remove(&key)
        .ok_or_else(|| io::Error::other(format!("duplicate or unexpected input {key:?}")))?;
    if reading.case != id {
        return Err(io::Error::other(format!(
            "expected {}, got {id}",
            reading.case
        )));
    }
    let (rule, mode, width) = key;
    let observed = actual.pointer(reading.field);
    if observed != Some(&reading.value) {
        return Err(io::Error::other(format!(
            "rule {rule}, {id} {mode} width {width}, {} expected {}, got {observed:?}, rerun just conform-exhaustive '{rule}'",
            reading.field, reading.value
        )));
    }
    Ok(())
}

fn exercise(selected: &str) -> io::Result<()> {
    let mut pending = required()?;
    let wanted = |rule: &str| selected.is_empty() || selected == rule;
    pending.retain(|(rule, _, _), _| wanted(rule));
    let count = if selected.is_empty() { 606 } else { 6 };
    if pending.len() != count {
        return Err(io::Error::other(format!(
            "rule {selected:?} requires {count} measurements, got {}",
            pending.len()
        )));
    }
    for (id, mut request, _) in cases()? {
        let width = request
            .get("line_extent")
            .and_then(Value::as_i64)
            .ok_or_else(|| io::Error::other("measure"))?;
        for row in rows() {
            let mut columns = row.split('\t');
            let rule = columns.next().ok_or_else(|| io::Error::other("rule"))?;
            if !wanted(rule) || columns.nth(1) != Some(&id) {
                continue;
            }
            for mode in ["horizontal-tb", "vertical-rl"] {
                for offset in -1..=1 {
                    let measure = width
                        .checked_add(offset)
                        .ok_or_else(|| io::Error::other("adjacent width"))?;
                    let fields = request
                        .as_object_mut()
                        .ok_or_else(|| io::Error::other("request"))?;
                    fields.insert("writing_mode".into(), Value::from(mode));
                    fields.insert("line_extent".into(), Value::from(measure));
                    let actual = answer(&request)?;
                    compare(&mut pending, (rule, mode, measure), &id, &actual)?;
                }
            }
        }
    }
    if let Some(first) = pending.first_key_value() {
        return Err(io::Error::other(format!(
            "{} missing observations, first {first:?}",
            pending.len()
        )));
    }
    Ok(())
}

#[test]
fn both_modes_and_adjacent_measures_have_exactly_one_answer_per_rule() -> io::Result<()> {
    exercise("")
}

#[test]
#[ignore = "just conform-exhaustive selects one rule or all rules"]
fn selected_measurements() -> io::Result<()> {
    #[expect(
        clippy::disallowed_methods,
        reason = "Only the explicit local selection reads the rule supplied by xtask."
    )]
    let rule = std::env::var("JLREQ_MEASURE_RULE").map_err(io::Error::other)?;
    exercise(&rule)
}
