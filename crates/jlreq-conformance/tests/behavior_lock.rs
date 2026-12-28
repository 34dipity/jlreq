// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lock the sample engine's answers to the published suite.
//!
//! For paragraphs, record the response, the full layout or refusal, and the decision trace.
//! For documents, record the response bytes after checking the complete answer.
//! Each document can contain several paragraphs.
//! The facade lock in `crates/jlreq/tests/behavior_lock.rs` covers the rest of the corpus.
//! Only the conformance crate can use `serde_json` to read the suite.
//!
//! To adopt an intended change, run with `JLREQ_BLESS=1`, read which cases moved, and say in the commit message why they did.

use std::collections::BTreeMap;
use std::error::Error;
use std::io;
use std::path::Path;

use jlreq_core::trace::{Categories, Trace};
use serde_json::Value;

mod check_support;
mod child_process;
mod common;
mod lock_support;

use check_support::check;

#[path = "../src/sample_engine/protocol.rs"]
mod protocol;

mod published;
use lock::Record;
use lock_support as lock;
use protocol::{Unanswered, layout_json, parse_request, refusal_json};
use published::paragraphs;

/// Where this half of the lock lives, relative to this crate.
const LOCK: &str = "tests/behavior.lock";

/// Record the sample response and the corresponding core trace.
fn answer(request: &Value) -> serde_json::Result<Record> {
    let mut record = Record::new();
    let (paragraph, style) = match parse_request(request) {
        Ok(parsed) => parsed,
        Err(Unanswered::Refused { code, range }) => {
            record.label("response");
            record.text(&serde_json::to_string(&refusal_json(code, &range))?);
            return Ok(record);
        },
        Err(Unanswered::Invalid(refusal)) => {
            record.label("request-refused");
            record.text(&refusal.to_string());
            return Ok(record);
        },
    };
    match jlreq_core::compose(&paragraph, &style) {
        Ok(layout) => {
            record.label("response");
            record.text(&serde_json::to_string(&layout_json(&layout))?);
            lock::core_layout(&mut record, &layout);
        },
        Err(error) => {
            record.label("engine-refused");
            record.text(&format!("{}: {}", error.code(), error));
            lock::core_refusal(&mut record, &error);
        },
    }
    let mut trace = Trace::with_categories(Categories::ALL);
    let traced = jlreq_core::compose_traced(&paragraph, &style, &mut trace);
    record.label("trace");
    record.flag(traced.is_ok());
    record.text(&trace.to_string());
    Ok(record)
}

fn record_documents(
    suite: &str,
    output: &str,
    digests: &mut BTreeMap<String, String>,
) -> io::Result<()> {
    let mut replies = output.lines();
    for row in suite.lines().filter(|line| !line.trim().is_empty()) {
        let case = common::parse_json(row)?;
        let id = case
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| io::Error::other("missing case ID"))?;
        let line = replies
            .next()
            .ok_or_else(|| io::Error::other(format!("missing reply for {id}")))?;
        let reply =
            common::parse_json(line).map_err(|error| io::Error::other(format!("{id}: {error}")))?;
        for key in ["protocol", "spec", "id"] {
            if case
                .get(key)
                .is_none_or(|value| reply.get(key) != Some(value))
            {
                return Err(io::Error::other(format!("{id}: wrong {key}")));
            }
        }
        if case.get("protocol").and_then(Value::as_str) == Some("jlreq.conformance.document/1") {
            if case
                .get("expected")
                .is_none_or(|value| reply.get("response") != Some(value))
            {
                return Err(io::Error::other(format!(
                    "{id}: unexpected document response"
                )));
            }
            let mut record = Record::new();
            record.label("response");
            record.text(line);
            if digests
                .insert(format!("suite/{id}"), record.digest())
                .is_some()
            {
                return Err(io::Error::other(format!("{id}: duplicate document")));
            }
        }
    }
    if replies.next().is_some() {
        return Err(io::Error::other("extra response"));
    }
    Ok(())
}

fn documents(file: &str, digests: &mut BTreeMap<String, String>) -> io::Result<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    let output = child_process::executable(Path::new(env!("CARGO_BIN_EXE_jlreq-sample-engine")))
        .stdin(std::fs::File::open(&path)?)
        .output()?;
    if !output.status.success() || !output.stderr.is_empty() {
        let message = std::str::from_utf8(&output.stderr).map_err(io::Error::other)?;
        return Err(io::Error::other(format!(
            "{file}: {}: {message}",
            output.status
        )));
    }
    record_documents(
        &std::fs::read_to_string(path)?,
        std::str::from_utf8(&output.stdout).map_err(io::Error::other)?,
        digests,
    )
}

#[test]
fn document_digests_require_one_matching_answer_per_case() -> Result<(), Box<dyn Error>> {
    let case = r#"{"protocol":"jlreq.conformance.document/1","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"2.2.4/empty-continuous-flow-has-no-page-grid","rules":["2.2.4"],"request":{"blocks":[],"line_extent":40,"writing_mode":"horizontal-tb"},"expected":{"diagnostics":[],"grid":null,"lines":[],"spreads":[]}}"#;
    let answer = r#"{"id":"2.2.4/empty-continuous-flow-has-no-page-grid","protocol":"jlreq.conformance.document/1","spec":"jlreq-2020-08-11+unicode-17.0.0","response":{"diagnostics":[],"grid":null,"lines":[],"spreads":[]}}"#;
    let mut digests = BTreeMap::new();
    record_documents(case, answer, &mut digests)?;
    check!(digests.len() == 1, "missing digest");
    check!(
        record_documents(case, answer, &mut digests).is_err(),
        "duplicate"
    );
    let malformed = record_documents(case, "{", &mut BTreeMap::new());
    check!(
        malformed.is_err_and(|error| {
            error
                .to_string()
                .contains("2.2.4/empty-continuous-flow-has-no-page-grid")
        }),
        "missing document ID for a malformed reply"
    );
    for changed in [
        String::new(),
        format!("{answer}\n{answer}"),
        answer.replace("2.2.4", "2.2.5"),
        answer.replace("document/1", "paragraph/1"),
        answer.replace("17.0.0", "18.0.0"),
        answer.replace(r#""id":"#, r#""identifier":"#),
        answer.replace("null", "{}"),
    ] {
        check!(
            record_documents(case, &changed, &mut BTreeMap::new()).is_err(),
            "invalid response accepted"
        );
    }
    Ok(())
}

#[test]
#[ignore = "just conform-documents runs the search budget case in release mode"]
fn document_limits_match_the_recorded_engine_responses() -> Result<(), Box<dyn Error>> {
    let mut digests = BTreeMap::new();
    documents("document-limits.ndjson", &mut digests)?;
    check!(digests.len() == 21, "expected all 21 document limit cases");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/document-limits.lock");
    lock::hold(&path, &digests, &[])?;
    Ok(())
}

/// Every published case answers what it answered when the lock was last blessed.
#[test]
fn every_published_case_answers_as_it_did() -> Result<(), Box<dyn Error>> {
    let cases = paragraphs()?;
    check!(cases.len() > 80, "the built-in suite is present");
    let mut digests = BTreeMap::new();
    for (id, request, _) in &cases {
        let digest = answer(request)?.digest();
        if digests.insert(format!("suite/{id}"), digest).is_some() {
            return Err(format!("the suite states the case {id} twice").into());
        }
    }
    documents("suite.ndjson", &mut digests)?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(LOCK);
    match lock::hold(&path, &digests, &[]) {
        Ok(summary) => {
            println!("behavior lock (conformance half): {summary}");
            Ok(())
        },
        Err(report) => Err(report.into()),
    }
}
