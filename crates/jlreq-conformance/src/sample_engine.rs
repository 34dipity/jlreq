// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reference implementation of the language-independent conformance protocol.

mod protocol;
mod strict_json;
mod transport;
mod validation;

/// The suite and behavior tests compile the same paragraph adapter.
#[path = "sample_engine/protocol.rs"]
mod paragraph;

mod footnotes;

use std::{
    fmt,
    io::{self, BufRead, Write},
    process::ExitCode,
};

use jlreq_core::PagePosition;
use paragraph::{RequestError, Unanswered, layout_json, parse_request, refusal_json};
use serde_json::{Value, json};
use strict_json::parse_json;
use transport::{LineBuffer, LineLimits, ReadError, decode_line, read_limited_line};
use validation::{
    DOCUMENT_PROTOCOL, IdentityError, SPEC, ValidationError, envelope_identity, read_document,
    validate_envelope,
};

const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const MAX_STREAM_BYTES: usize = 256 * 1024 * 1024;
const MAX_MESSAGES: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Eq)]
enum RunError {
    InvalidUtf8 { line: usize },
    Message(String),
    Read(ReadError),
    Request(RequestError),
    Validation(ValidationError),
}

impl From<String> for RunError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for RunError {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

impl From<RequestError> for RunError {
    fn from(error: RequestError) -> Self {
        Self::Request(error)
    }
}

impl From<ReadError> for RunError {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

impl From<ValidationError> for RunError {
    fn from(error: ValidationError) -> Self {
        Self::Validation(error)
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf8 { line } => write!(formatter, "line {line}: input is not UTF-8"),
            Self::Message(message) => formatter.write_str(message),
            Self::Read(error) => fmt::Display::fmt(error, formatter),
            Self::Request(error) => fmt::Display::fmt(error, formatter),
            Self::Validation(error) => fmt::Display::fmt(error, formatter),
        }
    }
}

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

fn compose_block(request: &Value) -> Result<jlreq_core::Layout, Unanswered> {
    let (paragraph, style) = parse_request(request)?;
    jlreq_core::compose(&paragraph, &style).map_err(|error| {
        if let Some((jlreq_core::CompositionResource::SearchTransitions, _, _)) =
            error.resource_limit()
        {
            Unanswered::Refused {
                code: error.code(),
                range: 0..paragraph.text().source().len(),
            }
        } else {
            format!("{}: {}", error.code(), error).into()
        }
    })
}

fn paragraph_response(request: &Value) -> Result<Value, RunError> {
    match compose_block(request) {
        Ok(layout) => Ok(layout_json(&layout)),
        Err(Unanswered::Refused { code, range }) => Ok(refusal_json(code, &range)),
        Err(Unanswered::Invalid(error)) => Err(error.into()),
    }
}

fn page_json(positions: &[PagePosition], cursor: &mut usize) -> Result<Value, RunError> {
    let page = positions.first().ok_or("empty page")?;
    let side = if page.is_left() { "left" } else { "right" };
    let mut columns = Vec::new();
    for rows in positions.chunk_by(|a, b| a.column() == b.column()) {
        let index = rows.first().ok_or("empty column")?.column();
        let start = *cursor;
        *cursor = start.checked_add(rows.len()).ok_or("too many lines")?;
        columns.push(json!({"index":index,"lines":[start, *cursor]}));
    }
    Ok(json!({"number":page.page(),"side":side,"columns":columns}))
}

fn spreads_json(positions: &[PagePosition]) -> Result<Vec<Value>, RunError> {
    let mut spreads = Vec::new();
    let mut cursor = 0_usize;
    let mut leaves = Vec::new();
    let mut next = 1_usize;
    for rows in positions.chunk_by(|a, b| a.page() == b.page()) {
        let position = rows.first().ok_or("empty page")?;
        for number in next..position.page() {
            let same_side = number % 2 == position.page() % 2;
            let side = if same_side == position.is_left() {
                "left"
            } else {
                "right"
            };
            let blank = json!({"number":number,"side":side,"columns":[]});
            leaves.push((number.div_euclid(2), blank));
        }
        leaves.push((position.spread(), page_json(rows, &mut cursor)?));
        next = position.page().checked_add(1).ok_or("too many pages")?;
    }
    for spread in leaves.chunk_by(|a, b| a.0 == b.0) {
        let (index, _) = spread.first().ok_or("empty spread")?;
        let pages = spread.iter().map(|(_, page)| page).collect::<Vec<_>>();
        spreads.push(json!({"index":index, "pages":pages}));
    }
    Ok(spreads)
}

fn position_rows(rows: &mut [Value], positions: &[PagePosition]) -> Result<(), RunError> {
    if rows.len() != positions.len() {
        return Err("unplaced document line".into());
    }
    for (item, position) in rows.iter_mut().zip(positions) {
        let (x, y) = position.origin().coordinates();
        let fields = item.as_object_mut().ok_or("invalid document line")?;
        fields.insert("page".to_owned(), Value::from(position.page()));
        fields.insert("column".to_owned(), Value::from(position.column()));
        fields.insert("x".to_owned(), Value::from(x));
        fields.insert("y".to_owned(), Value::from(y));
        let before = position.interlinear_before();
        if before.is_positive() {
            fields.insert("interlinear_before".to_owned(), Value::from(before.units()));
        }
    }
    Ok(())
}

fn label_json(
    text: &str,
    size: jlreq_core::Size,
    point: jlreq_core::PagePoint,
    position: jlreq_core::LabelPosition,
) -> Value {
    let writing = if position == jlreq_core::LabelPosition::ForeEdge {
        "vertical-rl"
    } else {
        "horizontal-tb"
    };
    let (x, y) = point.coordinates();
    json!({"text":text, "size":{"inline":size.inline().units(),"block":size.block().units()},
        "writing_mode":writing,"x":x,"y":y})
}

type PageObjects = std::collections::BTreeMap<u64, Vec<((i32, i32), jlreq_core::Size)>>;

fn page_objects(result: &Value) -> Result<PageObjects, RunError> {
    let mut objects = PageObjects::new();
    let lines = result
        .get("lines")
        .and_then(Value::as_array)
        .ok_or("missing page lines")?;
    for line in lines {
        let Some(item) = line.get("illustration").or_else(|| line.get("table")) else {
            continue;
        };
        let coord = |key: &str| {
            let n = line
                .get(key)
                .and_then(Value::as_i64)
                .ok_or("invalid object position")?;
            i32::try_from(n).map_err(|error| error.to_string())
        };
        let page = line
            .get("page")
            .and_then(Value::as_u64)
            .ok_or("missing object page")?;
        let size = validation::label_size(item.get("size").ok_or("missing object size")?)?;
        let size = measured_size(size)?;
        objects
            .entry(page)
            .or_default()
            .push(((coord("x")?, coord("y")?), size));
    }
    Ok(objects)
}

struct PreparedLabels<'a> {
    odd_head: Option<(&'a str, jlreq_core::Size)>,
    even_head: Option<(&'a str, jlreq_core::Size)>,
    folio: Option<jlreq_core::Size>,
    layouts: [jlreq_core::PageLabels; 2],
    edges: [jlreq_core::LabelPosition; 2],
    exceptions: [std::collections::BTreeSet<usize>; 3],
    objects: PageObjects,
}

fn label_leaf(
    page: &mut Value,
    (grid, mode): (jlreq_core::PageGrid, jlreq_core::WritingMode),
    plan: &PreparedLabels<'_>,
) -> Result<Option<(usize, &'static str)>, RunError> {
    let Some(first) = page.pointer("/columns/0/lines/0").and_then(Value::as_u64) else {
        return Ok(None);
    };
    let leaf = page.as_object_mut().ok_or("missing leaf")?;
    let number = leaf
        .get("number")
        .and_then(Value::as_u64)
        .ok_or("invalid page number")?;
    let PreparedLabels {
        odd_head,
        even_head,
        folio,
        layouts,
        edges,
        exceptions: [hidden_heads, hidden_numbers, centered_numbers],
        objects,
    } = plan;
    let adjacent: &[_] = objects.get(&number).map_or(&[], Vec::as_slice);
    let number = usize::try_from(number).map_err(|e| e.to_string())?;
    let [odd, even] = *layouts;
    let [header, mut footer] = *edges;
    let (head, mut labels) = if number % 2 == 0 {
        (*even_head, even)
    } else {
        (*odd_head, odd)
    };
    if hidden_heads.contains(&number) {
        labels = labels.without_running_head();
    }
    if hidden_numbers.contains(&number) {
        labels = labels.without_page_number();
    } else if centered_numbers.contains(&number) {
        footer = jlreq_core::LabelPosition::BottomCenter;
        labels = labels.with_positions(header, footer);
    }
    let positions = match grid.place_labels_around((mode, number), labels, adjacent) {
        Ok(placed) => placed,
        Err(error) => {
            return Ok(Some((
                usize::try_from(first).map_err(|e| e.to_string())?,
                error.code(),
            )));
        },
    };
    if let Some(((text, size), point)) = head.zip(positions.running_head()) {
        leaf.insert(
            "running_head".to_owned(),
            label_json(text, size, point, header),
        );
    }
    if let Some((size, point)) = folio.zip(positions.page_number()) {
        leaf.insert(
            "page_number".to_owned(),
            label_json(&number.to_string(), size, point, footer),
        );
    }
    Ok(None)
}

fn check_paragraphs(input: &validation::DocumentInput<'_>) -> Result<(), RunError> {
    let body = input.blocks.iter().map(|block| &block.paragraph);
    let notes = input.notes.iter().map(|note| &note.paragraph);
    for paragraph in body.chain(notes) {
        if let Err(Unanswered::Invalid(error)) = parse_request(paragraph) {
            return Err(error.into());
        }
    }
    Ok(())
}

fn measured_size(size: protocol::Size) -> Result<jlreq_core::Size, RunError> {
    Ok(jlreq_core::Size::new(
        jlreq_core::InlineExtent::from_units(size.inline),
        jlreq_core::BlockExtent::from_units(size.block),
    )?)
}

const fn measured_position(edge: protocol::LabelPosition) -> jlreq_core::LabelPosition {
    use protocol::LabelPosition;
    match edge {
        LabelPosition::TopOuter => jlreq_core::LabelPosition::TopOuter,
        LabelPosition::TopCenter => jlreq_core::LabelPosition::TopCenter,
        LabelPosition::BottomOuter => jlreq_core::LabelPosition::BottomOuter,
        LabelPosition::BottomCenter => jlreq_core::LabelPosition::BottomCenter,
        LabelPosition::ForeEdge => jlreq_core::LabelPosition::ForeEdge,
    }
}

fn prepare_labels<'a>(
    (heads, folio, style, exceptions): validation::LabelInput<'a>,
    result: &Value,
) -> Result<PreparedLabels<'a>, RunError> {
    let header = measured_position(style.header);
    let footer = measured_position(style.footer);
    let number = folio.map(measured_size).transpose()?;
    let read_head = |(text, size)| measured_size(size).map(|size| (text, size));
    let odd = heads.odd.map(read_head).transpose()?;
    let even = heads.even.map(read_head).transpose()?;
    let layouts = [odd, even].map(|head| {
        let mut layout = jlreq_core::PageLabels::new(head.map(|(_, size)| size), number)
            .with_positions(header, footer);
        if let Some(value) = style.gap {
            layout = layout.with_gap(jlreq_core::BlockExtent::from_units(value));
        }
        if let Some(inset) = style.outer_inset {
            layout = layout.with_inset(inset == protocol::OuterInset::OneEm);
        }
        if style.narrow {
            layout = layout.with_narrow_pair();
        }
        if style.allow_adjacent {
            layout = layout.allow_adjacent_numbers();
        }
        layout
    });
    Ok(PreparedLabels {
        odd_head: odd,
        even_head: even,
        folio: number,
        layouts,
        edges: [header, footer],
        exceptions,
        objects: page_objects(result)?,
    })
}

