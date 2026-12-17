// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cross each observable rule's line measure with both writing modes.

use std::collections::BTreeMap;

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

fn required() -> BTreeMap<Key, Reading> {
    let mut keys = BTreeMap::new();
    for row in rows() {
        let fields = row.split('\t').collect::<Vec<_>>();
        let &[rule, _, case, measure, field, a, b, c, d, e, f] = fields.as_slice() else {
            panic!("invalid measurements: {row}");
        };
        let width: i64 = measure.parse().expect("reference measure");
        let low = width.checked_sub(1).expect("lower measure");
        let high = width.checked_add(1).expect("upper measure");
        for (mode, triple) in [("horizontal-tb", [a, b, c]), ("vertical-rl", [d, e, f])] {
            for (measure, text) in [low, width, high].into_iter().zip(triple) {
                let key = (rule, mode, measure);
                let (field, text) = text.split_once('=').unwrap_or((field, text));
                let value = parse_json(text).expect("expected observation");
                assert!(
                    keys.insert(key, Reading { case, field, value }).is_none(),
                    "duplicate {key:?}"
                );
            }
        }
    }
    keys
}

fn answer(request: &Value) -> Value {
    match super::parse_request(request) {
        Ok((paragraph, style)) => {
            let layout = jlreq_core::compose(&paragraph, &style).expect("composition");
            assert!(
                jlreq_core::verify::inspect(&layout, &paragraph).is_sound(),
                "{request}"
            );
            super::layout_json(&layout)
        },
        Err(super::Unanswered::Refused { code, range }) => super::refusal_json(code, &range),
        Err(super::Unanswered::Invalid(error)) => panic!("invalid request {request}: {error}"),
    }
}

fn compare(
    pending: &mut BTreeMap<Key, Reading>,
    key: Key,
    id: &str,
    actual: &Value,
) -> Option<String> {
    let reading = pending.remove(&key).expect("a distinct scheduled input");
    assert_eq!(reading.case, id);
    let (rule, mode, width) = key;
    let observed = actual.pointer(reading.field);
    (observed != Some(&reading.value)).then(|| format!(
        "rule {rule}, {id} {mode} width {width}, {} expected {}, got {observed:?}, rerun just conform-exhaustive '{rule}'",
        reading.field, reading.value
    ))
}

#[test]
fn both_modes_and_adjacent_measures_have_exactly_one_answer_per_rule() {
    let mut pending = required();
    assert_eq!(pending.len(), 606);
    let mut faults = Vec::new();
    for (id, mut request, _) in cases().expect("published cases") {
        let width = request["line_extent"].as_i64().expect("measure");
        for row in rows() {
            let mut columns = row.split('\t');
            let rule = columns.next().expect("rule");
            if columns.nth(1) != Some(&id) {
                continue;
            }
            for mode in ["horizontal-tb", "vertical-rl"] {
                for offset in -1..=1 {
                    let measure = width.checked_add(offset).expect("adjacent width");
                    request["writing_mode"] = Value::from(mode);
                    request["line_extent"] = Value::from(measure);
                    let actual = answer(&request);
                    let key = (rule, mode, measure);
                    faults.extend(compare(&mut pending, key, &id, &actual));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(
        pending.is_empty(),
        "{} missing observations, first {:?}",
        pending.len(),
        pending.first_key_value()
    );
}
