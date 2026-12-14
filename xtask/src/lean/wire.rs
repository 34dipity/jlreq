// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read the byte budgets before translating a chunk to the remaining capacities.

use super::center::{Error, definitions, primitives, required};
use super::{Entry, Tree};
use crate::syntax;

const ROOT: &str = "crates/jlreq-conformance/src/sample_engine.rs";
const TRANSPORT: &str = "crates/jlreq-conformance/src/transport.rs";
const JSON: &str = "crates/jlreq-conformance/src/strict_json.rs";
const MODEL: &str = "proofs/lean/Jlreq/Wire.lean";

pub(super) fn check(tree: &Tree, entries: &[Entry]) -> Result<(), Error> {
    if !tree.paths.contains(ROOT) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    for (suffix, binding) in [
        ("fresh_rules", "validate_rules"),
        ("suite_priority", "request_header"),
        ("identity_exact", "envelope_identity"),
        ("header_priority", "request_header"),
        ("failure_index", "request_header"),
        ("token_range", "number_syntax"),
        ("token_zero", "check_numbers"),
        ("number_priority", "parse_json"),
        ("repeated_exact", "visit_map"),
        ("key_scope", "parse_json"),
        ("syntax_first", "parse_json"),
        ("read_chunks", "run_stream"),
        ("stream_partition", "run"),
        ("stream_error", "run_stream"),
        ("charge_first", "account_chunk"),
        ("charge_split", "append_limited_line"),
    ] {
        let name = format!("Jlreq.Wire.{suffix}");
        if !entries
            .iter()
            .any(|entry| entry.name == name && entry.rust == binding)
        {
            return Err(Error::Missing(name));
        }
    }
    request_fields(tree)?;
    decoded_keys(tree)?;
    let reader = required(tree, TRANSPORT)?;
    primitives(required(tree, ROOT)?, ENTRY)?;
    definitions(tree, MODEL, "Wire", STREAM)?;
    for (rust, lean) in [("<", "<"), ("<=", "≤"), (">", ">"), (">=", "≥")] {
        if primitives(reader, &READER.replace("ORDER", rust)).is_ok() {
            return definitions(tree, MODEL, "Wire", &CAPACITY.replace("ORDER", lean));
        }
    }
    Err(Error::Unsupported("input framing or byte budgets"))
}

const CAPACITY: &str = "def charge : Capacity → Nat → Nat → Capacity
  | .inl failure, _, _ => .inl failure
  | .inr (line, stream), content, extra =>
    if content > line ∧ (¬ content + extra > stream ∨ line ORDER stream) then .inl true
    else if content + extra > stream then .inl false
    else .inr (line - content, stream - (content + extra))";

const READER: &str = r#"
use std::{fmt, io::BufRead};

pub(crate) fn decode_line(bytes: &[u8]) -> Result<Option<&str>, std::str::Utf8Error> {
    let line = std::str::from_utf8(bytes)?;
    Ok((!blank_line(bytes)).then_some(line))
}

