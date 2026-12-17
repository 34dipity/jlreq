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

fn compare(pending: &mut BTreeMap<Key, Reading>, key: Key, id: &str, actual: &Value) {
    let reading = pending.remove(&key).expect("a distinct scheduled input");
    assert_eq!(reading.case, id);
    let (rule, mode, width) = key;
    assert_eq!(
        actual.pointer(reading.field),
        Some(&reading.value),
        "rule {rule}, {id} {mode} width {width}, {}, rerun just conform-exhaustive '{rule}'",
        reading.field
    );
}

#[test]
fn both_modes_and_adjacent_measures_have_exactly_one_answer_per_rule() {
    let mut pending = required();
    assert_eq!(pending.len(), 606);
    for (id, request, expected) in cases().expect("published cases") {
        let width = request["line_extent"].as_i64().expect("measure");
        let mode = request["writing_mode"].as_str().unwrap_or("horizontal-tb");
        let matched = pending
            .iter()
            .filter_map(|(&key, reading)| {
                (reading.case == id && key.1 == mode && key.2 == width).then_some(key)
            })
            .collect::<Vec<_>>();
        for key in matched {
            compare(&mut pending, key, &id, &expected);
        }
    }
    assert!(
        pending.is_empty(),
        "{} missing observations, first {:?}",
        pending.len(),
        pending.first_key_value()
    );
}
