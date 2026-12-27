// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Feed arbitrary and malformed NDJSON through the conformance protocol's validation.
//!
//! Each line of the input that parses as JSON is validated as both a protocol message and a suite case by the same `validation.rs` the runner and sample engine compile.
//! Validation must answer every value it is handed, however malformed, without a panic.

#![no_main]

mod entry;

use std::{hint::black_box, str};

#[clippy::msrv = "1.85"]
#[path = "../../crates/jlreq-conformance/src/protocol/mod.rs"]
mod protocol;

#[clippy::msrv = "1.85"]
#[path = "../../crates/jlreq-conformance/src/strict_json.rs"]
mod strict_json;

#[clippy::msrv = "1.85"]
#[path = "../../crates/jlreq-conformance/src/validation.rs"]
mod validation;

const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const MAX_CASES: usize = 200_000;

fn exercise(data: &[u8]) {
    for line in data.split(|byte| *byte == b'\n').take(MAX_CASES + 1) {
        if line.is_empty() || line.len() > MAX_MESSAGE_BYTES {
            continue;
        }
        let Ok(text) = str::from_utf8(line) else {
            continue;
        };
        let Ok(value) = strict_json::parse_json(text) else {
            continue;
        };
        black_box(validation::validate_envelope(&value, false).is_ok());
        black_box(validation::validate_envelope(&value, true).is_ok());
    }
}
