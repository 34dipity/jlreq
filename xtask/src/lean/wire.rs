// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read the byte budgets before translating a chunk to the remaining capacities.

use super::center::{Error, definitions, primitives, required};
use super::{Entry, Tree};

const ROOT: &str = "crates/jlreq-conformance/src/sample_engine.rs";
const TRANSPORT: &str = "crates/jlreq-conformance/src/transport.rs";
const MODEL: &str = "proofs/lean/Jlreq/Wire.lean";

pub(super) fn check(tree: &Tree, entries: &[Entry]) -> Result<(), Error> {
    if !tree.paths.contains(ROOT) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    for (suffix, binding) in [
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
        validate_envelope(&envelope, false)?;
        let object = object(&envelope, "message")?;
        let id = string(object, "id")?;
        let request = object
            .get("request")
            .ok_or_else(|| "request is required".to_owned())?;
        let protocol = string(object, "protocol")?;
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
