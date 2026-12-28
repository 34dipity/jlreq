// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compose each published paragraph and check the layout with `jlreq_core::verify`.
//!
//! The runner compares JSON.
//! It never holds a `Layout`, so the invariants `jlreq_core::verify` states — a cluster inside its line, an attachment inside its annotation and inside its line's own box, coverage that starts where the source starts and ends where it ends, a block progression that does not reverse — were asked only of the handful of layouts each unit test happens to build.
//!
//! The suite is the widest set of *deliberately awkward* paragraphs this project has: every one exists because some rule is hard there.
//! Each invariant runs over every published paragraph.
//!
//! The second test here closes a smaller gap in the same place: the committed `expected` blocks are compared against the engine by spawning the runner, so a failure reports a process exit rather than a field.
//! In process, the difference is a value.

use std::error::Error;

mod check_support;
mod common;
mod measurements;

use check_support::check;

/// The same protocol half the sample engine answers requests with, so this test composes what the published suite actually states rather than a second reading of it.
#[path = "../src/sample_engine/protocol.rs"]
mod protocol;

mod products;
mod published;
use protocol::{Unanswered, layout_json, parse_request, refusal_json};
use published::paragraphs;

#[test]
fn paragraph_checks_skip_documents_and_reject_unknown_protocols() -> Result<(), Box<dyn Error>> {
    let paragraph = include_str!("../suite.ndjson")
        .lines()
        .next()
        .ok_or("no paragraph")?;
    let document = r#"{"protocol":"jlreq.conformance.document/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"2.2.4/empty-continuous-flow-has-no-page-grid","rules":["2.2.4"],"request":{"blocks":[],"line_extent":40,"writing_mode":"horizontal-tb"},"expected":{"diagnostics":[],"grid":null,"lines":[],"spreads":[]}}"#;
    let expected = published::paragraphs_in(paragraph)?;
    check!(expected.len() == 1, "select one paragraph");
    for mixed in [
        format!("{document}\n{paragraph}"),
        format!("{paragraph}\n{document}"),
    ] {
        check!(
            published::paragraphs_in(&mixed)? == expected,
            "unexpected paragraph selection"
        );
    }
    let unknown = document.replace("document/1", "document/10");
    check!(
        published::paragraphs_in(&unknown).is_err(),
        "accepted an unknown protocol"
    );
    Ok(())
}

#[test]
fn every_published_paragraph_composes_a_sound_layout() -> Result<(), Box<dyn Error>> {
    let cases = paragraphs()?;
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
fn every_published_paragraph_matches_the_expected_response() -> Result<(), Box<dyn Error>> {
    let mut differences = Vec::new();
    for (id, request, expected) in paragraphs()? {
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