fn blank_line(line: &[u8]) -> bool {
    line.iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkLimit {
    Total,
    Message,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LineLimits {
    pub(crate) message_bytes: usize,
    pub(crate) total_bytes: usize,
}

#[derive(Debug)]
pub(crate) struct LineBuffer<'a> {
    pub(crate) line: &'a mut Vec<u8>,
    pub(crate) total: &'a mut usize,
}

#[derive(Debug, Clone, Copy)]
struct ChunkCounts {
    line: usize,
    total: usize,
    content: usize,
    consumed: usize,
}

fn account_chunk(counts: ChunkCounts, limits: LineLimits) -> Result<usize, ChunkLimit> {
    let stream = limits.total_bytes.checked_sub(counts.total);
    let message = limits.message_bytes.checked_sub(counts.line);
    let over_stream = stream.is_none_or(|left| counts.consumed > left);
    let over_message = message.is_none_or(|left| counts.content > left);
    if over_message && (!over_stream || message ORDER stream) {
        return Err(ChunkLimit::Message);
    }
    if over_stream {
        return Err(ChunkLimit::Total);
    }
    counts
        .total
        .checked_add(counts.consumed)
        .ok_or(ChunkLimit::Total)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadError(String);

/// Read one bounded NDJSON line into reusable storage.
///
/// The returned boolean is false only when the reader reaches EOF before producing another line.
/// The byte counters include a consumed newline, as required by the conformance protocol's stream limits.
pub(crate) fn read_limited_line(
    reader: &mut dyn BufRead,
    buffer: LineBuffer<'_>,
    limits: LineLimits,
    stream_name: &str,
) -> Result<bool, ReadError> {
    buffer.line.clear();
    append_limited_line(reader, buffer, limits, stream_name)
}

pub(crate) fn append_limited_line(
    reader: &mut dyn BufRead,
    buffer: LineBuffer<'_>,
    limits: LineLimits,
    stream_name: &str,
) -> Result<bool, ReadError> {
    let LineBuffer { line, total } = buffer;
    loop {
        let available = reader
            .fill_buf()
            .map_err(|error| format!("could not read {stream_name}: {error}"))?;
        let Some(chunk) = available.split_inclusive(|byte| *byte == b'\n').next() else {
            return Ok(!line.is_empty());
        };
        let terminated = chunk.strip_suffix(b"\n");
        let bytes = terminated.unwrap_or(chunk);
        let complete = terminated.is_some();
        let consumed = chunk.len();
        *total = account_chunk(
            ChunkCounts {
                line: line.len(),
                total: *total,
                content: bytes.len(),
                consumed,
            },
            limits,
        )
        .map_err(|limit| match limit {
            ChunkLimit::Total => {
                format!(
                    "{stream_name} exceeds the {} byte total limit",
                    limits.total_bytes
                )
            },
            ChunkLimit::Message => {
                format!(
                    "{stream_name} message exceeds the {} byte line limit",
                    limits.message_bytes
                )
            },
        })?;
        line.extend_from_slice(bytes);
        reader.consume(consumed);
        if complete {
            return Ok(true);
        }
    }
}
"#;

const ENTRY: &str = r#"
mod strict_json;
mod transport;
mod validation;
use strict_json::parse_json;
use transport::{LineBuffer, LineLimits, ReadError, decode_line, read_limited_line};
use validation::{
    DOCUMENT_PROTOCOL, IdentityError, SPEC, ValidationError, envelope_identity, read_document,
    validate_envelope,
};
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const MAX_STREAM_BYTES: usize = 256 * 1024 * 1024;
const MAX_MESSAGES: usize = 200_000;
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("jlreq: {error}");
            ExitCode::from(2)
        },
    }
}

fn run() -> Result<(), RunError> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    run_stream(&mut input, &mut output, MAX_MESSAGES)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvelopeError {
    Object,
    Identity(IdentityError),
    MissingRequest,
    Body,
    ExtraField,
    Metadata,
    Rules,
    Expected,
}

impl EnvelopeError {
    const fn message(self) -> &'static str {
        match self {
            Self::Object => "message must be an object",
            Self::Identity(IdentityError::Protocol) => "unsupported protocol",
            Self::Identity(IdentityError::Specification) => "unsupported specification",
            Self::Identity(IdentityError::Identifier) => "id must be a non-empty string",
            Self::MissingRequest => "request is required",
            Self::Body => "request must be an object",
            Self::ExtraField => "unexpected envelope field",
            Self::Metadata => "expected and rules must occur together",
            Self::Rules => "invalid suite rules",
            Self::Expected => "invalid expected response",
        }
    }
}

fn validate_recorded_document(request: &Value, expected: &Value) -> Result<(), ValidationError> {
    validation::validate_document_response(expected)?;
    let Ok(input) = read_document(request) else {
        return Ok(());
    };
    validation::expected_grid(input.grid, expected)
}

