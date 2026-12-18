// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reading a suite or a message stream: bounded lines, the envelope every message carries, and the cases a run compares against.

use std::{
    collections::BTreeSet,
    fs,
    io::{self, BufRead, BufReader, Cursor},
    path::Path,
};

use serde_json::Value;

use crate::BUILTIN_SUITE;
use crate::runner::{RunnerError, cli::Options};
use crate::strict_json::parse_json;
use crate::transport::{LineBuffer, LineLimits, decode_line, read_limited_line};
pub(crate) use crate::validation::validate_envelope;
#[cfg(test)]
pub(crate) use crate::validation::{required_string, validate_rules};

#[derive(Debug, Clone)]
pub(crate) struct Case {
    pub(crate) protocol: &'static str,
    pub(crate) id: String,
    pub(crate) request: Value,
    pub(crate) expected: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Envelope {
    SuiteCase,
    ProtocolMessage,
}

pub(crate) fn read_messages(
    path: Option<&str>,
    builtin_when_absent: bool,
    envelope: Envelope,
    options: &Options,
) -> Result<Vec<Value>, RunnerError> {
    let parse = |source: &mut dyn BufRead| parse_reader(source, envelope, options, "suite");
    match path {
        None if builtin_when_absent => parse(&mut Cursor::new(BUILTIN_SUITE.as_bytes())),
        Some("-") | None => parse(&mut io::stdin().lock()),
        Some(path) => {
            let file = fs::File::open(Path::new(path))
                .map_err(|error| format!("could not open suite {path:?}: {error}"))?;
            parse(&mut BufReader::new(file))
        },
    }
}

fn parse_reader(
    reader: &mut dyn BufRead,
    envelope: Envelope,
    options: &Options,
    stream_name: &str,
) -> Result<Vec<Value>, RunnerError> {
    let mut messages = Vec::new();
    let mut line = Vec::new();
    let mut total = 0_usize;
    let mut line_number = 0_usize;
    let mut previous_total = 0_usize;
    let mut read_next = true;
    while read_next
        && read_limited_line(
            reader,
            LineBuffer {
                line: &mut line,
                total: &mut total,
            },
            LineLimits {
                message_bytes: options.max_message_bytes,
                total_bytes: options.max_suite_bytes,
            },
            stream_name,
        )?
    {
        if total == previous_total {
            return Err(format!("{stream_name} reader made no progress").into());
        }
        read_next = crate::transport::has_line_feed(&line, previous_total, total);
        previous_total = total;
        line_number = line_number
            .checked_add(1)
            .ok_or("suite line count overflow")?;
        let Some(line) = decode_line(&line)
            .map_err(|error| format!("line {line_number}: input is not UTF-8: {error}"))?
        else {
            continue;
        };
        if messages.len() >= options.max_cases {
            return Err(format!(
                "{stream_name} exceeds the {} message limit",
                options.max_cases
            )
            .into());
        }
        let value: Value = parse_json(line)
            .map_err(|error| format!("line {line_number}: invalid JSON: {error}"))?;
        validate_envelope(&value, envelope == Envelope::SuiteCase)
            .map_err(|error| format!("line {line_number}: {error}"))?;
        messages.push(value);
    }
    if messages.is_empty() {
        return Err("the NDJSON stream contains no messages".into());
    }
    Ok(messages)
}

pub(crate) fn read_cases(
    path: Option<&str>,
    builtin_when_absent: bool,
    options: &Options,
) -> Result<Vec<Case>, RunnerError> {
    let values = read_messages(path, builtin_when_absent, Envelope::SuiteCase, options)?;
    cases_from_values(values)
}

fn cases_from_values(values: Vec<Value>) -> Result<Vec<Case>, RunnerError> {
    let mut seen = BTreeSet::new();
    values
        .into_iter()
        .map(|value| -> Result<Case, RunnerError> {
            let object = value
                .as_object()
                .ok_or_else(|| "validated case stopped being an object".to_owned())?;
            let id = object
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "validated case lost its id".to_owned())?
                .to_owned();
            if !seen.insert(id.clone()) {
                return Err(format!("suite case id {id:?} is repeated").into());
            }
            let request = object
                .get("request")
                .cloned()
                .ok_or_else(|| "validated case lost its request".to_owned())?;
            let expected = object
                .get("expected")
                .cloned()
                .ok_or_else(|| "validated case lost its expected response".to_owned())?;
            Ok(Case {
                protocol: match object.get("protocol").and_then(Value::as_str) {
                    Some(crate::validation::PROTOCOL) => crate::validation::PROTOCOL,
                    Some(crate::validation::DOCUMENT_PROTOCOL) => {
                        crate::validation::DOCUMENT_PROTOCOL
                    },
                    _ => return Err("validated case lost its protocol".into()),
                },
                id,
                request,
                expected,
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn parse_messages(input: &str, cases: bool) -> Result<Vec<Value>, RunnerError> {
    let mut reader = Cursor::new(input.as_bytes());
    let envelope = if cases {
        Envelope::SuiteCase
    } else {
        Envelope::ProtocolMessage
    };
    parse_reader(&mut reader, envelope, &Options::standard(), "NDJSON stream")
}

#[cfg(test)]
pub(crate) fn parse_cases(input: &str) -> Result<Vec<Case>, RunnerError> {
    cases_from_values(parse_messages(input, true)?)
}

#[test]
fn the_suite_reader_stops_on_the_first_empty_read() {
    struct End(Option<usize>);

    impl io::Read for End {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            self.0
                .take()
                .ok_or_else(|| io::Error::other("read suite after EOF"))
        }
    }

    let first = BUILTIN_SUITE.lines().next().expect("first case");
    for text in [first, &format!("{first}\n"), &format!("{first}\n ")] {
        let bytes = io::Read::chain(text.as_bytes(), End(Some(0)));
        let mut source = BufReader::new(bytes);
        let messages = parse_reader(
            &mut source,
            Envelope::SuiteCase,
            &Options::standard(),
            "suite",
        )
        .expect("last case");
        assert_eq!(messages.len(), 1);
    }
}