type PagePlacement = (jlreq_core::PageGrid, jlreq_core::WritingMode, (u16, u16));
type LayoutDocument<'a> = validation::DocumentInput<'a, PagePlacement>;

fn measured_area(band: protocol::ParallelArea) -> Result<jlreq_core::ParallelNoteArea, RunError> {
    use protocol::ParallelNoteEdge;
    let selected = match band.edge {
        ParallelNoteEdge::Head => jlreq_core::ParallelNoteEdge::Head,
        ParallelNoteEdge::Foot => jlreq_core::ParallelNoteEdge::Foot,
        ParallelNoteEdge::Right => jlreq_core::ParallelNoteEdge::Right,
        ParallelNoteEdge::ForeEdge => jlreq_core::ParallelNoteEdge::ForeEdge,
    };
    let mut area = jlreq_core::ParallelNoteArea::new(selected, band.cell, band.characters)?
        .with_line_gap(jlreq_core::BlockExtent::from_units(band.line_gap))?
        .with_note_gap(jlreq_core::BlockExtent::from_units(band.note_gap))?;
    if let Some(gap) = band.clearance {
        area = area.with_clearance(jlreq_core::InlineExtent::from_units(gap))?;
    }
    if band.spread {
        area = area.by_spread()?;
    }
    Ok(area)
}