fn request_header(value: &Value) -> Result<(&str, &str, &Value), EnvelopeError> {
    let fields = value.as_object().ok_or(EnvelopeError::Object)?;
    let (protocol, id) = envelope_identity(
        fields.get("protocol").and_then(Value::as_str),
        fields.get("spec").and_then(Value::as_str),
        fields.get("id").and_then(Value::as_str),
    )
    .map_err(EnvelopeError::Identity)?;
    let request = fields.get("request").ok_or(EnvelopeError::MissingRequest)?;
    if !request.is_object() {
        return Err(EnvelopeError::Body);
    }
    if fields.keys().any(|name| {
        !matches!(
            name.as_str(),
            "protocol" | "spec" | "id" | "request" | "expected" | "rules"
        )
    }) {
        return Err(EnvelopeError::ExtraField);
    }
    if fields.contains_key("expected") != fields.contains_key("rules") {
        return Err(EnvelopeError::Metadata);
    }
    if let (Some(rules), Some(expected)) = (fields.get("rules"), fields.get("expected")) {
        if validation::validate_rules(rules).is_err() {
            return Err(EnvelopeError::Rules);
        }
        if (protocol == validation::PROTOCOL && validation::validate_response(expected).is_err())
            || (protocol == DOCUMENT_PROTOCOL
                && validate_recorded_document(request, expected).is_err())
        {
            return Err(EnvelopeError::Expected);
        }
    }
    Ok((protocol, id, request))
}

fn run_stream(
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    max_messages: usize,
) -> Result<(), RunError> {
    let mut total_bytes = 0_usize;
    let mut line = Vec::new();
    let mut line_number = 0_usize;
    let mut message_count = 0_usize;
    loop {
        let previous_total = total_bytes;
        if !read_limited_line(
            input,
            LineBuffer {
                line: &mut line,
                total: &mut total_bytes,
            },
            LineLimits {
                message_bytes: MAX_MESSAGE_BYTES,
                total_bytes: MAX_STREAM_BYTES,
            },
            "input",
        )? {
            break;
        }
        if total_bytes == previous_total {
            return Err("input reader made no progress".into());
        }
        line_number = line_number
            .checked_add(1)
            .ok_or("input line count overflow")?;
        let line = match decode_line(&line) {
            Ok(Some(message)) => message,
            Ok(None) => continue,
            Err(_) => return Err(RunError::InvalidUtf8 { line: line_number }),
        };
        message_count = message_count
            .checked_add(1)
            .filter(|count| *count <= max_messages)
            .ok_or_else(|| format!("input exceeds the {max_messages} message limit"))?;
        let envelope: Value = parse_json(line).map_err(|error| {
            if error.is_data() {
                format!("line {line_number}: {error}")
            } else {
                format!("line {line_number}: invalid JSON")
            }
        })?;
        let (protocol, id, request) = request_header(&envelope)
            .map_err(|reason| format!("line {line_number}: {}", reason.message()))?;
        validate_envelope(&envelope, false)?;
        let response = if protocol == DOCUMENT_PROTOCOL {
            document_response(request)?
        } else {
            paragraph_response(request)?
        };
        serde_json::to_writer(
            &mut *output,
            &json!({
                "protocol": protocol,
                "spec": SPEC,
                "id": id,
                "response": response,
            }),
        )
        .map_err(|error| format!("could not encode response {id:?}: {error}"))?;
        output
            .write_all(b"\n")
            .and_then(|()| output.flush())
            .map_err(|error| format!("could not write response {id:?}: {error}"))?;
    }
    Ok(())
}
"#;

const STREAM: &str = r#"def blank (bytes : List UInt8) : Bool :=
  bytes.all fun b => b == 32 || b == 9 || b == 10 || b == 13

def decode (bytes : ByteArray) : Option (List Char) :=
  bytes.utf8Decode?.map Array.toList

def diagnostic (message : String) : List UInt8 :=
  ("jlreq: " ++ message ++ "\n").toUTF8.data.toList

def stop (s : Reader) (message : String) : Reader :=
  { s with error := some (diagnostic message) }

def dispatch (answer : Handler) (s : Reader) : Reader :=
  let raw := s.bytes.reverse
  let next := { s with bytes := [], number := s.number + 1 }
  match decode ⟨raw.toArray⟩ with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if blank raw then next
    else if s.messages = 0 then stop s "input exceeds the 200000 message limit"
    else match answer s.number chars with
      | .inl failure => { s with error := some failure }
      | .inr line => { next with messages := s.messages - 1, replies := line :: s.replies }

