// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cross each observable rule's line measure with both writing modes.

use std::io;

use serde_json::Value;

use super::measurements;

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

fn exercise(selected: &str) -> io::Result<()> {
    measurements::exercise(selected, |probes| {
        probes.iter().map(|probe| answer(&probe.request)).collect()
    })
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
