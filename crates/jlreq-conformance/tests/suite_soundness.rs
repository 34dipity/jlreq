// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every published case, composed in process and held to `jlreq_core::verify`.
//!
//! The runner compares JSON.
//! It never holds a `Layout`, so the invariants `jlreq_core::verify` states — a cluster inside its line, an attachment inside its annotation and inside its line's own box, coverage that starts where the source starts and ends where it ends, a block progression that does not reverse — were asked only of the handful of layouts each unit test happens to build.
//!
//! The suite is the widest set of *deliberately awkward* paragraphs this project has: every one exists because some rule is hard there.
//! Each invariant runs over every published case.
//!
//! The second test here closes a smaller gap in the same place: the committed `expected` blocks are compared against the engine by spawning the runner, so a failure reports a process exit rather than a field.
//! In process, the difference is a value.

use std::error::Error;

use serde_json::Value;

mod check_support;
mod common;

use check_support::check;

/// The same protocol half the sample engine answers requests with, so this test composes what the published suite actually states rather than a second reading of it.
#[path = "../src/sample_engine/protocol.rs"]
mod protocol;

use common::parse_json;
use protocol::{Unanswered, layout_json, parse_request, refusal_json};

const SUITE: &str = include_str!("../suite.ndjson");

/// Every case of the built-in suite, as `(id, request, expected)`.
///
/// Fallible rather than panicking, because it is a plain function and this workspace holds a plain function to the no-unwrap rule wherever it stands.
fn cases() -> Result<Vec<(String, Value, Value)>, serde_json::Error> {
    SUITE
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let case = parse_json(line)?;
            Ok((
                case["id"].as_str().unwrap_or_default().to_owned(),
                case["request"].clone(),
                case["expected"].clone(),
            ))
        })
        .collect()
}

#[test]
fn every_published_case_composes_a_sound_layout() -> Result<(), Box<dyn Error>> {
    let cases = cases()?;
    check!(cases.len() > 80, "the built-in suite is present");
    let mut unsound = Vec::new();
    for (id, request, _) in &cases {
        let (paragraph, style) = match parse_request(request) {
            Ok(parsed) => parsed,
            Err(Unanswered::Refused { .. }) => continue,
            Err(Unanswered::Invalid(message)) => {
                return Err(format!("{id}: a published request is invalid: {message}").into());
            },
        };
        let Ok(layout) = jlreq_core::compose(&paragraph, &style) else {
            continue;
        };
        let report = jlreq_core::verify::inspect(&layout, &paragraph);
        if !report.is_sound() {
            let kinds: Vec<&str> = report
                .faults()
                .iter()
                .map(jlreq_core::verify::Fault::kind)
                .collect();
            unsound.push(format!("{id}: {}", kinds.join(", ")));
        }
    }
    check!(
        unsound.is_empty(),
        "{count} published case(s) compose a layout that breaks an invariant:\n{report}",
        count = unsound.len(),
        report = unsound.join("\n")
    );
    Ok(())
}

#[test]
fn every_published_expectation_is_what_the_engine_answers() -> Result<(), Box<dyn Error>> {
    let mut differences = Vec::new();
    for (id, request, expected) in cases()? {
        let answered = match parse_request(&request) {
            Ok((paragraph, style)) => {
                let Ok(layout) = jlreq_core::compose(&paragraph, &style) else {
                    continue;
                };
                layout_json(&layout)
            },
            Err(Unanswered::Refused { code, range }) => refusal_json(code, &range),
            Err(Unanswered::Invalid(message)) => {
                return Err(format!("{id}: a published request is invalid: {message}").into());
            },
        };
        if answered != expected {
            differences.push(id);
        }
    }
    check!(
        differences.is_empty(),
        "{count} published expectation(s) are not what this engine answers: {report}",
        count = differences.len(),
        report = differences.join(", ")
    );
    Ok(())
}