def byteStep (answer : Handler) (s : Reader) (byte : UInt8) : Reader :=
  if s.error.isSome then s
  else if s.stream = 0 then stop s "input exceeds the 268435456 byte total limit"
  else
    let charged := { s with stream := s.stream - 1 }
    if byte = 10 then dispatch answer charged
    else if s.bytes.length = 1048576 then stop s "input message exceeds the 1048576 byte line limit"
    else { charged with bytes := byte :: s.bytes }

def feed (answer : Handler) (s : Reader) (input : List UInt8) : Reader :=
  input.foldl (byteStep answer) s

def close (answer : Handler) (s : Reader) : List (List UInt8) × List UInt8 × Nat :=
  let last := if s.error.isSome || s.bytes.isEmpty then s else dispatch answer s
  match last.error with
  | none => (last.replies.reverse, [], 0)
  | some failure => (last.replies.reverse, failure, 2)

def readStream (answer : Handler) (chunks : List (List UInt8)) :
    List (List UInt8) × List UInt8 × Nat :=
  close answer (chunks.foldl (feed answer) ⟨268435456, 200000, 1, [], [], none⟩)"#;

fn request_fields(tree: &Tree) -> Result<(), Error> {
    let production = required(tree, "crates/jlreq-conformance/src/validation.rs")?;
    primitives(production, IDENTITY)?;
    suite_fields(tree, production)?;
    let core = required(tree, "crates/jlreq-core/src/lib.rs")?;
    let parsed = syntax::parse_file(core).map_err(|error| Error::Syntax(error.to_string()))?;
    let mut items = parsed.items.into_iter().filter_map(|item| {
        let syn::Item::Const(item) = item else {
            return None;
        };
        (item.ident == "SPECIFICATION").then_some(item)
    });
    let (Some(mut spec), None) = (items.next(), items.next()) else {
        return Err(Error::Missing("SPECIFICATION".to_owned()));
    };
    spec.attrs.retain(|attr| !attr.path().is_ident("doc"));
    let syn::Expr::Lit(literal) = spec.expr.as_ref() else {
        return Err(Error::Unsupported("specification identifier"));
    };
    let syn::Lit::Str(revision) = &literal.lit else {
        return Err(Error::Unsupported("specification string"));
    };
    if !spec.attrs.is_empty()
        || !revision
            .value()
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-'))
    {
        return Err(Error::Unsupported("conditional specification identifier"));
    }
    definitions(
        tree,
        MODEL,
        "Wire",
        &HEADER.replace("SPEC_REVISION", &revision.value()),
    )
}

fn suite_fields(tree: &Tree, production: &str) -> Result<(), Error> {
    for (guard, predicate) in [
        ("!insert(rule)", "!seen.contains label"),
        ("insert(rule)", "seen.contains label"),
    ] {
        if primitives(production, &SUITE_RULES.replace("REPEATED", guard)).is_ok() {
            return definitions(tree, MODEL, "Wire", &LABELS.replace("FRESH", predicate));
        }
    }
    Err(Error::Unsupported("suite metadata validation"))
}

const LABELS: &str = "def freshRules : List String → List String → Bool
  | _, [] => true
  | seen, label :: rest =>
    decide (0 < label.length) && FRESH && freshRules (label :: seen) rest

def suiteFault (labels : List String) (validResponse : Bool) : Option Nat :=
  if labels.isEmpty || !freshRules [] labels then some 0
  else if !validResponse then some 1
  else none";

const SUITE_RULES: &str = r#"use std::collections::BTreeSet;
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RuleError<'a> {
    InvalidName,
    Repeated(&'a str),
}
/// The codes a `refusal` response may carry: the refusals a published reading makes the answer to a request, which `docs/decisions/construct-break-refusal.md` is the one of.
const REFUSAL_CODES: &[&str] = &["input.break-inside-construct"];
pub(crate) fn unique_rules<'a>(
    rules: impl Iterator<Item = Option<&'a str>>,
    mut insert: impl FnMut(&'a str) -> bool,
) -> Result<(), RuleError<'a>> {
    for label in rules {
        let rule = label
            .filter(|rule| !rule.is_empty())
            .ok_or(RuleError::InvalidName)?;
        if REPEATED {
            return Err(RuleError::Repeated(rule));
        }
    }
    Ok(())
}