fn measured_page(
    (page, direction, limits): validation::PageSettings,
) -> Result<PagePlacement, RunError> {
    let mode = match direction {
        protocol::WritingMode::HorizontalTb => jlreq_core::WritingMode::HorizontalTb,
        protocol::WritingMode::VerticalRl => jlreq_core::WritingMode::VerticalRl,
    };
    let body = page.metrics.body;
    let counts = jlreq_core::GridCounts {
        characters_per_line: body.counts.characters_per_line,
        lines_per_column: body.counts.lines_per_column,
        columns: body.counts.columns,
    };
    let grid = jlreq_core::PageGrid::new(body.em, counts)?;
    let mut grid = grid.with_gaps(
        jlreq_core::BlockExtent::from_units(body.line_gap),
        jlreq_core::InlineExtent::from_units(body.column_gap),
    )?;
    if let Some(band) = page.band {
        let area = measured_area(band)?;
        grid = grid.with_parallel_area(area)?;
    }
    Ok((grid, mode, limits))
}

fn checked_document(request: &Value) -> Result<LayoutDocument<'_>, RunError> {
    let input = read_document(request)?;
    check_paragraphs(&input)?;
    Ok(validation::DocumentInput {
        grid: input.grid.map(measured_page).transpose()?,
        labels: input.labels,
        blocks: input.blocks,
        notes: input.notes,
        figures: input.figures,
        tables: input.tables,
    })
}

fn document_response(request: &Value) -> Result<Value, RunError> {
    let mut input = checked_document(request)?;
    let labels = input.grid.zip(input.labels.take());
    let mut result = place_document(input)?;
    if let Some(((grid, mode, _), copy)) = labels.filter(|_| result.get("spreads").is_some()) {
        let plan = prepare_labels(copy, &result)?;
        let spreads = result
            .get_mut("spreads")
            .and_then(Value::as_array_mut)
            .ok_or("invalid spreads")?;
        for spread in spreads {
            let pages = spread
                .get_mut("pages")
                .and_then(Value::as_array_mut)
                .ok_or("missing spread pages")?;
            for leaf in pages {
                if let Some((first, code)) = label_leaf(leaf, (grid, mode), &plan)? {
                    let id = result
                        .get("lines")
                        .and_then(|rows| rows.get(first))
                        .and_then(|row| row.get("block_id"))
                        .ok_or("missing first block")?;
                    return Ok(json!({"refusal":{"block_id":id,"code":code,"range":[0,0]}}));
                }
            }
        }
    }
    Ok(result)
}

fn place_document(input: LayoutDocument<'_>) -> Result<Value, RunError> {
    let grid = input.grid.map(|(page, mode, _)| {
        let (width, height) = page.dimensions(mode);
        json!({"width": width, "height": height, "line_extent": page.line_extent().units()})
    });

    if let Some(geometry) = grid.as_ref().filter(|_| !input.blocks.is_empty()) {
        return footnotes::paginate(&input, geometry);
    }

    text_response(input, grid.as_ref())
}

