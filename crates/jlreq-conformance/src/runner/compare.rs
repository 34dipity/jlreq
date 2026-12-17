// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Comparing an engine's answer with the case it answers, and naming the first place two answers part.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::runner::{RunnerError, suite::Case};

const MAX_DIFFERENCE_PATH_CHARACTERS: usize = 256;
const MAX_DIFFERENCE_VALUE_CHARACTERS: usize = 512;
const MAX_MISSING_RESPONSE_IDS: usize = 3;

#[derive(Debug)]
pub(crate) struct Responses<'a> {
    cases: &'a [Case],
    expected: BTreeMap<&'a str, &'a Case>,
    seen: BTreeSet<&'a str>,
    differences: usize,
}

impl<'a> Responses<'a> {
    pub(crate) fn new(cases: &'a [Case]) -> Self {
        Self {
            cases,
            expected: cases.iter().map(|case| (case.id.as_str(), case)).collect(),
            seen: BTreeSet::new(),
            differences: 0,
        }
    }

    pub(crate) fn accept(&mut self, response: &Value, verbose: bool) -> Result<(), RunnerError> {
        let object = response
            .as_object()
            .ok_or_else(|| "validated response stopped being an object".to_owned())?;
        let id = object
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "validated response lost its id".to_owned())?;
        let Some((&id, &case)) = self.expected.get_key_value(id) else {
            return Err(format!("engine returned unknown response id {id:?}").into());
        };
        let expected = &case.expected;
        if object.get("protocol").and_then(Value::as_str) != Some(case.protocol) {
            return Err(format!("engine changed the protocol of response {id:?}").into());
        }
        if !self.seen.insert(id) {
            return Err(format!("engine returned duplicate response id {id:?}").into());
        }
        let actual = object
            .get("response")
            .ok_or_else(|| "validated response lost its body".to_owned())?;
        if actual != expected {
            self.differences = self
                .differences
                .checked_add(1)
                .ok_or("response difference count exceeds the addressable suite size")?;
            if verbose {
                let difference = first_difference(expected, actual);
                eprintln!(
                    "DIFF {id} path={} expected={} actual={}",
                    difference.path, difference.expected, difference.actual
                );
            } else {
                eprintln!("DIFF {id}");
            }
        }
        Ok(())
    }

    pub(crate) const fn differences(&self) -> usize {
        self.differences
    }

    pub(crate) fn missing(&self) -> Option<String> {
        if self.seen.len() == self.cases.len() {
            return None;
        }
        let missing = self
            .cases
            .iter()
            .filter(|case| !self.seen.contains(case.id.as_str()));
        let count = missing.clone().count();
        let sample = missing
            .take(MAX_MISSING_RESPONSE_IDS)
            .map(|case| case.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!(
            "engine omitted {count} response(s){}",
            if sample.is_empty() {
                String::new()
            } else {
                format!(": {sample}")
            },
        ))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct JsonDifference {
    pub(crate) path: String,
    pub(crate) expected: String,
    pub(crate) actual: String,
}

pub(crate) fn first_difference(expected: &Value, actual: &Value) -> JsonDifference {
    fn walk(expected: Option<&Value>, actual: Option<&Value>, path: &str) -> JsonDifference {
        match (expected, actual) {
            (Some(Value::Array(expected)), Some(Value::Array(actual))) => {
                let length = expected.len().max(actual.len());
                for index in 0..length {
                    if expected.get(index) != actual.get(index) {
                        let next_path =
                            bounded(&format!("{path}[{index}]"), MAX_DIFFERENCE_PATH_CHARACTERS);
                        return walk(expected.get(index), actual.get(index), &next_path);
                    }
                }
            },
            (Some(Value::Object(expected)), Some(Value::Object(actual))) => {
                let keys: BTreeSet<_> = expected.keys().chain(actual.keys()).collect();
                for key in keys {
                    if expected.get(key) != actual.get(key) {
                        let rendered_key = Value::String(key.clone()).to_string();
                        let next_path = bounded(
                            &format!("{path}[{rendered_key}]"),
                            MAX_DIFFERENCE_PATH_CHARACTERS,
                        );
                        return walk(expected.get(key), actual.get(key), &next_path);
                    }
                }
            },
            _ => {},
        }
        JsonDifference {
            path: bounded(path, MAX_DIFFERENCE_PATH_CHARACTERS),
            expected: render_json(expected),
            actual: render_json(actual),
        }
    }
    walk(Some(expected), Some(actual), "$")
}

fn render_json(value: Option<&Value>) -> String {
    value.map_or_else(
        || "<missing>".to_owned(),
        |value| bounded(&value.to_string(), MAX_DIFFERENCE_VALUE_CHARACTERS),
    )
}

pub(crate) fn bounded(value: &str, maximum: usize) -> String {
    let mut output: String = value.chars().take(maximum).collect();
    if value.chars().count() > maximum {
        output.push('…');
    }
    output
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Responses, first_difference};
    use crate::runner::suite::Case;

    #[test]
    fn responses_count_only_distinct_known_answers() {
        const MISMATCHING_ANSWER: i32 = 9;
        let cases = [
            Case {
                protocol: crate::validation::PROTOCOL,
                id: "first".to_owned(),
                request: json!({}),
                expected: json!({"answer": 1}),
            },
            Case {
                protocol: crate::validation::DOCUMENT_PROTOCOL,
                id: "second".to_owned(),
                request: json!({}),
                expected: json!({"answer": 2}),
            },
        ];
        let mut responses = Responses::new(&cases);
        responses
            .accept(
                &json!({"protocol": "jlreq.conformance/2","id": "second", "response": {"answer": MISMATCHING_ANSWER}}),
                false,
            )
            .expect("a known mismatching answer is counted");
        assert_eq!(responses.differences(), 1);
        assert_eq!(
            responses.missing().as_deref(),
            Some("engine omitted 1 response(s): first")
        );
        for (id, expected_error) in [
            ("second", "engine returned duplicate response id \"second\""),
            ("unknown", "engine returned unknown response id \"unknown\""),
        ] {
            let error = responses
                .accept(
                    &json!({"protocol": "jlreq.conformance/2","id": id, "response": {"answer": MISMATCHING_ANSWER}}),
                    false,
                )
                .expect_err("invalid responses do not count as additional differences");
            assert_eq!(error.to_string(), expected_error);
            assert_eq!(responses.differences(), 1);
        }
        responses
            .accept(&json!({"protocol": "jlreq.conformance/1","id": "first", "response": {"answer": 1}}), false)
            .expect("a matching known answer completes the suite");
        assert_eq!(responses.differences(), 1);
        assert_eq!(responses.missing(), None);
    }

    #[test]
    fn a_shared_prefix_is_not_the_location_of_a_difference() {
        let expected = json!({"diagnostics": [], "lines": [{"inline_extent": 3999}]});
        let actual = json!({"diagnostics": [], "lines": [{"inline_extent": 4000}]});
        let difference = first_difference(&expected, &actual);
        assert_eq!(difference.path, r#"$["lines"][0]["inline_extent"]"#);
        assert_eq!(difference.expected, "3999");
        assert_eq!(difference.actual, "4000");
    }

    #[test]
    fn difference_paths_quote_object_keys_and_preserve_unicode_values() {
        let difference = first_difference(&json!({"\"日本\n": ["🙂"]}), &json!({"\"日本\n": []}));
        assert_eq!(difference.path, "$[\"\\\"日本\\n\"][0]");
        assert_eq!(difference.expected, "\"🙂\"");
        assert_eq!(difference.actual, "<missing>");
    }
}