pub(crate) fn validate_rules(value: &Value) -> Result<(), ValidationError> {
    let rules = array(value, "suite rules")?;
    if rules.is_empty() {
        return Err("suite rules must not be empty".into());
    }
    let mut seen = BTreeSet::new();
    match unique_rules(rules.iter().map(Value::as_str), |rule| seen.insert(rule)) {
        Ok(()) => Ok(()),
        Err(RuleError::InvalidName) => Err("each suite rule must be a non-empty string".into()),
        Err(RuleError::Repeated(rule)) => Err(format!("suite rule {rule:?} is repeated").into()),
    }
}

/// A response body: a layout, which is its `lines` and `diagnostics`, or a `refusal` and nothing beside it.
///
/// A refusal holds one of [`REFUSAL_CODES`] and the byte range it refuses, which is empty when it names one offset.
pub(crate) fn validate_response(value: &Value) -> Result<(), ValidationError> {
    let response = object(value, "response")?;
    if let Some(body) = response.get("refusal") {
        only_fields(response, &["refusal"], "refusal response")?;
        let refusal = object(body, "refusal")?;
        only_fields(refusal, &["code", "range"], "refusal")?;
        enum_string(refusal.get("code"), "refusal code", REFUSAL_CODES)?;
        let (start, end) = offset_pair(required(refusal, "range")?, "refusal range")?;
        if start > end {
            return Err("refusal range must be ordered".into());
        }
        return Ok(());
    }
    only_fields(response, &["lines", "diagnostics"], "response")?;
    for line in array(required(response, "lines")?, "lines")? {
        validate_line(line)?;
    }
    for diagnostic in array(required(response, "diagnostics")?, "diagnostics")? {
        validate_diagnostic(diagnostic)?;
    }
    Ok(())
}

fn validate_attachment(value: &Value) -> Result<(), ValidationError> {
    let attachment = object(value, "attachment")?;
    only_fields(
        attachment,
        &[
            "construct",
            "range",
            "inline",
            "block",
            "advance",
            "size",
            "writing_mode",
            "transform",
            "symbol",
        ],
        "attachment",
    )?;
    offset(attachment.get("construct"), "attachment construct ordinal")?;
    let symbol = required(attachment, "symbol")?;
    if symbol.is_null() {
        range(required(attachment, "range")?, "attachment range")?;
    } else {
        let (start, end) = offset_pair(required(attachment, "range")?, "attachment range")?;
        if start != end {
            return Err("a repeated-symbol attachment has an empty shaped range".into());
        }
        one_char(Some(symbol), "attachment symbol")?;
    }
    i32_value(attachment.get("inline"), "attachment inline")?;
    i32_value(attachment.get("block"), "attachment block")?;
    non_negative_i32(attachment.get("advance"), "attachment advance")?;
    validate_size(required(attachment, "size")?)?;
    writing_mode(attachment.get("writing_mode"))?;
    transform(attachment.get("transform"))?;
    Ok(())
}

fn validate_diagnostic(value: &Value) -> Result<(), ValidationError> {
    let diagnostic = object(value, "diagnostic")?;
    only_fields(
        diagnostic,
        &["code", "severity", "range", "jlreq"],
        "diagnostic",
    )?;
    non_empty_string(diagnostic.get("code"), "diagnostic code")?;
    enum_string(
        diagnostic.get("severity"),
        "diagnostic severity",
        &["info", "warning", "error"],
    )?;
    match diagnostic.get("range") {
        Some(range_value) if range_value.is_null() => {},
        Some(range_value) => {
            range(range_value, "diagnostic range")?;
        },
        None => return Err("diagnostic range is required (and may be null)".into()),
    }
    non_empty_string(diagnostic.get("jlreq"), "diagnostic jlreq reference")?;
    Ok(())
}

