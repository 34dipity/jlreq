// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::{fmt, io::BufRead};

#[cfg(kani)]
mod kani_laws;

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
    if over_message && (!over_stream || message < stream) {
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

impl From<String> for ReadError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A line feed counts toward the stream total and stays out of the line buffer.
pub(crate) fn has_line_feed(line: &[u8], before: usize, after: usize) -> bool {
    after
        .checked_sub(before)
        .is_some_and(|read| read > line.len())
}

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