fn text_response(input: LayoutDocument<'_>, grid: Option<&Value>) -> Result<Value, RunError> {
    let mut rows = Vec::new();
    let mut diagnostics = Vec::new();

    for block in input.blocks {
        let id = block.id;
        let layout = match compose_block(&block.paragraph) {
            Ok(layout) => layout,
            Err(Unanswered::Refused { code, range }) => {
                return Ok(
                    json!({"refusal":{"block_id":id, "code":code, "range":[range.start,range.end]}}),
                );
            },
            Err(Unanswered::Invalid(error)) => return Err(error.into()),
        };

        let answer = layout_json(&layout);
        let lines = answer
            .get("lines")
            .and_then(Value::as_array)
            .ok_or("missing lines")?;
        rows.extend(
            lines
                .iter()
                .map(|line| json!({"block_id": id, "line": line})),
        );
        let notes = answer
            .get("diagnostics")
            .and_then(Value::as_array)
            .ok_or("missing diagnostics")?;
        diagnostics.extend(
            notes
                .iter()
                .map(|note| json!({"block_id": id, "diagnostic": note})),
        );
    }
    let spreads = spreads_json(&[])?;
    Ok(json!({"grid": grid, "lines": rows, "spreads": spreads, "diagnostics": diagnostics}))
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
    let Ok(input) = validation::read_document_grid(request) else {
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

fn write_quoted(output: &mut dyn Write, text: &str) -> io::Result<()> {
    output.write_all(b"\"")?;
    for byte in text.bytes() {
        match byte {
            b'"' => output.write_all(b"\\\"")?,
            b'\\' => output.write_all(b"\\\\")?,
            0x08 => output.write_all(b"\\b")?,
            b'\t' => output.write_all(b"\\t")?,
            b'\n' => output.write_all(b"\\n")?,
            0x0c => output.write_all(b"\\f")?,
            b'\r' => output.write_all(b"\\r")?,
            0..=0x1f => {
                let digit = |n: u8| {
                    n.checked_add(if n < 10 { b'0' } else { b'a' - 10 })
                        .ok_or(io::ErrorKind::InvalidData)
                };
                output.write_all(&[
                    b'\\',
                    b'u',
                    b'0',
                    b'0',
                    digit(byte / 16)?,
                    digit(byte % 16)?,
                ])?;
            },
            _ => output.write_all(&[byte])?,
        }
    }
    output.write_all(b"\"")
}

fn write_json(output: &mut dyn Write, value: &Value) -> io::Result<()> {
    match value {
        Value::Null => output.write_all(b"null"),
        Value::Bool(true) => output.write_all(b"true"),
        Value::Bool(false) => output.write_all(b"false"),
        Value::Number(number) => {
            let integer = number.as_i64().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "expected a protocol integer")
            })?;
            write!(output, "{integer}")
        },
        Value::String(text) => write_quoted(output, text),
        Value::Array(items) => {
            output.write_all(b"[")?;
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.write_all(b",")?;
                }
                write_json(output, item)?;
            }
            output.write_all(b"]")
        },
        Value::Object(fields) => {
            let mut entries: Vec<_> = fields.iter().collect();
            entries.sort_unstable_by(|(left, _), (right, _)| left.as_bytes().cmp(right.as_bytes()));
            output.write_all(b"{")?;
            for (index, (key, item)) in entries.into_iter().enumerate() {
                if index > 0 {
                    output.write_all(b",")?;
                }
                write_quoted(output, key)?;
                output.write_all(b":")?;
                write_json(output, item)?;
            }
            output.write_all(b"}")
        },
    }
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
    let mut previous_total = 0_usize;
    let mut read_next = true;
    while read_next
        && read_limited_line(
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
        )?
    {
        if total_bytes == previous_total {
            return Err("input reader made no progress".into());
        }
        read_next = transport::has_line_feed(&line, previous_total, total_bytes);
        previous_total = total_bytes;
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
            if error == strict_json::JsonFault::Syntax {
                format!("line {line_number}: invalid JSON")
            } else {
                format!("line {line_number}: {error}")
            }
        })?;
        let (protocol, id, request) = request_header(&envelope)
            .map_err(|reason| format!("line {line_number}: {}", reason.message()))?;
        validate_envelope(&envelope, false).map_err(|error| match error.wire {
            Some(reason) => RunError::Message(format!("line {line_number}: {reason}")),
            None => RunError::Validation(error),
        })?;
        let response = if protocol == DOCUMENT_PROTOCOL {
            document_response(request)?
        } else {
            paragraph_response(request)?
        };
        write_json(
            output,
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

#[cfg(test)]
mod tests {
    use super::paragraph::{RequestError, parse_style, profile_style, render_style_error};
    use super::validation::required_string as exact_string;
    use super::{
        LineBuffer, LineLimits, MAX_MESSAGE_BYTES, MAX_STREAM_BYTES, RunError, parse_json,
        read_limited_line, run_stream,
    };
    use jlreq_core::{Style, style::KinsokuLevel};
    use serde_json::{Value, json};
    use std::io::Cursor;

    #[test]
    fn the_request_reader_stops_on_the_first_empty_read() {
        struct End(Option<usize>);

        impl std::io::Read for End {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                self.0
                    .take()
                    .ok_or_else(|| std::io::Error::other("read stdin after EOF"))
            }
        }

        let row = request("last");
        for text in ["", " ", "\t\r", "\n", &row, &format!("{row}\n")] {
            let bytes = std::io::Read::chain(text.as_bytes(), End(Some(0)));
            let mut input = std::io::BufReader::new(bytes);
            let mut output = Vec::new();
            run_stream(&mut input, &mut output, 1).expect("single EOF");
            assert_eq!(output.is_empty(), text.trim().is_empty());
        }
    }

    fn request(id: &str) -> String {
        json!({
            "protocol": "jlreq.conformance.paragraph/1",
            "spec": "jlreq-2020-08-11+unicode-17.0.0",
            "id": id,
            "request": {
                "source": "a",
                "size": {"inline": 1000, "block": 1000},
                "frame": "full-em",
                "clusters": [{"range": [0, 1], "advance": 500}],
                "line_extent": 1000
            }
        })
        .to_string()
    }

    fn page_with_table_figure_and_note() -> Value {
        let paragraph = |id: &str| {
            json!({
                "id": id, "kind": "paragraph", "text": {
                    "source": "日", "size": {"inline": 8, "block": 8}, "frame": "full-em",
                    "clusters": [{"range": [0, 3], "advance": 8}]
                }
            })
        };
        let anchor = json!({"block_id": "a", "offset": 0});
        json!({
            "writing_mode": "horizontal-tb",
            "page": {"em": 8, "characters_per_line": 4, "lines_per_column": 6, "columns": 1,
                     "line_gap": 4, "column_gap": 8, "labels": {
                         "odd_head": {"text": "節", "size": {"inline": 8, "block": 4}},
                         "even_head": {"text": "章", "size": {"inline": 8, "block": 4}},
                         "page_number": {"inline": 4, "block": 4}
                     }},
            "blocks": [paragraph("a"), paragraph("b")],
            "notes": [{"id": "note", "kind": "footnote", "anchor": anchor, "text": {
                "source": "注", "size": {"inline": 6, "block": 6}, "frame": "full-em",
                "clusters": [{"range": [0, 3], "advance": 6}], "breaks": []
            }}],
            "illustrations": [{"id": "plate", "anchor": anchor, "size": {"inline": 16, "block": 20}}],
            "tables": [{"id": "table", "anchor": anchor, "inline": 32, "rows": [12, 12, 12], "header": [4]}]
        })
    }

    #[test]
    fn typed_page_records_reject_a_wrong_type_at_each_field() {
        const LABEL_INPUTS: usize = 1 + 2 * 5 + 3;
        const LABEL_FIELDS: usize = 8;
        const ENVELOPE_FIELDS: usize = 6;
        let pages = [(0, "節", "1"), (1, "章", "2")];
        let request = page_with_table_figure_and_note();
        let response = super::document_response(&request).expect("measured page");
        super::validate_recorded_document(&request, &response).expect("valid record");
        for (spread, head, number) in pages {
            let leaf = response
                .pointer(&format!("/spreads/{spread}/pages/0"))
                .expect("printed page");
            assert_eq!(leaf.pointer("/running_head/text"), Some(&json!(head)));
            assert_eq!(leaf.pointer("/page_number/text"), Some(&json!(number)));
        }
        let outputs = super::validation::check_field_types("page result", &response, |candidate| {
            super::validate_recorded_document(&request, candidate).is_err()
        })
        .expect("response fields");
        assert_eq!(outputs, 201 + pages.len() * 2 * LABEL_FIELDS);
        let inputs = super::validation::check_field_types("page input", &request, |candidate| {
            super::read_document(candidate).is_err()
        })
        .expect("request fields");
        assert_eq!(inputs, 82 + LABEL_INPUTS);
        let record = json!({
            "protocol": super::DOCUMENT_PROTOCOL, "spec": super::SPEC,
            "id": "typed-document", "rules": ["case"],
            "request": request, "expected": response,
        });
        super::validate_envelope(&record, true).expect("valid document envelope");
        let fields = super::validation::check_field_types("document case", &record, |candidate| {
            super::validate_envelope(candidate, true).is_err()
        })
        .expect("envelope fields");
        assert_eq!(fields, inputs + outputs + ENVELOPE_FIELDS);
    }

    #[test]
    fn a_blank_page_rejects_each_label_on_its_own() {
        let request = page_with_table_figure_and_note();
        let mut response = super::document_response(&request).expect("two printed leaves");
        response
            .pointer_mut("/spreads/1/pages")
            .and_then(Value::as_array_mut)
            .expect("second spread")
            .push(json!({"number": 3, "side": "right", "columns": []}));
        let validate = super::validation::validate_document_response;
        validate(&response).expect("blank last leaf");
        for field in ["page_number", "running_head"] {
            let mut changed = response.clone();
            let label = response
                .pointer(&format!("/spreads/0/pages/0/{field}"))
                .expect("printed label");
            changed
                .pointer_mut("/spreads/1/pages/1")
                .expect("blank leaf")[field] = label.clone();
            assert!(
                validate(&changed).is_err(),
                "accepted {field} on a blank page"
            );
        }
    }

    #[test]
    fn both_readers_reject_a_wrong_type_at_each_request_field() {
        let mut checked = 0_usize;
        let mut documents = 0_usize;
        for line in include_str!("../suite.ndjson").lines() {
            let envelope = parse_json(line).expect("published case");
            let id = envelope["id"].as_str().expect("case identifier");
            let original = &envelope["request"];
            if envelope["protocol"] == super::DOCUMENT_PROTOCOL {
                let count = super::validation::check_field_types(id, original, |candidate| {
                    super::read_document(candidate).is_err()
                })
                .expect("document request fields");
                documents = documents.checked_add(count).expect("document field count");
                continue;
            }
            assert!(
                !matches!(
                    super::parse_request(original),
                    Err(super::Unanswered::Invalid(_))
                ),
                "{id}"
            );
            let count = super::validation::check_field_types(id, original, |candidate| {
                matches!(
                    super::parse_request(candidate),
                    Err(super::Unanswered::Invalid(_))
                )
            })
            .expect("request fields");
            checked = checked.checked_add(count).expect("field count");
        }
        assert_eq!(checked, 10_916);
        assert_eq!(documents, 39_982);
    }

    #[test]
    fn invalid_paragraph_values_return_the_first_protocol_error() {
        let envelope = parse_json(&request("error")).expect("valid envelope");
        let base = &envelope["request"];
        super::parse_request(base).expect("valid paragraph");
        for (path, replacement, expected) in [
            ("/size", None, "size is required"),
            ("/clusters", None, "clusters are required"),
            ("/clusters/0/range", None, "cluster range is required"),
            ("/frame", Some(json!("wide")), r#"unknown frame "wide""#),
            (
                "/clusters/0/frame",
                Some(json!("wide")),
                r#"unknown frame "wide""#,
            ),
            (
                "/tab_stops",
                Some(json!([{"alignment":"character","character":"","position":1}])),
                "tab character is empty",
            ),
            (
                "/tab_stops",
                Some(json!([{"alignment":"character","character":"ab","position":1}])),
                "tab character must contain one Unicode scalar",
            ),
            (
                "/tab_stops",
                Some(json!([{"alignment":"start","position":0}])),
                "input.invalid-tab-stop: tab stops must have positive positions",
            ),
            (
                "/writing_mode",
                Some(json!("up")),
                r#"unknown writing mode "up""#,
            ),
            (
                "/style",
                Some(json!({"profile":"unknown"})),
                r#"unknown style profile "unknown""#,
            ),
            (
                "/style",
                Some(json!({"kinsoku.level":"unknown"})),
                r#"unknown value "unknown" for style setting "kinsoku.level""#,
            ),
            (
                "/style",
                Some(json!({"kinsoku.level":"very-strict"})),
                "style.very-strict-grouped-numeral: very-strict kinsoku excludes a breakable grouped-numeral boundary",
            ),
        ] {
            let (parent, field) = path.rsplit_once('/').expect("field path");
            let mut candidate = base.clone();
            let fields = candidate
                .pointer_mut(parent)
                .and_then(Value::as_object_mut)
                .expect("parent object");
            if let Some(value) = replacement {
                fields.insert(field.to_owned(), value);
            } else {
                fields.remove(field).expect("required field exists");
            }
            for measure in [1_000_i32, 0_i32] {
                candidate["line_extent"] = json!(measure);
                let result = super::parse_request(&candidate);
                assert!(
                    matches!(result, Err(super::Unanswered::Invalid(ref error)) if error.to_string() == expected),
                    "{path} in {candidate} expected {expected}, got {result:?}"
                );
            }
        }
    }

    #[test]
    fn the_paragraph_reader_distinguishes_absent_options_from_malformed_values() {
        let envelope = parse_json(&request("options")).expect("valid envelope");
        let base = &envelope["request"];
        super::parse_request(base).expect("request with no optional fields");
        for (path, value) in [
            ("/alignment", json!("start")),
            ("/writing_mode", json!("horizontal-tb")),
            ("/first_line_indent", json!(0)),
            ("/widow_minimum_clusters", json!(1)),
            ("/clusters/0/role", json!("text")),
            ("/clusters/0/frame", json!("half-em")),
            ("/style/profile", json!("jlreq-2020")),
        ] {
            let (parent, key) = path.rsplit_once('/').expect("field");
            let mut candidate = base.clone();
            candidate["style"] = json!({});
            candidate.pointer_mut(parent).expect("parent")[key] = value;
            assert!(super::parse_request(&candidate).is_ok(), "{candidate}");
            for wrong in [Value::Null, json!(false), json!([]), json!({})] {
                *candidate.pointer_mut(path).expect("option") = wrong;
                assert!(
                    matches!(
                        super::parse_request(&candidate),
                        Err(super::Unanswered::Invalid(_))
                    ),
                    "accepted {path} in {candidate}"
                );
            }
        }
    }

    #[test]
    fn the_first_over_budget_byte_wins_for_every_reader_capacity() {
        for (message_bytes, total_bytes, expected) in [
            (2, 4, "input message exceeds the 2 byte line limit"),
            (2, 2, "input exceeds the 2 byte total limit"),
            (3, 2, "input exceeds the 2 byte total limit"),
            (4, 4, "input exceeds the 4 byte total limit"),
        ] {
            let bytes = b"abcd\n";
            for capacity in 1..=bytes.len() {
                let mut input = std::io::BufReader::with_capacity(capacity, Cursor::new(bytes));
                let error = read_limited_line(
                    &mut input,
                    LineBuffer {
                        line: &mut Vec::new(),
                        total: &mut 0,
                    },
                    LineLimits {
                        message_bytes,
                        total_bytes,
                    },
                    "input",
                )
                .expect_err("a byte exceeds the budget");
                assert_eq!(error.to_string(), expected, "capacity {capacity}");
            }
        }
    }

    #[test]
    fn stream_limits_are_inclusive_and_have_stable_defaults() {
        assert_eq!(MAX_MESSAGE_BYTES, 1_048_576);
        assert_eq!(MAX_STREAM_BYTES, 268_435_456);

        {
            let mut total = 0;
            let mut line = Vec::new();
            let mut input = Cursor::new(b"abc\n".as_slice());
            assert_eq!(
                read_limited_line(
                    &mut input,
                    LineBuffer {
                        line: &mut line,
                        total: &mut total
                    },
                    LineLimits {
                        message_bytes: 3,
                        total_bytes: 4
                    },
                    "input"
                ),
                Ok(true)
            );
            assert_eq!(line, b"abc");
            assert_eq!(total, 4);
        }

        {
            let mut total = 0;
            let mut line = Vec::new();
            let mut input = Cursor::new(b"abc\n".as_slice());
            read_limited_line(
                &mut input,
                LineBuffer {
                    line: &mut line,
                    total: &mut total,
                },
                LineLimits {
                    message_bytes: 2,
                    total_bytes: 4,
                },
                "input",
            )
            .unwrap_err();
        }

        {
            let mut total = 0;
            let mut line = Vec::new();
            let mut input = Cursor::new(b"abc\n".as_slice());
            read_limited_line(
                &mut input,
                LineBuffer {
                    line: &mut line,
                    total: &mut total,
                },
                LineLimits {
                    message_bytes: 3,
                    total_bytes: 3,
                },
                "input",
            )
            .unwrap_err();
        }
    }

    #[test]
    fn stream_message_count_is_checked_after_the_exact_limit() {
        let input = format!("{}\n{}\n", request("one"), request("two"));
        let mut input = Cursor::new(input.into_bytes());
        let mut output = Vec::new();
        assert_eq!(
            run_stream(&mut input, &mut output, 1),
            Err("input exceeds the 1 message limit".into())
        );
        let output = String::from_utf8(output).expect("engine output is UTF-8");
        assert_eq!(output.lines().count(), 1);
    }

    #[test]
    fn duplicate_request_keys_are_rejected() {
        let duplicated =
            request("one").replacen(r#""id":"one""#, r#""id":"one","id":"replacement""#, 1);
        let mut input = Cursor::new(format!("{duplicated}\n").into_bytes());
        let mut output = Vec::new();
        let error = run_stream(&mut input, &mut output, 1).expect_err("duplicate key");
        assert!(error.to_string().contains("appears more than once"));
        assert_eq!(output, Vec::<u8>::new());
    }

    #[test]
    fn stream_rejects_invalid_envelope_fields() -> Result<(), RunError> {
        let baseline =
            parse_json(&request("protocol-strictness")).map_err(|error| error.to_string())?;
        for (field, value) in [
            ("id", json!("")),
            ("unknown_envelope", json!(true)),
            ("response", Value::Null),
            ("rules", json!([])),
            ("expected", json!({"lines": [], "diagnostics": []})),
        ] {
            let mut message = baseline.clone();
            message[field] = value;
            let mut input = Cursor::new(format!("{message}\n"));
            let mut output = Vec::new();
            if run_stream(&mut input, &mut output, 1).is_ok() || !output.is_empty() {
                return Err(format!("accepted invalid envelope field {field}").into());
            }
        }
        Ok(())
    }

    #[test]
    fn stream_rejects_wrong_types_in_optional_request_fields() -> Result<(), RunError> {
        let baseline =
            parse_json(&request("protocol-strictness")).map_err(|error| error.to_string())?;
        for (field, value) in [
            ("writing_mode", json!(false)),
            ("first_line_indent", Value::Null),
            ("alignment", json!([])),
            ("widow_minimum_clusters", json!(0)),
            ("breaks", json!(false)),
            ("constructs", json!(false)),
            ("tab_stops", json!(false)),
            ("unknown_request", json!(true)),
        ] {
            let mut message = baseline.clone();
            message["request"][field] = value;
            let mut input = Cursor::new(format!("{message}\n"));
            let mut output = Vec::new();
            if run_stream(&mut input, &mut output, 1).is_ok() || !output.is_empty() {
                return Err(format!("accepted invalid optional request field {field}").into());
            }
        }
        Ok(())
    }

    #[test]
    fn stream_accepts_compliant_optional_fields_and_suite_metadata() -> Result<(), RunError> {
        let mut message =
            parse_json(&request("protocol-strictness")).map_err(|error| error.to_string())?;
        message["request"]["writing_mode"] = json!("horizontal-tb");
        message["request"]["first_line_indent"] = json!(0);
        message["request"]["alignment"] = json!("start");
        message["request"]["widow_minimum_clusters"] = json!(1);
        message["request"]["breaks"] = json!([]);
        message["request"]["constructs"] = json!([]);
        message["request"]["tab_stops"] = json!([]);
        for suite_metadata in [false, true] {
            if suite_metadata {
                message["expected"] = json!({"lines": [], "diagnostics": []});
                message["rules"] = json!(["protocol/strictness"]);
            }
            let mut input = Cursor::new(format!("{message}\n"));
            let mut output = Vec::new();
            run_stream(&mut input, &mut output, 1)?;
            let response = std::str::from_utf8(&output).map_err(|error| error.to_string())?;
            parse_json(response).map_err(|error| error.to_string())?;
            if output.is_empty() {
                return Err("compliant request produced no response".into());
            }
        }
        Ok(())
    }

    #[test]
    fn stream_refuses_a_valid_response_envelope() -> Result<(), RunError> {
        let message = json!({
            "protocol": super::validation::PROTOCOL,
            "spec": super::SPEC,
            "id": "response-is-not-a-request",
            "response": {"lines": [], "diagnostics": []}
        });
        let mut input = Cursor::new(format!("{message}\n"));
        let mut output = Vec::new();
        match run_stream(&mut input, &mut output, 1) {
            Err(error)
                if error.to_string().contains("request is required") && output.is_empty() =>
            {
                Ok(())
            },
            other => Err(
                format!("response envelope needs an explicit request refusal: {other:?}").into(),
            ),
        }
    }

    #[test]
    fn profile_and_error_rendering_preserve_semantics() {
        assert_eq!(profile_style("jlreq-2020"), Ok(Style::jlreq_2020()));
        assert_eq!(profile_style("book-2020"), Ok(Style::book_2020()));
        assert_eq!(profile_style("magazine-2020"), Ok(Style::magazine_2020()));
        assert_eq!(profile_style("newspaper-2020"), Ok(Style::newspaper_2020()));
        assert_eq!(
            profile_style("jis-reading-2020"),
            Ok(Style::jis_reading_2020())
        );
        profile_style("unknown").unwrap_err();

        let error = Style::builder()
            .kinsoku_level(KinsokuLevel::VeryStrict)
            .build()
            .expect_err("the default breakable numeral conflicts with very-strict");
        assert_eq!(
            render_style_error(error),
            "style.very-strict-grouped-numeral: very-strict kinsoku excludes a breakable grouped-numeral boundary"
        );
    }

    #[test]
    fn every_style_setting_round_trips_through_the_protocol_parser() {
        let style = json!({
            "profile": "jlreq-2020",
            "kinsoku.level": "strict",
            "adjustment.reduction_table": "table-3",
            "spacing.line_end_punctuation": "half-em",
            "spacing.line_end_full_stop_comma": "preferred",
            "spacing.line_head_opening_bracket": "pattern-1",
            "ruby.overhang_kana": "kana",
            "ruby.overhang_indent": "permitted",
            "ruby.alignment": "nakatsuki",
            "ruby.group_distribution": "jis",
            "ruby.jukugo_layout": "group",
            "kinsoku.iteration_mark_at_line_head": "prohibited",
            "adjustment.hanging_punctuation": "none",
            "kinsoku.grouped_numeral_before_western": "breakable",
            "spacing.sentence_medial_dividing_mark": "solid",
            "adjustment.japanese_latin_expansion_ceiling": "half-em",
            "adjustment.expansion_order": "jis",
            "adjustment.preference": "least-adjustment",
            "adjustment.remainder": "leading",
            "classification.unlisted_code_point": "by-frame",
            "classification.ambiguous_context": "lowest-class",
            "classification.grouped_numeral_qualification": "by-width",
            "kinsoku.relaxation_mechanism": "reclassify"
        });

        assert_eq!(parse_style(&style), Ok(Style::jlreq_2020()));
    }

    /// `第12回` set vertically with `12` as a tate-chu-yoko run, the `breaks` stated, and `style`.
    fn tate_chu_yoko_request(breaks: &Value, style: &Value) -> String {
        json!({
            "protocol": "jlreq.conformance.paragraph/1",
            "spec": "jlreq-2020-08-11+unicode-17.0.0",
            "id": "tate-chu-yoko",
            "request": {
                "source": "第12回",
                "size": {"inline": 1000, "block": 1000},
                "frame": "full-em",
                "clusters": [
                    {"range": [0, 3], "advance": 1000},
                    {"range": [3, 4], "advance": 500, "frame": "half-em"},
                    {"range": [4, 5], "advance": 500, "frame": "half-em"},
                    {"range": [5, 8], "advance": 1000}
                ],
                "line_extent": 2000,
                "breaks": breaks,
                "constructs": [{"kind": "tate-chu-yoko", "range": [3, 5]}],
                "writing_mode": "vertical-rl",
                "style": style
            }
        })
        .to_string()
    }

    /// Every answer to the two kinsoku questions a style may hold answers a break inside a construct with the same in-band refusal, naming the least refused offset (`docs/decisions/construct-break-refusal.md`).
    #[test]
    fn a_break_inside_a_construct_is_refused_in_band_under_every_kinsoku_answer() {
        let styles = [
            ("very-loose", "reclassify", "breakable"),
            ("very-loose", "matrix", "breakable"),
            ("loose", "reclassify", "breakable"),
            ("loose", "matrix", "breakable"),
            ("strict", "reclassify", "breakable"),
            ("strict", "matrix", "breakable"),
            ("very-strict", "matrix", "unbreakable"),
        ];
        let breaks = json!([{"offset": 4, "kind": "mandatory"}, {"offset": 3, "kind": "allowed"}]);
        for (level, mechanism, numeral) in styles {
            let style = json!({
                "profile": "jlreq-2020",
                "kinsoku.level": level,
                "kinsoku.relaxation_mechanism": mechanism,
                "kinsoku.grouped_numeral_before_western": numeral
            });
            let mut input = Cursor::new(format!("{}\n", tate_chu_yoko_request(&breaks, &style)));
            let mut output = Vec::new();
            assert_eq!(
                run_stream(&mut input, &mut output, 1),
                Ok(()),
                "{level} under {mechanism}"
            );
            let refusal = json!({
                "protocol": "jlreq.conformance.paragraph/1",
                "spec": "jlreq-2020-08-11+unicode-17.0.0",
                "id": "tate-chu-yoko",
                "response": {"refusal": {"code": "input.break-inside-construct", "range": [4, 4]}}
            });
            assert_eq!(
                String::from_utf8(output),
                Ok(format!("{refusal}\n")),
                "{level} under {mechanism}"
            );
        }
    }

    /// A request with a second defect beside a break inside a construct is not answered: the stream ends on the other defect.
    #[test]
    fn a_request_with_another_defect_is_not_refused_in_band() {
        let breaks = json!([{"offset": 4, "kind": "allowed"}, {"offset": 5, "kind": "allowed"}, {"offset": 5, "kind": "mandatory"}]);
        let mut input = Cursor::new(format!(
            "{}\n",
            tate_chu_yoko_request(&breaks, &json!("jlreq-2020"))
        ));
        let mut output = Vec::new();
        assert_eq!(
            run_stream(&mut input, &mut output, 1),
            Err(RunError::Request(RequestError::from(
                "input.duplicate-break: each byte offset may carry only one break kind"
            )))
        );
        assert_eq!(output, Vec::<u8>::new());
    }

    #[test]
    fn exact_envelope_strings_reject_near_misses() {
        let envelope = json!({"protocol": "other"});
        assert!(
            exact_string(
                envelope.as_object().expect("envelope object"),
                "protocol",
                "jlreq.conformance.paragraph/1"
            )
            .is_err()
        );
    }
}