fn range(value: &Value, name: &str) -> Result<(usize, usize), ValidationError> {
    let (start, end) = offset_pair(value, name)?;
    if start >= end {
        return Err(format!("{name} must be non-empty and ordered").into());
    }
    Ok((start, end))
}"#;

const IDENTITY: &str = r#"pub(crate) const PROTOCOL: &str = "jlreq.conformance/1";
pub(crate) const DOCUMENT_PROTOCOL: &str = "jlreq.conformance/2";
pub(crate) const SPEC: &str = jlreq_core::SPECIFICATION;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IdentityError {
    Protocol,
    Specification,
    Identifier,
}

pub(crate) fn envelope_identity<'a>(
    protocol: Option<&'a str>,
    specification: Option<&str>,
    id: Option<&'a str>,
) -> Result<(&'a str, &'a str), IdentityError> {
    let version = protocol
        .filter(|value| matches!(*value, PROTOCOL | DOCUMENT_PROTOCOL))
        .ok_or(IdentityError::Protocol)?;
    if specification != Some(SPEC) {
        return Err(IdentityError::Specification);
    }
    let name = id
        .filter(|value| !value.is_empty())
        .ok_or(IdentityError::Identifier)?;
    Ok((version, name))
}"#;

const HEADER: &str = r#"def paragraphProtocol : String := "jlreq.conformance/1"

def documentProtocol : String := "jlreq.conformance/2"

def specRevision : String := "SPEC_REVISION"

def acceptIdentity (version revision name : Option String) : Option (String × String) :=
  match version, name with
  | some v, some n =>
    if (v == paragraphProtocol || v == documentProtocol) &&
       revision == some specRevision && n.length > 0 then some (v, n)
    else none
  | _, _ => none

def headerFault (object version revision name present body closed expected rules : Bool) :
    Option Nat :=
  if !object then some 0
  else if !version then some 1
  else if !revision then some 2
  else if !name then some 3
  else if !present then some 4
  else if !body then some 5
  else if !closed then some 6
  else if expected != rules then some 7
  else none

def earliest : List Bool → Option Nat
  | [] => none
  | false :: _ => some 0
  | true :: tail => (earliest tail).map Nat.succ"#;

fn decoded_keys(tree: &Tree) -> Result<(), Error> {
    let parse =
        |text: &str| syntax::parse_file(text).map_err(|error| Error::Syntax(error.to_string()));
    let production = parse(required(tree, JSON)?)?;
    for (width, limit) in [("i64", "9223372036854775808"), ("i32", "2147483648")] {
        let grammar = JSON_READER.replace("INTEGER", width);
        for (flag, marked) in [("true", "rest.contains name"), ("false", "false")] {
            if production == parse(&grammar.replace("FLAG", flag))? {
                definitions(tree, MODEL, "Wire", &NUMBERS.replace("LIMIT", limit))?;
                return definitions(tree, MODEL, "Wire", &KEYS.replace("MATCHED", marked));
            }
        }
    }
    Err(Error::Unsupported("JSON reader, numbers or key check"))
}

const NUMBERS: &str = "def integerToken (negative : Bool) (magnitude : Nat) (fraction power : Bool) : Option Int :=
  if fraction || power then none
  else if magnitude < LIMIT ∨ (negative ∧ magnitude = LIMIT) then
    some (if negative then -(magnitude : Int) else (magnitude : Int))
  else none

def numberStatus (complete : Bool) (objects : List (List (List Char))) (outside : Bool) : Option Nat :=
  match jsonFault complete objects with
  | some false => some 0
  | some true => some 1
  | none => if outside then some 2 else none";

const KEYS: &str = "def repeated : List (List Char) → Bool
  | [] => false
  | name :: rest => MATCHED || repeated rest

def jsonFault (complete : Bool) (objects : List (List (List Char))) : Option Bool :=
  if complete then
    if objects.any repeated then some true else none
  else some false";

const JSON_READER: &str = r#"
use std::{cell::Cell, fmt};

