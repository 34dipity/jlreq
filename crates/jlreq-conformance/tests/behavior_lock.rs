// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The conformance half of the behavior lock: every published case, answered as the sample engine answers it, held to `tests/behavior.lock`.
//!
//! The runner compares each case's response with the `expected` block the suite states, and that block states only what the protocol carries.
//! This records more: the exact response bytes the sample engine writes, a layout or a refusal it answers in band, or the refusal it prints when it answers nothing, and then, for a layout, everything the core layout states through its own accessors, and the full decision trace of the case.
//! A refactoring that leaves every case's protocol answer alone but moves a diagnostic message, a rendering, or the order in which the search weighed two candidates moves a digest here.
//!
//! The facade half, in `crates/jlreq/tests/behavior_lock.rs`, holds the rest of the corpus and says what that is; this half is here because reading the suite takes `serde_json`, which only this crate may depend on (`xtask purity`).
//! A request is read by `src/sample_engine/protocol.rs` itself, declared here as a module the way the sample engine and `tests/suite_soundness.rs` declare it, so a case means exactly what it means to the published engine rather than to a second reading of the protocol.
//!
//! To adopt an intended change, run with `JLREQ_BLESS=1`, read which cases moved, and say in the commit message why they did.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

use jlreq_core::trace::{Categories, Trace};
use serde_json::Value;

mod check_support;
mod common;
mod lock_support;

use check_support::check;

#[path = "../src/sample_engine/protocol.rs"]
mod protocol;

use common::parse_json;
use lock::Record;
use lock_support as lock;
use protocol::{Unanswered, layout_json, parse_request, refusal_json};

/// The published suite, one case per line.
const SUITE: &str = include_str!("../suite.ndjson");

/// Where this half of the lock lives, relative to this crate.
const LOCK: &str = "tests/behavior.lock";

/// Every case of the suite, as `(id, request)`.
fn cases() -> Result<Vec<(String, Value)>, Box<dyn Error>> {
    let mut cases = Vec::new();
    for line in SUITE.lines().filter(|line| !line.trim().is_empty()) {
        let case = parse_json(line)?;
        let id = case["id"]
            .as_str()
            .ok_or("a published case has no string id")?
            .to_owned();
        cases.push((id, case["request"].clone()));
    }
    Ok(cases)
}

/// What the sample engine answers one request, and everything the core says about it besides.
fn answer(request: &Value) -> Result<Record, Box<dyn Error>> {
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

/// Every published case answers what it answered when the lock was last blessed.
#[test]
fn every_published_case_answers_as_it_did() -> Result<(), Box<dyn Error>> {
    let cases = cases()?;
    check!(cases.len() > 80, "the built-in suite is present");
    let mut digests = BTreeMap::new();
    for (id, request) in &cases {
        let digest = answer(request)?.digest();
        if digests.insert(format!("suite/{id}"), digest).is_some() {
            return Err(format!("the suite states the case {id} twice").into());
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(LOCK);
    match lock::hold(&path, &digests, &[]) {
        Ok(summary) => {
            println!("behavior lock (conformance half): {summary}");
            Ok(())
        },
        Err(report) => Err(report.into()),
    }
}