use serde::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value, map::Entry};

pub(crate) fn parse_json(source: &str) -> Result<Value, serde_json::Error> {
    let (text, outside) = check_numbers(source);
    let mut deserializer = serde_json::Deserializer::from_str(&text);
    let repeated = Cell::new(false);
    let value = StrictValue(&repeated).deserialize(&mut deserializer)?;
    deserializer.end()?;
    if repeated.get() {
        return Err(serde_json::Error::custom(
            "object key appears more than once",
        ));
    }
    if outside {
        return Err(serde_json::Error::custom("expected a protocol integer"));
    }
    Ok(value)
}

fn after_digits(input: &[u8]) -> Option<&[u8]> {
    let mut rest = input;
    while let [b'0'..=b'9', tail @ ..] = rest {
        rest = tail;
    }
    (rest.len() < input.len()).then_some(rest)
}

pub(super) fn number_syntax(token: &[u8]) -> bool {
    let digits = match token {
        [b'-', rest @ ..] => rest,
        _ => token,
    };
    let mut rest = if let [b'0', tail @ ..] = digits {
        tail
    } else if let Some(end) = after_digits(digits) {
        end
    } else {
        return false;
    };
    if let [b'.', decimal @ ..] = rest {
        let Some(end) = after_digits(decimal) else {
            return false;
        };
        rest = end;
    }
    if let [b'e' | b'E', exponent @ ..] = rest {
        let magnitude = match exponent {
            [b'+' | b'-', tail @ ..] => tail,
            _ => exponent,
        };
        return matches!(after_digits(magnitude), Some([]));
    }
    rest.is_empty()
}

fn copy_quoted(input: &mut std::iter::Peekable<std::str::Chars<'_>>, text: &mut String) {
    text.push('"');
    while let Some(c) = input.next() {
        text.push(c);
        if c == '"' {
            break;
        }
        if c == '\\'
            && let Some(escape) = input.next()
        {
            text.push(escape);
        }
    }
}

/// Keep nonintegers out of floating point conversion while checking the rest of the text.
fn check_numbers(source: &str) -> (String, bool) {
    let mut text = String::with_capacity(source.len());
    let mut input = source.chars().peekable();
    let mut token = String::new();
    let mut outside = false;
    while let Some(c) = input.next() {
        match c {
            '"' => copy_quoted(&mut input, &mut text),
            '-' | '0'..='9' => {
                token.clear();
                token.push(c);
                while let Some(next) =
                    input.next_if(|ch| matches!(ch, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'))
                {
                    token.push(next);
                }
                if token == "-0" {
                    text.push('0');
                } else if token.parse::<INTEGER>().is_err() && number_syntax(token.as_bytes()) {
                    outside = true;
                    text.push('0');
                } else {
                    text.push_str(&token);
                }
            },
            _ => text.push(c),
        }
    }
    (text, outside)
}

#[derive(Debug, Clone, Copy)]
struct StrictValue<'a>(&'a Cell<bool>);

impl<'de> DeserializeSeed<'de> for StrictValue<'_> {
    type Value = Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for StrictValue<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("one JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(Value::Number(Number::from(value)))
    }

    fn visit_i128<E>(self, value: i128) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Number::from_i128(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("integer is outside JSON's exact range"))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(Value::Number(Number::from(value)))
    }

    fn visit_u128<E>(self, value: u128) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Number::from_u128(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("integer is outside JSON's exact range"))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("number is not finite"))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(Value::String(value))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(Value::Null)
    }

    fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        self.deserialize(deserializer)
    }

    fn visit_newtype_struct<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        self.deserialize(deserializer)
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element_seed(self)? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }

    fn visit_map<A>(self, mut members: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut object = Map::new();
        while let Some(name) = members.next_key::<String>()? {
            let value = members.next_value_seed(self)?;
            match object.entry(name) {
                Entry::Vacant(entry) => {
                    entry.insert(value);
                },
                Entry::Occupied(_) => self.0.set(FLAG),
            }
        }
        Ok(Value::Object(object))
    }
}
"#;
