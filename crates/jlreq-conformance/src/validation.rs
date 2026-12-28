// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Structural validation for paragraph and document envelopes, requests, and responses.

use std::collections::BTreeSet;
use std::fmt;

use serde_json::{Map, Value};

use crate::protocol::Indent;
pub(crate) use crate::protocol::{AnchorInput, TableInput};

pub(crate) const PROTOCOL: &str = "jlreq.conformance.paragraph/1";
pub(crate) const DOCUMENT_PROTOCOL: &str = "jlreq.conformance.document/1";
pub(crate) const SPEC: &str = "jlreq-2020-08-11+unicode-17.0.0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidationError {
    detail: String,
    pub(crate) wire: Option<&'static str>,
}

impl ValidationError {
    fn message(reason: &'static str) -> Self {
        Self::from(reason).field(reason)
    }

    const fn or_field(self, reason: &'static str) -> Self {
        if self.wire.is_some() {
            self
        } else {
            self.field(reason)
        }
    }

    const fn field(mut self, message: &'static str) -> Self {
        self.wire = Some(message);
        self
    }
}

impl From<String> for ValidationError {
    fn from(message: String) -> Self {
        Self {
            detail: message,
            wire: None,
        }
    }
}

impl From<&str> for ValidationError {
    fn from(message: &str) -> Self {
        Self::from(message.to_owned())
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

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
}

fn mismatch(name: &str, actual: Option<&str>, expected: fmt::Arguments<'_>) -> ValidationError {
    match actual {
        Some(actual) => format!("{name} is {actual:?}, expected {expected}").into(),
        None => format!("{name} is required and must be a string").into(),
    }
}

pub(crate) fn validate_envelope(value: &Value, case: bool) -> Result<(), ValidationError> {
    let object = value
        .as_object()
        .ok_or_else(|| "each message must be a JSON object".to_owned())?;
    only_fields(
        object,
        &[
            "protocol", "spec", "id", "rules", "request", "response", "expected",
        ],
        "envelope",
    )?;
    let version = object.get("protocol").and_then(Value::as_str);
    let spec = object.get("spec").and_then(Value::as_str);
    let id = object.get("id").and_then(Value::as_str);
    let (protocol, _) = envelope_identity(version, spec, id).map_err(|error| match error {
        IdentityError::Protocol => mismatch(
            "protocol",
            version,
            format_args!("{PROTOCOL:?} or {DOCUMENT_PROTOCOL:?}"),
        ),
        IdentityError::Specification => mismatch("spec", spec, format_args!("{SPEC:?}")),
        IdentityError::Identifier if id.is_some() => ValidationError::from("id must not be empty"),
        IdentityError::Identifier => ValidationError::from("id must be a string"),
    })?;
    let document = protocol == DOCUMENT_PROTOCOL;
    let has_request = object.contains_key("request");
    let has_response = object.contains_key("response");
    let has_expected = object.contains_key("expected");
    if has_response && has_expected {
        return Err("an engine response cannot contain expected".into());
    }
    if has_expected && !has_request {
        return Err("expected is valid only beside a suite request".into());
    }
    match (has_expected, object.get("rules")) {
        (true, Some(rules)) => validate_rules(rules)?,
        (true, None) => return Err("a suite case needs non-empty rules metadata".into()),
        (false, Some(_)) => return Err("rules metadata is valid only in a suite case".into()),
        (false, None) => {},
    }
    if has_request && has_response {
        return Err("a protocol message needs exactly one of request or response".into());
    }
    let check_request = |request: &Value| {
        if document {
            let input = read_document(request)?;
            if let Some(expected) = object.get("expected") {
                expected_grid(input.grid, expected)?;
            }
            Ok(())
        } else {
            validate_request(request)
        }
    };
    let check_response = if document {
        validate_document_response
    } else {
        validate_response
    };
    if case {
        if !object.get("request").is_some_and(Value::is_object)
            || !object.get("expected").is_some_and(Value::is_object)
        {
            return Err("a suite case needs object-valued request and expected fields".into());
        }
        check_request(required(object, "request")?)?;
        check_response(required(object, "expected")?)?;
    } else if has_request == has_response {
        return Err("a protocol message needs exactly one of request or response".into());
    } else if let Some(request) = object.get("request") {
        check_request(request)?;
        if let Some(expected) = object.get("expected") {
            check_response(expected)?;
        }
    } else if let Some(response) = object.get("response") {
        check_response(response)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct PageGrid {
    pub(crate) metrics: crate::protocol::PageMetrics,
    pub(crate) band: Option<crate::protocol::ParallelArea>,
}

pub(crate) type PageSettings = (PageGrid, crate::protocol::WritingMode, (u16, u16));

fn dimensions(value: &Value, role: &str) -> Result<crate::protocol::Size, ValidationError> {
    let size = object(value, role)?;
    only_fields(size, &["inline", "block"], role)?;
    Ok(crate::protocol::Size {
        inline: positive_i32(size.get("inline"), "inline")?,
        block: positive_i32(size.get("block"), "block")?,
    })
}

pub(crate) fn label_size(value: &Value) -> Result<crate::protocol::Size, ValidationError> {
    dimensions(value, "label size")
}

fn running_head(value: &Value) -> Result<(&str, crate::protocol::Size), ValidationError> {
    let head = object(value, "running head")?;
    only_fields(head, &["text", "size"], "running head")?;
    let text = non_empty_string(head.get("text"), "running head")?;
    Ok((text, label_size(required(head, "size")?)?))
}

fn label_position(
    value: Option<&Value>,
    fallback: crate::protocol::LabelPosition,
) -> Result<crate::protocol::LabelPosition, ValidationError> {
    use crate::protocol::LabelPosition;
    let Some(v) = value else {
        return Ok(fallback);
    };
    match v.as_str() {
        Some("top-outer") => Ok(LabelPosition::TopOuter),
        Some("top-center") => Ok(LabelPosition::TopCenter),
        Some("bottom-outer") => Ok(LabelPosition::BottomOuter),
        Some("bottom-center") => Ok(LabelPosition::BottomCenter),
        Some("fore-edge") => Ok(LabelPosition::ForeEdge),
        _ => Err("invalid label position".into()),
    }
}

fn label_pages(value: Option<&Value>) -> Result<BTreeSet<usize>, ValidationError> {
    let mut pages = BTreeSet::new();
    if let Some(list) = value {
        for item in array(list, "page numbers")? {
            let n = positive_i32(Some(item), "physical page")?;
            let page = usize::try_from(n).map_err(|e| e.to_string())?;
            if !pages.insert(page) {
                return Err("repeated page number".into());
            }
        }
    }
    Ok(pages)
}

pub(crate) type LabelInput<'a> = (
    crate::protocol::RunningHeads<'a>,
    Option<crate::protocol::Size>,
    crate::protocol::LabelStyle,
    [BTreeSet<usize>; 3],
);

fn page_labels(data: &Value) -> Result<LabelInput<'_>, ValidationError> {
    let labels = object(data, "labels")?;
    only_fields(
        labels,
        &[
            "odd_head",
            "even_head",
            "page_number",
            "gap",
            "inset",
            "head_position",
            "number_position",
            "pair_spacing",
            "number_clearance",
            "omit_heads_on",
            "omit_numbers_on",
            "bottom_center_numbers_on",
        ],
        "labels",
    )?;
    let odd = labels.get("odd_head").map(running_head).transpose()?;
    let even = labels.get("even_head").map(running_head).transpose()?;
    let number = labels.get("page_number").map(label_size).transpose()?;
    let header = label_position(
        labels.get("head_position"),
        crate::protocol::LabelPosition::TopOuter,
    )?;
    let footer = label_position(
        labels.get("number_position"),
        crate::protocol::LabelPosition::BottomOuter,
    )?;
    let gap = labels
        .get("gap")
        .map(|v| non_negative_i32(Some(v), "gap"))
        .transpose()?;
    let inset = labels
        .get("inset")
        .map(|v| v.as_bool().ok_or("invalid label inset"))
        .transpose()?;
    let narrow = match labels.get("pair_spacing") {
        None => false,
        Some(v) if v == "one-and-half" => true,
        Some(v) if v == "double" => false,
        _ => return Err("invalid label spacing".into()),
    };
    let allow_adjacent = match labels.get("number_clearance") {
        None => false,
        Some(v) if v == "overlap" => true,
        Some(v) if v == "adjacent" => false,
        _ => return Err("invalid number clearance".into()),
    };
    let style = crate::protocol::LabelStyle {
        header,
        footer,
        gap,
        outer_inset: inset.map(|enabled| {
            if enabled {
                crate::protocol::OuterInset::OneEm
            } else {
                crate::protocol::OuterInset::Flush
            }
        }),
        narrow,
        allow_adjacent,
    };
    let heads = crate::protocol::RunningHeads { odd, even };
    let exceptions = [
        label_pages(labels.get("omit_heads_on"))?,
        label_pages(labels.get("omit_numbers_on"))?,
        label_pages(labels.get("bottom_center_numbers_on"))?,
    ];
    Ok((heads, number, style, exceptions))
}

pub(crate) struct DocumentInput<'a, Grid = PageSettings> {
    pub(crate) labels: Option<LabelInput<'a>>,
    pub(crate) grid: Option<Grid>,
    pub(crate) blocks: Vec<DocumentBlock<'a>>,
    pub(crate) notes: Vec<NoteInput<'a>>,
    pub(crate) figures: Vec<FigureInput<'a>>,
    pub(crate) tables: Vec<TableInput<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heading {
    Block(crate::protocol::BlockHeading),
    Spanning(crate::protocol::SpanningHeading),
    Inline(crate::protocol::InlineHeading),
}

pub(crate) struct DocumentBlock<'a> {
    pub(crate) id: &'a str,
    pub(crate) paragraph: Value,
    pub(crate) heading: Option<Heading>,
    pub(crate) endnote: Option<EndnoteInput<'a>>,
}

fn line_minima(value: &Value) -> Result<(u16, u16), ValidationError> {
    let minimum = |field: &str, message| {
        value.get(field).map_or(Ok(1), |n| {
            positive_u16(Some(n), field).map_err(|e| e.field(message))
        })
    };
    Ok((
        minimum("orphan_minimum_lines", "invalid page orphan_minimum_lines")?,
        minimum("widow_minimum_lines", "invalid page widow_minimum_lines")?,
    ))
}

fn page_grid(value: &Value) -> Result<PageGrid, ValidationError> {
    let page = object(value, "page").map_err(|e| e.field("invalid page"))?;
    only_fields(
        page,
        &[
            "em",
            "characters_per_line",
            "lines_per_column",
            "columns",
            "line_gap",
            "column_gap",
            "orphan_minimum_lines",
            "widow_minimum_lines",
            "parallel_area",
            "labels",
        ],
        "page",
    )
    .map_err(|e| e.field("invalid page"))?;
    let count = |key: &str, reason| positive_i32(page.get(key), key).map_err(|e| e.field(reason));
    let gap = |key: &str, reason| non_negative_i32(page.get(key), key).map_err(|e| e.field(reason));
    let em = count("em", "invalid page em")?;
    let counts = crate::protocol::GridCounts {
        characters_per_line: count("characters_per_line", "invalid page characters_per_line")?,
        lines_per_column: count("lines_per_column", "invalid page lines_per_column")?,
        columns: count("columns", "invalid page columns")?,
    };
    let line_gap = gap("line_gap", "invalid page line_gap")?;
    let column_gap = gap("column_gap", "invalid page column_gap")?;
    checked_grid(crate::protocol::BodyGrid {
        em,
        counts,
        line_gap,
        column_gap,
    })
}

fn invalid_grid() -> ValidationError {
    ValidationError::from(
        "page counts and dimensions must be positive i32 values and gaps must be nonnegative",
    )
}

fn checked_grid(body: crate::protocol::BodyGrid) -> Result<PageGrid, ValidationError> {
    let metrics = crate::protocol::page_metrics(body)
        .ok_or_else(|| invalid_grid().field("page dimension exceeds i32"))?;
    Ok(PageGrid {
        metrics,
        band: None,
    })
}

fn cut_in_fields(block: &Map<String, Value>) -> Result<crate::protocol::CutIn, ValidationError> {
    let length = |items: &Map<String, Value>, key: &str| non_negative_i32(items.get(key), key);
    let spacing = if let Some(value) = block.get("spacing") {
        let spacing = object(value, "spacing")?;
        only_fields(spacing, &["indent", "line_gap"], "spacing")?;
        Some((length(spacing, "indent")?, length(spacing, "line_gap")?))
    } else {
        None
    };
    let compact_foot = block
        .get("compact_foot")
        .map(|value| value.as_bool().ok_or("invalid compact_foot"))
        .transpose()?;
    Ok(crate::protocol::CutIn {
        spacing,
        foot: compact_foot.map(|enabled| {
            if enabled {
                crate::protocol::CutInFoot::Compact
            } else {
                crate::protocol::CutInFoot::Full
            }
        }),
    })
}

fn shared_heading(block: &Map<String, Value>, cut: bool) -> Result<Heading, ValidationError> {
    if cut {
        only_fields(
            block,
            &["id", "kind", "text", "gap", "spacing", "compact_foot"],
            "cut-in heading",
        )?;
    } else {
        only_fields(block, &["id", "kind", "text", "gap"], "run-in heading")?;
    }
    let gap = block
        .get("gap")
        .map(|width| non_negative_i32(Some(width), "gap"))
        .transpose()?;
    let cut_in = cut.then(|| cut_in_fields(block)).transpose()?;
    let fields = crate::protocol::InlineHeading { gap, cut_in };
    Ok(Heading::Inline(fields))
}

fn block_heading(block: &Map<String, Value>) -> Result<Option<Heading>, ValidationError> {
    use crate::protocol::BreakBefore;
    let kind = string(block.get("kind"), "block kind")?;
    if matches!(kind, "run-in-heading" | "cut-in-heading") {
        return shared_heading(block, kind == "cut-in-heading").map(Some);
    }
    if kind == "paragraph" {
        only_fields(block, &["id", "kind", "text"], "paragraph")?;
        return Ok(None);
    }
    only_fields(
        block,
        &[
            "id",
            "kind",
            "text",
            "line_span",
            "column_span",
            "first_column",
            "even_page_end",
            "break_before",
        ],
        "heading",
    )?;
    required_string(block, "kind", "heading")?;
    let span = positive_i32(block.get("line_span"), "line_span")?;
    let start = if let Some(value) = block.get("break_before") {
        Some(match string(Some(value), "break_before")? {
            "auto" => BreakBefore::Auto,
            "column" => BreakBefore::Column,
            "page" => BreakBefore::Page,
            "recto" => BreakBefore::Recto,
            "verso" => BreakBefore::Verso,
            _ => return Err("unknown heading boundary".into()),
        })
    } else {
        None
    };
    let even_end = block
        .get("even_page_end")
        .map(|choice| enum_string(Some(choice), "even_page_end", &["keep", "move"]))
        .transpose()?;
    let fields = crate::protocol::BlockHeading {
        lines: span,
        start,
        even_end: even_end.map(|choice| {
            if choice == "move" {
                crate::protocol::EvenPageEnd::Move
            } else {
                crate::protocol::EvenPageEnd::Keep
            }
        }),
    };
    if !block.contains_key("column_span") && !block.contains_key("first_column") {
        return Ok(Some(Heading::Block(fields)));
    }
    let columns = positive_i32(block.get("column_span"), "column_span")?;
    if columns < 2 {
        return Err("a spanning heading needs at least two columns".into());
    }
    let first_column = if let Some(column) = block.get("first_column") {
        Some(non_negative_i32(Some(column), "first_column")?)
    } else {
        None
    };
    let spanning = crate::protocol::SpanningHeading {
        title: fields,
        columns,
        first_column,
    };
    Ok(Some(Heading::Spanning(spanning)))
}

type EndnoteInput<'a> = ((&'a str, usize), crate::protocol::Endnote);

fn endnote_input(block: &Map<String, Value>) -> Result<EndnoteInput<'_>, ValidationError> {
    only_fields(
        block,
        &[
            "id",
            "kind",
            "text",
            "anchor",
            "first_line_characters",
            "continuation_indent",
            "line_gap",
        ],
        "endnote",
    )?;
    let mark = read_anchor(required(block, "anchor")?)?;
    let mut format = crate::protocol::Endnote::default();
    if let Some(value) = block.get("first_line_characters") {
        let cells = positive_i32(Some(value), "first_line_characters")?;
        format.first_line = Some(cells);
    }
    if let Some(value) = block.get("continuation_indent") {
        match positive_i32(Some(value), "continuation_indent")? {
            1 => format.indent = Some(Indent::One),
            2 => format.indent = Some(Indent::Two),
            _ => return Err("invalid endnote indent".into()),
        }
    }
    if let Some(value) = block.get("line_gap") {
        let gap = non_negative_i32(Some(value), "line_gap")?;
        format.line_gap = Some(gap);
    }
    Ok((mark, format))
}

fn paragraph_block<'a>(
    value: &'a Value,
    mode: &str,
    measure: i32,
) -> Result<DocumentBlock<'a>, ValidationError> {
    let block = object(value, "block").map_err(|e| e.field("invalid block"))?;
    let (heading, endnote) = if block.get("kind").and_then(Value::as_str) == Some("endnote") {
        let note = endnote_input(block).map_err(|e| e.field("invalid endnote"))?;
        (None, Some(note))
    } else {
        let heading = block_heading(block).map_err(|e| e.field("invalid block"))?;
        (heading, None)
    };
    let id =
        non_empty_string(block.get("id"), "block id").map_err(|e| e.field("invalid block id"))?;
    let fields = required(block, "text")
        .and_then(|text| object(text, "text"))
        .map_err(|e| e.field("invalid block text"))?;
    let paragraph = measured_text(fields, mode, measure)?;
    if endnote.is_some() {
        non_empty_string(fields.get("source"), "endnote source")
            .map_err(|e| e.field("invalid endnote"))?;
    }
    Ok(DocumentBlock {
        id,
        paragraph,
        heading,
        endnote,
    })
}

fn measured_text(
    fields: &Map<String, Value>,
    mode: &str,
    measure: i32,
) -> Result<Value, ValidationError> {
    if fields.contains_key("line_extent") || fields.contains_key("writing_mode") {
        return Err(
            ValidationError::from("block text cannot override document geometry")
                .field("invalid block text"),
        );
    }
    let mut paragraph = fields.clone();
    paragraph.insert("line_extent".to_owned(), Value::from(measure));
    paragraph.insert("writing_mode".to_owned(), Value::from(mode));
    let text = Value::Object(paragraph);
    validate_text(&text, TextFormat::Document)?;
    Ok(text)
}

pub(crate) struct NoteInput<'a> {
    pub(crate) side: bool,
    pub(crate) parallel: bool,
    pub(crate) id: &'a str,
    pub(crate) target: &'a str,
    pub(crate) byte: usize,
    pub(crate) paragraph: Value,
}

fn margin_measure(width: i32, cell: i32) -> i32 {
    if cell > width {
        return 1;
    }
    let Some(spare) = width.checked_rem(cell) else {
        return 1;
    };
    width.checked_sub(spare).unwrap_or(1)
}

const fn parallel_measure(area: crate::protocol::ParallelArea, cell: i32) -> Option<i32> {
    if cell != area.cell {
        return None;
    }
    Some(area.line_extent)
}

fn note_input<'a>(
    value: &'a Value,
    grid: PageGrid,
    mode: &str,
    parallel: bool,
) -> Result<NoteInput<'a>, ValidationError> {
    let fields = object(value, "note")?;
    only_fields(fields, &["id", "kind", "text", "anchor"], "note")?;
    let side = !parallel && mode == "vertical-rl";
    let kind = if parallel {
        "parallel"
    } else if side {
        "sidenote"
    } else {
        "footnote"
    };
    required_string(fields, "kind", kind)?;
    let id = non_empty_string(fields.get("id"), "note id")?;
    let anchor = object(required(fields, "anchor")?, "anchor")?;
    only_fields(anchor, &["block_id", "offset"], "anchor")?;
    let target = non_empty_string(anchor.get("block_id"), "anchor block")?;
    let byte = offset(anchor.get("offset"), "anchor offset")?;
    let text = object(required(fields, "text")?, "note text")?;
    let dimensions = object(required(text, "size")?, "note size")?;
    let cell = positive_i32(dimensions.get("inline"), "inline")?;
    let measure = if parallel {
        let area = grid.band.ok_or("missing parallel area")?;
        parallel_measure(area, cell).ok_or("invalid parallel note cell")?
    } else {
        margin_measure(grid.metrics.line_extent, cell)
    };
    let paragraph = measured_text(text, mode, measure)?;
    let note = NoteInput {
        side,
        parallel,
        id,
        target,
        byte,
        paragraph,
    };
    let measured = object(&note.paragraph, "note text")?;
    non_empty_string(measured.get("source"), "footnote source")?;
    Ok(note)
}

pub(crate) type FigureInput<'a> = (
    AnchorInput<'a>,
    crate::protocol::Illustration,
    Option<crate::protocol::Wrap>,
);

fn wrap_input(value: &Value) -> Result<crate::protocol::Wrap, ValidationError> {
    let fields = object(value, "wrap")?;
    only_fields(fields, &["side", "gap", "minimum_cells"], "wrap")?;
    let side = match string(fields.get("side"), "side")? {
        "inline-start" => crate::protocol::Side::InlineStart,
        "inline-end" => crate::protocol::Side::InlineEnd,
        _ => return Err("invalid illustration side".into()),
    };
    let gap = fields
        .get("gap")
        .map(|n| non_negative_i32(Some(n), "gap"))
        .transpose()?;
    let minimum_cells = fields
        .get("minimum_cells")
        .map_or(Ok(9), |n| positive_i32(Some(n), "minimum_cells"))?;
    Ok(crate::protocol::Wrap {
        side,
        gap,
        minimum_cells,
    })
}

fn read_anchor(value: &Value) -> Result<(&str, usize), ValidationError> {
    let anchor = object(value, "anchor")?;
    only_fields(anchor, &["block_id", "offset"], "anchor")?;
    Ok((
        non_empty_string(anchor.get("block_id"), "anchor block")?,
        offset(anchor.get("offset"), "anchor offset")?,
    ))
}

fn table_input(value: &Value) -> Result<TableInput<'_>, ValidationError> {
    let fields = object(value, "table")?;
    only_fields(
        fields,
        &[
            "id",
            "anchor",
            "inline",
            "rows",
            "header",
            "caption",
            "gap",
            "repeat_header",
            "split_rule",
        ],
        "table",
    )?;
    let id = non_empty_string(fields.get("id"), "table id")?;
    let (target, byte) = read_anchor(required(fields, "anchor")?)?;
    let inline = positive_i32(fields.get("inline"), "inline")?;
    let heights = |name: &str| -> Result<Vec<_>, ValidationError> {
        let Some(group) = fields.get(name) else {
            return Ok(Vec::new());
        };
        array(group, name)?
            .iter()
            .map(|item| positive_i32(Some(item), "row depth"))
            .collect()
    };
    let rows = heights("rows")?;
    if rows.is_empty() {
        return Err("a table needs a data row".into());
    }
    let gap = fields
        .get("gap")
        .map(|n| non_negative_i32(Some(n), "gap"))
        .transpose()?;
    let repeat_header = if let Some(flag) = fields.get("repeat_header") {
        Some(enum_string(
            Some(flag),
            "repeat_header",
            &["page", "every"],
        )?)
    } else {
        None
    };
    let split_rule = if let Some(flag) = fields.get("split_rule") {
        Some(enum_string(
            Some(flag),
            "split_rule",
            &["continuation", "both"],
        )?)
    } else {
        None
    };
    Ok(TableInput {
        mark: AnchorInput { id, target, byte },
        inline,
        rows,
        caption: heights("caption")?,
        header: heights("header")?,
        gap,
        repeat_header: repeat_header.map(|rule| {
            if rule == "every" {
                crate::protocol::RepeatHeader::Every
            } else {
                crate::protocol::RepeatHeader::Page
            }
        }),
        split_rule: split_rule.map(|rule| {
            if rule == "both" {
                crate::protocol::SplitRule::Both
            } else {
                crate::protocol::SplitRule::Continuation
            }
        }),
    })
}

fn validate_table(value: &Value) -> Result<(), ValidationError> {
    let data = object(value, "table")?;
    only_fields(
        data,
        &[
            "anchor",
            "size",
            "caption",
            "header",
            "rows",
            "previous",
            "next",
            "leading_rule",
            "trailing_rule",
        ],
        "table",
    )?;
    read_anchor(required(data, "anchor")?)?;
    validate_size(required(data, "size")?)?;
    let (start, _) = range(required(data, "rows")?, "table rows")?;
    let previous = continuation(required(data, "previous")?)?;
    let next = continuation(required(data, "next")?)?;
    let flag = |name: &str| -> Result<bool, ValidationError> {
        required(data, name)?
            .as_bool()
            .ok_or_else(|| "table flag must be boolean".into())
    };
    let caption = flag("caption")?;
    flag("header")?;
    let trailing = flag("trailing_rule")?;
    if (start == 0) != previous.is_none()
        || (start > 0 && caption)
        || !flag("leading_rule")?
        || (next.is_none() && !trailing)
    {
        return Err("inconsistent table fragment".into());
    }
    Ok(())
}

fn figure_input(value: &Value) -> Result<FigureInput<'_>, ValidationError> {
    let fields = object(value, "illustration")?;
    only_fields(
        fields,
        &["id", "anchor", "size", "weight", "wrap"],
        "illustration",
    )?;
    let id = non_empty_string(fields.get("id"), "illustration id")?;
    let (target, byte) = read_anchor(required(fields, "anchor")?)?;
    let size = dimensions(required(fields, "size")?, "illustration size")?;
    let weight = if let Some(ratio) = fields.get("weight") {
        let [inside, outside] = array(ratio, "illustration weight")? else {
            return Err("expected two illustration weights".into());
        };
        Some([
            positive_i32(Some(inside), "inside")?,
            positive_i32(Some(outside), "outside")?,
        ])
    } else {
        None
    };
    let item = crate::protocol::Illustration { size, weight };
    let wrap = fields.get("wrap").map(wrap_input).transpose()?;
    Ok((AnchorInput { id, target, byte }, item, wrap))
}

fn validate_figure(value: &Value) -> Result<(), ValidationError> {
    let data = object(value, "illustration")?;
    only_fields(data, &["placement", "anchor", "size"], "illustration")?;
    let anchor = object(required(data, "anchor")?, "anchor")?;
    only_fields(anchor, &["block_id", "offset"], "anchor")?;
    non_empty_string(anchor.get("block_id"), "anchor block")?;
    offset(anchor.get("offset"), "anchor offset")?;
    enum_string(
        data.get("placement"),
        "placement",
        &[
            "after-reference",
            "column-foot",
            "next-column",
            "inline-start",
            "inline-end",
        ],
    )?;
    validate_size(required(data, "size")?)
}

fn check_anchors(input: &DocumentInput<'_>) -> Result<(), ValidationError> {
    let mut ids = BTreeSet::new();
    if input.blocks.iter().any(|block| !ids.insert(block.id))
        || input.notes.iter().any(|note| !ids.insert(note.id))
        || input
            .figures
            .iter()
            .any(|(figure, _, _)| !ids.insert(figure.id))
        || input.tables.iter().any(|table| !ids.insert(table.mark.id))
    {
        return Err("duplicate block identifier".into());
    }
    if input.notes.is_empty()
        && input.figures.is_empty()
        && input.tables.is_empty()
        && input.blocks.iter().all(|block| block.endnote.is_none())
    {
        return Ok(());
    }
    let mut marks = BTreeSet::new();
    for block in &input.blocks {
        if block.heading.is_some() {
            continue;
        }
        if let Some((mark, _)) = block.endnote {
            if !marks.contains(&mark) {
                return Err(
                    "an endnote must reference the start of an earlier body cluster".into(),
                );
            }
            continue;
        }
        let fields = object(&block.paragraph, "text")?;
        for value in array(required(fields, "clusters")?, "clusters")? {
            let cluster = object(value, "cluster")?;
            let (first, _) = range(required(cluster, "range")?, "cluster range")?;
            marks.insert((block.id, first));
        }
    }
    for (figure, _, _) in &input.figures {
        if !marks.contains(&(figure.target, figure.byte)) {
            return Err("an illustration must reference the start of a body cluster".into());
        }
    }
    for table in &input.tables {
        if !marks.contains(&(table.mark.target, table.mark.byte)) {
            return Err("a table must reference the start of a body cluster".into());
        }
    }
    for note in &input.notes {
        if !marks.contains(&(note.target, note.byte)) {
            return Err(if note.parallel {
                "a parallel note must reference the start of a body cluster"
            } else if note.side {
                "a sidenote must reference the start of a body cluster"
            } else {
                "a footnote must reference the start of a body cluster"
            }
            .into());
        }
    }
    Ok(())
}

fn document_items<'a>(
    document: &'a Map<String, Value>,
    key: &str,
    reason: &'static str,
) -> Result<&'a [Value], ValidationError> {
    match document.get(key) {
        None => Ok(&[]),
        Some(items) => array(items, key).map_err(|e| e.field(reason)),
    }
}

fn input_writing_mode(value: Option<&Value>) -> Result<&str, ValidationError> {
    writing_mode(value).map_err(|e| {
        e.field(if value.is_some_and(Value::is_string) {
            "invalid writing_mode"
        } else {
            "writing_mode must be a string"
        })
    })
}

fn document_fields(value: &Value) -> Result<&Map<String, Value>, ValidationError> {
    let document = object(value, "document")?;
    only_fields(
        document,
        &[
            "writing_mode",
            "page",
            "line_extent",
            "blocks",
            "notes",
            "illustrations",
            "tables",
        ],
        "document",
    )
    .map_err(|e| e.field("unexpected document field"))?;
    Ok(document)
}

fn empty_document(
    document: &Map<String, Value>,
    grid: Option<PageSettings>,
) -> Result<DocumentInput<'_>, ValidationError> {
    let labels = document
        .get("page")
        .and_then(|page| page.get("labels"))
        .map(page_labels)
        .transpose()
        .map_err(|e| e.field("invalid page labels"))?;
    let input = DocumentInput {
        grid,
        labels,
        blocks: Vec::new(),
        notes: Vec::new(),
        figures: Vec::new(),
        tables: Vec::new(),
    };
    if input.labels.as_ref().is_some_and(|(copy, number, ..)| {
        copy.odd.is_none() && (copy.even.is_some() || number.is_none())
    }) {
        return Err(ValidationError::message("invalid page labels"));
    }
    Ok(input)
}

fn invalid_area() -> ValidationError {
    ValidationError::from(
        "parallel notes need positive cells and counts, nonnegative gaps and a compatible edge",
    )
}

fn parallel_edge(name: &str) -> Result<crate::protocol::ParallelNoteEdge, ValidationError> {
    use crate::protocol::ParallelNoteEdge;
    Ok(match name {
        "head" => ParallelNoteEdge::Head,
        "foot" => ParallelNoteEdge::Foot,
        "right" => ParallelNoteEdge::Right,
        "fore-edge" => ParallelNoteEdge::ForeEdge,
        _ => return Err("invalid parallel note edge".into()),
    })
}

fn parallel_grid(
    page: &Value,
    grid: PageGrid,
    mode: crate::protocol::WritingMode,
) -> Result<PageGrid, ValidationError> {
    let Some(value) = page.get("parallel_area") else {
        return Ok(grid);
    };
    let fields = object(value, "parallel_area")?;
    only_fields(
        fields,
        &[
            "edge",
            "em",
            "characters_per_line",
            "line_gap",
            "note_gap",
            "clearance",
            "adjustment",
        ],
        "parallel_area",
    )?;
    let edge = parallel_edge(string(fields.get("edge"), "edge")?)?;
    let cell = positive_i32(fields.get("em"), "em")?;
    let count = positive_i32(fields.get("characters_per_line"), "characters_per_line")?;
    let line_extent = cell.checked_mul(count).ok_or_else(invalid_area)?;
    if edge.writing_mode() != mode {
        return Err("parallel note edge conflicts with writing mode".into());
    }
    let distance = |name| {
        fields
            .get(name)
            .map(|v| non_negative_i32(Some(v), name))
            .transpose()
    };
    let half = cell
        .checked_sub(cell.div_euclid(2))
        .ok_or_else(invalid_area)?;
    let line = distance("line_gap")?.unwrap_or(half);
    let between = distance("note_gap")?;
    let clearance = distance("clearance")?;
    let selected = fields
        .get("adjustment")
        .map(|v| string(Some(v), "adjustment"))
        .transpose()?;
    let spread = match selected {
        Some("spread") => {
            if mode != crate::protocol::WritingMode::VerticalRl {
                return Err(invalid_area());
            }
            true
        },
        None | Some("page") => false,
        _ => return Err("invalid parallel note adjustment".into()),
    };
    let mut metrics = grid.metrics;
    let body = metrics.body.em;
    if cell >= body {
        return Err(invalid_grid());
    }
    let gap = clearance
        .or_else(|| body.checked_add(body))
        .ok_or_else(invalid_grid)?;
    let extra = line_extent.checked_add(gap).ok_or_else(invalid_grid)?;
    metrics.size.inline = metrics
        .size
        .inline
        .checked_add(extra)
        .ok_or_else(invalid_grid)?;
    Ok(PageGrid {
        metrics,
        band: Some(crate::protocol::ParallelArea {
            edge,
            cell,
            characters: count,
            line_extent,
            line_gap: line,
            note_gap: between.unwrap_or(line),
            clearance,
            spread,
        }),
    })
}

pub(crate) fn read_document_grid(value: &Value) -> Result<DocumentInput<'_>, ValidationError> {
    let document = object(value, "document")?;
    let Some(page) = document.get("page") else {
        return empty_document(document, None);
    };
    let mode = input_writing_mode(document.get("writing_mode"))?;
    let dimensions = page_grid(page)?;
    let limits = line_minima(page)?;
    let direction = match mode {
        "horizontal-tb" => crate::protocol::WritingMode::HorizontalTb,
        "vertical-rl" => crate::protocol::WritingMode::VerticalRl,
        _ => return Err("unknown writing mode".into()),
    };
    let dimensions = parallel_grid(page, dimensions, direction)
        .map_err(|e| e.field("invalid parallel note area"))?;
    empty_document(document, Some((dimensions, direction, limits)))
}

pub(crate) fn read_document(value: &Value) -> Result<DocumentInput<'_>, ValidationError> {
    let document = document_fields(value)?;
    let mode = input_writing_mode(document.get("writing_mode"))?;
    if document.contains_key("page") == document.contains_key("line_extent") {
        return Err(ValidationError::message(
            "expected a page grid or a line extent",
        ));
    }
    let mut input = read_document_grid(value)?;
    let grid = input.grid;
    let measure = match grid {
        Some((page, ..)) => page.metrics.line_extent,
        None => positive_i32(document.get("line_extent"), "line_extent")
            .map_err(|e| e.field("invalid line_extent"))?,
    };
    input.blocks = required(document, "blocks")
        .and_then(|v| array(v, "blocks"))
        .map_err(|e| e.field("invalid blocks"))?
        .iter()
        .map(|item| paragraph_block(item, mode, measure))
        .collect::<Result<Vec<_>, _>>()?;
    for item in document_items(document, "notes", "invalid notes")? {
        if item.get("kind").and_then(Value::as_str) == Some("parallel") {
            let (page, _, _) = grid
                .filter(|(page, ..)| page.band.is_some())
                .ok_or_else(|| {
                    ValidationError::message("a parallel note requires a reserved area on the page")
                })?;
            input.notes.push(
                note_input(item, page, mode, true)
                    .map_err(|e| e.or_field("invalid parallel note"))?,
            );
            continue;
        }
        let side = item.get("kind").and_then(Value::as_str) == Some("sidenote");
        let required = if side {
            "a sidenote requires a vertical page"
        } else {
            "a footnote requires a horizontal page"
        };
        let (page, _, _) = grid
            .filter(|_| side == (mode == "vertical-rl"))
            .ok_or_else(|| ValidationError::message(required))?;
        let reason = if side {
            "invalid sidenote"
        } else {
            "invalid footnote"
        };
        input
            .notes
            .push(note_input(item, page, mode, false).map_err(|e| e.or_field(reason))?);
    }
    for picture in document_items(document, "illustrations", "invalid illustrations")? {
        grid.ok_or_else(|| ValidationError::message("an illustration requires a page"))?;
        input
            .figures
            .push(figure_input(picture).map_err(|e| e.field("invalid illustration"))?);
    }
    for table in document_items(document, "tables", "invalid tables")? {
        if grid.is_none() {
            return Err(ValidationError::message("a table requires a page"));
        }
        input
            .tables
            .push(table_input(table).map_err(|e| e.field("invalid table"))?);
    }
    if input.grid.is_none() && input.blocks.iter().any(|block| block.heading.is_some()) {
        return Err(ValidationError::message(
            "a block heading needs a page grid",
        ));
    }
    if input.grid.is_none() && input.blocks.iter().any(|block| block.endnote.is_some()) {
        return Err(ValidationError::message("an endnote needs a page grid"));
    }
    check_anchors(&input)?;
    Ok(input)
}

fn validate_columns(
    columns: &[Value],
    number: usize,
    lines: &[Value],
    cursor: &mut usize,
) -> Result<(), ValidationError> {
    let mut previous = None;
    for item in columns {
        let column = object(item, "column")?;
        only_fields(column, &["index", "lines"], "column")?;
        let (start, end) = range(required(column, "lines")?, "column lines")?;
        let index = offset(column.get("index"), "column index")?;
        if previous.is_some_and(|prior| prior >= index) || start != *cursor {
            return Err("columns must partition the lines in order".into());
        }
        for row in lines
            .get(start..end)
            .ok_or("column exceeds the line array")?
        {
            if offset(row.get("page"), "page")? != number
                || offset(row.get("column"), "column")? != index
            {
                return Err("line belongs to a different page or column".into());
            }
        }
        previous = Some(index);
        *cursor = end;
    }
    Ok(())
}

pub(crate) fn page_out_of_order(
    index: usize,
    next: usize,
    previous: Option<&str>,
    page: (usize, &str),
) -> bool {
    let (number, side) = page;
    number != next || index != next.div_euclid(2) || previous == Some(side)
}

fn validate_labels(page: &Map<String, Value>, blank: bool) -> Result<(), ValidationError> {
    for name in ["running_head", "page_number"] {
        if let Some(value) = page.get(name) {
            if blank {
                return Err("a blank page cannot carry labels".into());
            }
            let label = object(value, name)?;
            only_fields(label, &["text", "size", "writing_mode", "x", "y"], name)?;
            non_empty_string(label.get("text"), name)?;
            validate_size(required(label, "size")?)?;
            input_writing_mode(label.get("writing_mode"))?;
            i32_value(label.get("x"), "label x")?;
            i32_value(label.get("y"), "label y")?;
        }
    }
    Ok(())
}

fn validate_spreads(spreads: &[Value], lines: &[Value]) -> Result<(), ValidationError> {
    let mut next = 1_usize;
    let mut cursor = 0_usize;
    let mut previous = None;
    for (index, item) in spreads.iter().enumerate() {
        let spread = object(item, "spread")?;
        only_fields(spread, &["index", "pages"], "spread")?;
        let pages = array(required(spread, "pages")?, "pages")?;
        if offset(spread.get("index"), "spread index")? != index || pages.is_empty() {
            return Err("invalid spread".into());
        }
        for leaf in pages {
            let page = object(leaf, "page")?;
            only_fields(
                page,
                &["number", "side", "columns", "running_head", "page_number"],
                "page",
            )?;
            let side = enum_string(page.get("side"), "side", &["left", "right"])?;
            let number = offset(page.get("number"), "page number")?;
            if page_out_of_order(index, next, previous, (number, side)) {
                return Err("invalid page progression".into());
            }
            let columns = array(required(page, "columns")?, "columns")?;
            validate_labels(page, columns.is_empty())?;
            validate_columns(columns, next, lines, &mut cursor)?;
            previous = Some(side);
            next = next.checked_add(1).ok_or("too many pages")?;
        }
    }
    if cursor != lines.len() {
        return Err("unplaced document line".into());
    }
    Ok(())
}

type Address = (usize, usize);

fn continuation(value: &Value) -> Result<Option<Address>, ValidationError> {
    if value.is_null() {
        return Ok(None);
    }
    offset_pair(value, "footnote continuation").map(Some)
}

fn facing_page(page: usize) -> Result<usize, ValidationError> {
    if page.rem_euclid(2) != 0 {
        return Err("a parallel note cannot precede its reference spread".into());
    }
    page.checked_add(1)
        .ok_or_else(|| "missing facing page".into())
}

fn validate_separator(
    value: &Value,
    (top, side): (i32, bool),
    first: bool,
) -> Result<(), ValidationError> {
    if !first {
        return if value.is_null() {
            Ok(())
        } else {
            Err("repeated footnote separator".into())
        };
    }
    let rule = object(value, "footnote separator")?;
    only_fields(
        rule,
        &["x", "y", "length", "thickness"],
        "footnote separator",
    )?;
    let x = non_negative_i32(rule.get("x"), "separator x")?;
    positive_i32(rule.get("length"), "separator length")?;
    let y = non_negative_i32(rule.get("y"), "separator y")?;
    let thickness = positive_i32(rule.get("thickness"), "separator thickness")?;
    if side {
        if x < top || x.checked_add(thickness).is_none() {
            return Err("sidenote separator overlaps the note".into());
        }
    } else if y.checked_add(thickness).is_none_or(|edge| edge > top) {
        return Err("footnote separator overlaps the note".into());
    }
    Ok(())
}

struct Part<'a> {
    id: &'a str,
    mark: (&'a str, usize),
    at: Address,
    next: Option<Address>,
    end: usize,
}

#[derive(Clone, Copy)]
enum NoteChannel {
    Margin,
    End,
    Parallel,
}

#[derive(Default)]
struct Footnotes<'a> {
    note_kind: Option<&'static str>,
    marks: BTreeSet<(&'a str, usize)>,
    ids: BTreeSet<&'a str>,
    body: BTreeSet<&'a str>,
    last: Option<Part<'a>>,
    endnote: Option<Part<'a>>,
    parallel: Option<Part<'a>>,
    pending: BTreeSet<(usize, &'a str, usize)>,
}

impl<'a> Footnotes<'a> {
    fn body_line(&mut self, id: &'a str, line: &Value, at: Address) -> Result<(), ValidationError> {
        if self.ids.contains(id) || self.last.as_ref().is_some_and(|last| last.at == at) {
            return Err("invalid body line after a footnote".into());
        }
        if self.endnote.take().is_some_and(|part| part.next.is_some()) {
            return Err("interrupted endnote".into());
        }
        self.body.insert(id);
        let line = object(line, "body line")?;
        for item in array(required(line, "clusters")?, "body clusters")? {
            let cluster = object(item, "cluster placement")?;
            let (start, _) = range(required(cluster, "range")?, "cluster range")?;
            self.marks.insert((id, start));
            self.pending.remove(&(at.0, id, start));
        }
        Ok(())
    }

    fn verify_link(
        &mut self,
        part: &Part<'a>,
        (start, previous): (usize, Option<Address>),
        channel: NoteChannel,
    ) -> Result<(), ValidationError> {
        let prior = match channel {
            NoteChannel::End => &self.endnote,
            NoteChannel::Margin => &self.last,
            NoteChannel::Parallel => &self.parallel,
        };
        if let Some(last) = prior {
            if last.id == part.id {
                let moved = last.at != part.at;
                if last.mark != part.mark
                    || last.end != start
                    || last.next != moved.then_some(part.at)
                    || previous != moved.then_some(last.at)
                {
                    return Err("inconsistent footnote continuation".into());
                }
                return Ok(());
            }
            if last.next.is_some() {
                return Err("missing footnote continuation".into());
            }
        }
        if start != 0
            || previous.is_some()
            || self.body.contains(part.id)
            || !self.ids.insert(part.id)
        {
            return Err("invalid note reference".into());
        }
        if !self.marks.contains(&part.mark) {
            if !matches!(channel, NoteChannel::Parallel) {
                return Err("missing note reference".into());
            }
            let page = part.at.0;
            let next = facing_page(page)?;
            self.pending.insert((next, part.mark.0, part.mark.1));
        }
        Ok(())
    }

    fn unruled_note(
        &mut self,
        row: &'a Map<String, Value>,
        (id, at): (&'a str, Address),
        parallel: bool,
    ) -> Result<(), ValidationError> {
        if row.contains_key("footnote")
            || row.contains_key("sidenote")
            || (parallel && row.contains_key("endnote"))
            || (!parallel && self.last.as_ref().is_some_and(|part| part.at == at))
        {
            return Err("conflicting note roles".into());
        }
        let kind = if parallel { "parallel_note" } else { "endnote" };
        positive_i32(row.get("measure"), "note measure")?;
        let fields = object(required(row, kind)?, kind)?;
        only_fields(fields, &["anchor", "previous", "next"], kind)?;
        let mark = read_anchor(required(fields, "anchor")?)?;
        let line = object(required(row, "line")?, "note line")?;
        if parallel {
            positive_i32(line.get("block_extent"), "parallel note depth")?;
        }
        let (start, end) = range(required(line, "range")?, "note range")?;
        let next = continuation(required(fields, "next")?)?;
        let previous = continuation(required(fields, "previous")?)?;
        let part = Part {
            id,
            mark,
            at,
            next,
            end,
        };
        if parallel {
            self.verify_link(&part, (start, previous), NoteChannel::Parallel)?;
            self.parallel = Some(part);
        } else {
            self.verify_link(&part, (start, previous), NoteChannel::End)?;
            self.endnote = Some(part);
        }
        Ok(())
    }

    fn record(&mut self, row: &'a Map<String, Value>) -> Result<(), ValidationError> {
        let at = (
            offset(row.get("page"), "page")?,
            offset(row.get("column"), "column")?,
        );
        let id = non_empty_string(row.get("block_id"), "block id")?;
        if row.contains_key("illustration") || row.contains_key("table") {
            return Ok(());
        }
        let line = required(row, "line")?;
        if row.contains_key("parallel_note") {
            return self.unruled_note(row, (id, at), true);
        }
        if self.parallel.as_ref().is_some_and(|part| part.at == at) {
            return Err("text after a parallel note in the same column".into());
        }
        if row.contains_key("endnote") {
            return self.unruled_note(row, (id, at), false);
        }
        let side = row.contains_key("sidenote");
        let kind = if side { "sidenote" } else { "footnote" };
        let Some(data) = row.get(kind) else {
            return self.body_line(id, line, at);
        };
        if (side && row.contains_key("footnote"))
            || self
                .note_kind
                .replace(kind)
                .is_some_and(|previous| previous != kind)
        {
            return Err("mixed footnotes and sidenotes".into());
        }
        let fields = object(data, "footnote")?;
        only_fields(fields, &["anchor", "previous", "next", "rule"], "footnote")?;
        let anchor = object(required(fields, "anchor")?, "anchor")?;
        only_fields(anchor, &["block_id", "offset"], "anchor")?;
        let mark = (
            non_empty_string(anchor.get("block_id"), "anchor block")?,
            offset(anchor.get("offset"), "anchor offset")?,
        );
        let (start, end) = range(
            required(object(line, "footnote line")?, "range")?,
            "footnote range",
        )?;
        let first = self.last.as_ref().is_none_or(|last| last.at != at);
        let edge = if side {
            let x = non_negative_i32(row.get("x"), "x")?;
            let depth = positive_i32(line.get("block_extent"), "sidenote depth")?;
            x.checked_add(depth).ok_or("invalid sidenote position")?
        } else {
            non_negative_i32(row.get("y"), "y")?
        };
        validate_separator(required(fields, "rule")?, (edge, side), first)?;
        let next = continuation(required(fields, "next")?)?;
        let part = Part {
            id,
            mark,
            at,
            next,
            end,
        };
        self.verify_link(
            &part,
            (start, continuation(required(fields, "previous")?)?),
            NoteChannel::Margin,
        )?;
        self.last = Some(part);
        Ok(())
    }
}

fn validate_footnotes(lines: &[Value]) -> Result<(), ValidationError> {
    if lines.iter().any(|row| {
        row.get("footnote").is_some()
            || row.get("sidenote").is_some()
            || row.get("endnote").is_some()
            || row.get("parallel_note").is_some()
    }) {
        let mut notes = Footnotes::default();
        for row in lines {
            notes.record(object(row, "document line")?)?;
        }
        if notes.endnote.is_some_and(|part| part.next.is_some()) {
            return Err("dangling endnote continuation".into());
        }
        if notes.last.is_some_and(|part| part.next.is_some()) {
            return Err("dangling footnote continuation".into());
        }
        if !notes.pending.is_empty() || notes.parallel.is_some_and(|part| part.next.is_some()) {
            return Err("missing parallel note reference or continuation".into());
        }
    }
    Ok(())
}

fn validate_document_rows(
    response: &Map<String, Value>,
    paginated: bool,
) -> Result<(), ValidationError> {
    let spreads = array(required(response, "spreads")?, "spreads")?;
    let lines = array(required(response, "lines")?, "lines")?;
    if paginated {
        validate_spreads(spreads, lines)?;
        validate_footnotes(lines)?;
    } else if !spreads.is_empty() {
        return Err("continuous layout contains pages".into());
    }
    for item in lines {
        let row = object(item, "document line")?;
        if paginated {
            if let Some(table) = row.get("table") {
                only_fields(
                    row,
                    &["block_id", "table", "page", "column", "x", "y"],
                    "table row",
                )?;
                non_empty_string(row.get("block_id"), "table id")?;
                non_negative_i32(row.get("x"), "x")?;
                non_negative_i32(row.get("y"), "y")?;
                validate_table(table)?;
                continue;
            }
            if let Some(figure) = row.get("illustration") {
                only_fields(
                    row,
                    &["block_id", "illustration", "page", "column", "x", "y"],
                    "illustration row",
                )?;
                non_empty_string(row.get("block_id"), "illustration id")?;
                non_negative_i32(row.get("x"), "x")?;
                non_negative_i32(row.get("y"), "y")?;
                validate_figure(figure)?;
                continue;
            }
            if let Some(width) = row.get("measure") {
                positive_i32(Some(width), "measure")?;
            }
            if let Some(before) = row.get("interlinear_before") {
                positive_i32(Some(before), "interlinear_before")?;
            }
            only_fields(
                row,
                &[
                    "block_id",
                    "line",
                    "page",
                    "column",
                    "x",
                    "y",
                    "footnote",
                    "sidenote",
                    "endnote",
                    "parallel_note",
                    "measure",
                    "interlinear_before",
                ],
                "document line",
            )?;
            non_negative_i32(row.get("x"), "x")?;
            non_negative_i32(row.get("y"), "y")?;
        } else {
            only_fields(row, &["block_id", "line"], "document line")?;
        }
        non_empty_string(row.get("block_id"), "block id")?;
        validate_line(required(row, "line")?)?;
    }
    Ok(())
}

pub(crate) fn expected_grid(
    grid: Option<PageSettings>,
    expected: &Value,
) -> Result<(), ValidationError> {
    if let Some(dimensions) = expected.get("grid") {
        if let Some(((page, _, _), rows)) =
            grid.zip(expected.get("lines").and_then(Value::as_array))
        {
            let columns = page.metrics.body.counts.columns;
            for row in rows {
                if non_negative_i32(row.get("column"), "column")? >= columns {
                    return Err("column outside the page grid".into());
                }
            }
        }
        let actual = grid.map(|(page, mode, _)| {
            let inline = page.metrics.size.inline;
            let block = page.metrics.size.block;
            let (width, height) = match mode {
                crate::protocol::WritingMode::HorizontalTb => (inline, block),
                crate::protocol::WritingMode::VerticalRl => (block, inline),
            };
            serde_json::json!({"width":width, "height":height, "line_extent":page.metrics.line_extent})
        });
        if actual.as_ref().unwrap_or(&Value::Null) != dimensions {
            return Err("the expected grid differs from the request".into());
        }
    }
    Ok(())
}

pub(crate) fn validate_document_response(value: &Value) -> Result<(), ValidationError> {
    let response = object(value, "document response")?;
    if let Some(refusal) = response.get("refusal") {
        only_fields(response, &["refusal"], "document refusal")?;
        let mut body = object(refusal, "refusal")?.clone();
        non_empty_string(body.remove("block_id").as_ref(), "block id")?;
        if matches!(
            body.get("code").and_then(Value::as_str),
            Some(
                "layout.illustration-does-not-fit"
                    | "layout.table-does-not-fit"
                    | "layout.label-does-not-fit"
            )
        ) {
            only_fields(&body, &["code", "range"], "illustration refusal")?;
            if offset_pair(required(&body, "range")?, "illustration range")? != (0, 0) {
                return Err("the item has no text range".into());
            }
            return Ok(());
        }
        if body
            .get("code")
            .and_then(Value::as_str)
            .is_some_and(|code| {
                matches!(
                    code,
                    "layout.footnote-does-not-fit"
                        | "layout.sidenote-does-not-fit"
                        | "layout.line-does-not-fit"
                )
            })
        {
            only_fields(&body, &["code", "range"], "footnote refusal")?;
            range(required(&body, "range")?, "footnote range")?;
            return Ok(());
        }
        if matches!(
            body.get("code").and_then(Value::as_str),
            Some(
                "compose.construct-limit"
                    | "compose.tab-stop-limit"
                    | "compose.transition-limit"
                    | "layout.heading-does-not-fit"
            )
        ) {
            only_fields(&body, &["code", "range"], "paragraph refusal")?;
            let (start, _) = offset_pair(required(&body, "range")?, "paragraph range")?;
            if start != 0 {
                return Err("partial paragraph refusal".into());
            }
            return Ok(());
        }
        return validate_response(&serde_json::json!({"refusal":body}));
    }
    only_fields(
        response,
        &["grid", "lines", "spreads", "diagnostics"],
        "document response",
    )?;
    let grid = required(response, "grid")?;
    if !grid.is_null() {
        let grid = object(grid, "grid")?;
        only_fields(grid, &["width", "height", "line_extent"], "grid")?;
        for key in ["width", "height", "line_extent"] {
            positive_i32(grid.get(key), key)?;
        }
    }
    validate_document_rows(response, !grid.is_null())?;
    for item in array(required(response, "diagnostics")?, "diagnostics")? {
        let note = object(item, "document diagnostic")?;
        only_fields(note, &["block_id", "diagnostic"], "document diagnostic")?;
        non_empty_string(note.get("block_id"), "block id")?;
        validate_diagnostic(required(note, "diagnostic")?)?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RuleError<'a> {
    InvalidName,
    Repeated(&'a str),
}

pub(crate) fn unique_rules<'a>(
    rules: impl Iterator<Item = Option<&'a str>>,
    mut insert: impl FnMut(&'a str) -> bool,
) -> Result<(), RuleError<'a>> {
    for label in rules {
        let rule = label
            .filter(|rule| !rule.is_empty())
            .ok_or(RuleError::InvalidName)?;
        if !insert(rule) {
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

pub(crate) fn required_string(
    object: &Map<String, Value>,
    name: &str,
    expected: &str,
) -> Result<(), ValidationError> {
    match object.get(name).and_then(Value::as_str) {
        Some(actual) if actual == expected => Ok(()),
        actual => Err(mismatch(name, actual, format_args!("{expected:?}"))),
    }
}

const REQUEST_FIELDS: &[&str] = &[
    "source",
    "size",
    "frame",
    "clusters",
    "line_extent",
    "breaks",
    "constructs",
    "tab_stops",
    "first_line_indent",
    "alignment",
    "widow_minimum_clusters",
    "writing_mode",
    "style",
];

const SHAPED_TEXT_FIELDS: &[&str] = &["source", "size", "frame", "clusters"];

const STYLE_CHOICES: &[(&str, &[&str])] = &[
    (
        "kinsoku.level",
        &["very-loose", "loose", "strict", "very-strict"],
    ),
    (
        "adjustment.reduction_table",
        &["table-3", "table-4", "table-5"],
    ),
    ("spacing.line_end_punctuation", &["half-em", "solid"]),
    ("spacing.line_end_full_stop_comma", &["preferred", "jis"]),
    (
        "spacing.line_head_opening_bracket",
        &["pattern-1", "pattern-2", "pattern-3"],
    ),
    ("ruby.overhang_kana", &["kana", "jis", "any", "none"]),
    ("ruby.overhang_indent", &["permitted", "prohibited"]),
    ("ruby.alignment", &["nakatsuki", "katatsuki"]),
    ("ruby.group_distribution", &["jis", "flush"]),
    ("ruby.jukugo_layout", &["group", "phonetic"]),
    (
        "kinsoku.iteration_mark_at_line_head",
        &["prohibited", "permitted", "replaced"],
    ),
    ("adjustment.hanging_punctuation", &["none", "hanging"]),
    (
        "kinsoku.grouped_numeral_before_western",
        &["breakable", "unbreakable"],
    ),
    ("spacing.inseparable_kind", &["mark-family", "member"]),
    (
        "spacing.sentence_medial_dividing_mark",
        &["solid", "quarter-em"],
    ),
    (
        "adjustment.japanese_latin_expansion_ceiling",
        &["half-em", "third-em", "rigid"],
    ),
    ("adjustment.expansion_order", &["jis", "implementation"]),
    (
        "adjustment.preference",
        &["least-adjustment", "even-texture"],
    ),
    ("adjustment.remainder", &["leading", "trailing"]),
    (
        "classification.unlisted_code_point",
        &["by-frame", "ideographic"],
    ),
    (
        "classification.ambiguous_context",
        &["lowest-class", "highest-class"],
    ),
    (
        "classification.grouped_numeral_qualification",
        &["by-width", "by-role"],
    ),
    ("kinsoku.relaxation_mechanism", &["reclassify", "matrix"]),
];

const PROFILES: &[&str] = &[
    "jlreq-2020",
    "book-2020",
    "magazine-2020",
    "newspaper-2020",
    "jis-reading-2020",
];

#[derive(Clone, Copy)]
enum TextFormat {
    Paragraph,
    Document,
}

pub(crate) fn validate_request(value: &Value) -> Result<(), ValidationError> {
    validate_text(value, TextFormat::Paragraph)
}

fn validate_text(value: &Value, format: TextFormat) -> Result<(), ValidationError> {
    let request = object(value, "request")?;
    only_fields(request, REQUEST_FIELDS, "request")
        .map_err(|e| e.field("unexpected request field"))?;
    validate_shaped_text(request, "request")?;
    let line_extent = positive_i32(request.get("line_extent"), "line_extent")
        .map_err(|e| e.field("invalid line_extent"))?;

    let source = string(request.get("source"), "source")?;
    validate_items(request, "breaks", |entry| validate_break(entry, source))
        .map_err(|e| e.field("invalid breaks"))?;
    validate_items(request, "constructs", |entry| {
        validate_construct(entry, source, format)
    })
    .map_err(|e| e.field("invalid constructs"))?;
    validate_items(request, "tab_stops", validate_tab_stop)
        .map_err(|e| e.field("invalid tab_stops"))?;
    if let Some(first) = request.get("first_line_indent") {
        let indent = non_negative_i32(Some(first), "first_line_indent")
            .map_err(|e| e.field("invalid first_line_indent"))?;
        if indent >= line_extent {
            return Err(ValidationError::from(
                "first_line_indent must be smaller than line_extent",
            )
            .field("invalid first_line_indent"));
        }
    }
    if let Some(alignment) = request.get("alignment") {
        enum_string(
            Some(alignment),
            "alignment",
            &["start", "center", "end", "justify"],
        )
        .map_err(|e| e.field("invalid alignment"))?;
    }
    if let Some(widow) = request.get("widow_minimum_clusters") {
        positive_u16(Some(widow), "widow_minimum_clusters")
            .map_err(|e| e.field("invalid widow_minimum_clusters"))?;
    }
    if let Some(mode) = request.get("writing_mode") {
        input_writing_mode(Some(mode))?;
    }
    if let Some(style) = request.get("style") {
        validate_style(style).map_err(|e| e.field("invalid style"))?;
    }
    Ok(())
}

fn validate_items(
    request: &Map<String, Value>,
    name: &str,
    check: impl Fn(&Value) -> Result<(), ValidationError>,
) -> Result<(), ValidationError> {
    if let Some(items) = request.get(name) {
        for entry in array(items, name)? {
            check(entry)?;
        }
    }
    Ok(())
}

fn validate_break(value: &Value, source: &str) -> Result<(), ValidationError> {
    let entry = object(value, "break")?;
    only_fields(entry, &["offset", "kind"], "break")?;
    let offset = offset(entry.get("offset"), "break offset")?;
    if offset == 0 || offset >= source.len() || !source.is_char_boundary(offset) {
        return Err("break offset must be an internal UTF-8 boundary".into());
    }
    enum_string(
        entry.get("kind"),
        "break kind",
        &["allowed", "mandatory", "discretionary"],
    )?;
    Ok(())
}

/// Paragraph refusal codes shared by the two protocol versions.
const REFUSAL_CODES: &[&str] = &[
    "input.break-inside-construct",
    "compose.construct-limit",
    "compose.tab-stop-limit",
    "compose.transition-limit",
];

/// A response body: a layout, which is its `lines` and `diagnostics`, or a `refusal` and nothing beside it.
///
/// A refusal holds one of [`REFUSAL_CODES`] and the byte range it refuses, which is empty when it names one offset.
pub(crate) fn validate_response(value: &Value) -> Result<(), ValidationError> {
    let response = object(value, "response")?;
    if let Some(body) = response.get("refusal") {
        only_fields(response, &["refusal"], "refusal response")?;
        let refusal = object(body, "refusal")?;
        only_fields(refusal, &["code", "range"], "refusal")?;
        let code = enum_string(refusal.get("code"), "refusal code", REFUSAL_CODES)?;
        let (start, end) = offset_pair(required(refusal, "range")?, "refusal range")?;
        if start > end {
            return Err("refusal range must be ordered".into());
        }
        if code != "input.break-inside-construct" && start != 0 {
            return Err("partial paragraph refusal".into());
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

fn validate_shaped_text(shaped: &Map<String, Value>, name: &str) -> Result<(), ValidationError> {
    let source = string(shaped.get("source"), &format!("{name} source"))
        .map_err(|e| e.field("request source must be a string"))?;
    let value = required(shaped, "size").map_err(|e| e.field("invalid request size"))?;
    validate_size(value)?;
    frame(shaped.get("frame")).map_err(|e| e.field("invalid request frame"))?;
    validate_input_clusters(shaped, source).map_err(|e| e.field("invalid request clusters"))
}

fn validate_input_clusters(
    shaped: &Map<String, Value>,
    source: &str,
) -> Result<(), ValidationError> {
    let clusters = array(required(shaped, "clusters")?, "clusters")?;
    let mut expected_start = 0_usize;
    for entry in clusters {
        let cluster = object(entry, "cluster")?;
        only_fields(
            cluster,
            &["range", "advance", "size", "frame", "role"],
            "cluster",
        )?;
        let (start, end) = range(required(cluster, "range")?, "cluster range")?;
        if start != expected_start || end > source.len() {
            return Err("cluster ranges must cover the source exactly in order".into());
        }
        if !source.is_char_boundary(start) || !source.is_char_boundary(end) {
            return Err("cluster range must use UTF-8 boundaries".into());
        }
        non_negative_i32(cluster.get("advance"), "cluster advance")?;
        if let Some(value) = cluster.get("size") {
            validate_size(value)?;
        }
        if let Some(value) = cluster.get("frame") {
            frame(Some(value))?;
        }
        if let Some(value) = cluster.get("role") {
            enum_string(
                Some(value),
                "cluster role",
                &[
                    "text",
                    "decimal-point",
                    "digit-group-separator",
                    "sentence-medial",
                    "sentence-terminator",
                    "grouped-numeral",
                    "unit-symbol",
                    "quantity-symbol",
                    "formula",
                    "warichu-bracket",
                ],
            )?;
        }
        expected_start = end;
    }
    if expected_start != source.len() {
        return Err("cluster ranges must cover the source exactly in order".into());
    }
    Ok(())
}

fn validate_annotation<'a>(value: &'a Value, name: &str) -> Result<&'a str, ValidationError> {
    let annotation = object(value, name)?;
    only_fields(annotation, SHAPED_TEXT_FIELDS, name)?;
    validate_shaped_text(annotation, name)?;
    string(annotation.get("source"), name)
}

fn annotated_fields(
    construct: &Map<String, Value>,
    kind: &str,
    format: TextFormat,
) -> Result<(), ValidationError> {
    if kind == "script" && matches!(format, TextFormat::Document) {
        only_fields(
            construct,
            &["kind", "range", "annotation", "position"],
            "script construct",
        )?;
        if let Some(side) = construct.get("position") {
            enum_string(Some(side), "script position", &["superscript", "subscript"])?;
        }
        Ok(())
    } else {
        only_fields(
            construct,
            &["kind", "range", "annotation"],
            "annotated construct",
        )
    }
}

fn validate_construct(
    value: &Value,
    source: &str,
    format: TextFormat,
) -> Result<(), ValidationError> {
    let construct = object(value, "construct")?;
    let kind = string(construct.get("kind"), "construct kind")?;
    let base_fields = &["kind", "range"];
    match kind {
        "ruby" => {
            only_fields(
                construct,
                &["kind", "range", "ruby_kind", "annotation", "runs"],
                "ruby construct",
            )?;
            let base = validate_source_range(construct, source, "construct range")?;
            enum_string(
                construct.get("ruby_kind"),
                "ruby kind",
                &["mono", "group", "jukugo"],
            )?;
            let reading =
                validate_annotation(required(construct, "annotation")?, "ruby annotation")?;
            for run in array(required(construct, "runs")?, "ruby runs")? {
                let run = object(run, "ruby run")?;
                only_fields(run, &["base", "annotation"], "ruby run")?;
                validate_ruby_slice(required(run, "base")?, source, base)?;
                validate_ruby_slice(required(run, "annotation")?, reading, (0, reading.len()))?;
            }
        },
        "emphasis-dots" => {
            only_fields(construct, &["kind", "range", "mark"], "emphasis construct")?;
            validate_source_range(construct, source, "construct range")?;
            one_char(construct.get("mark"), "emphasis mark")?;
        },
        "furiwake" => {
            only_fields(
                construct,
                &["kind", "range", "columns", "line_gap"],
                "furiwake construct",
            )?;
            validate_source_range(construct, source, "construct range")?;
            positive_u16(construct.get("columns"), "furiwake columns")?;
            non_negative_i32(construct.get("line_gap"), "furiwake line gap")?;
        },
        "jidori" => {
            only_fields(construct, &["kind", "range", "cells"], "jidori construct")?;
            validate_source_range(construct, source, "construct range")?;
            positive_u16(construct.get("cells"), "jidori cells")?;
        },
        "reference-mark" | "script" => {
            annotated_fields(construct, kind, format)?;
            validate_source_range(construct, source, "construct range")?;
            validate_annotation(required(construct, "annotation")?, "construct annotation")?;
        },
        "tate-chu-yoko" | "warichu" | "formula" => {
            only_fields(construct, base_fields, "construct")?;
            validate_source_range(construct, source, "construct range")?;
        },
        _ => return Err(format!("unknown construct kind {kind:?}").into()),
    }
    Ok(())
}

fn validate_source_range(
    object: &Map<String, Value>,
    source: &str,
    name: &str,
) -> Result<(usize, usize), ValidationError> {
    let (start, end) = range(required(object, "range")?, name)?;
    if end > source.len() || !source.is_char_boundary(start) || !source.is_char_boundary(end) {
        return Err(format!("{name} must be a source UTF-8 range").into());
    }
    Ok((start, end))
}

fn invalid_ruby_slice(
    text: &str,
    (first, limit): (usize, usize),
    (start, end): (usize, usize),
) -> bool {
    start < first || end > limit || !text.is_char_boundary(start) || !text.is_char_boundary(end)
}

fn validate_ruby_slice(
    value: &Value,
    text: &str,
    bounds: (usize, usize),
) -> Result<(), ValidationError> {
    let endpoints = range(value, "ruby run range")?;
    if invalid_ruby_slice(text, bounds, endpoints) {
        return Err("ruby runs must use UTF-8 slices of the base and annotation".into());
    }
    Ok(())
}

fn validate_tab_stop(value: &Value) -> Result<(), ValidationError> {
    let stop = object(value, "tab stop")?;
    only_fields(stop, &["position", "alignment", "character"], "tab stop")?;
    positive_i32(stop.get("position"), "tab position")?;
    let alignment = enum_string(
        stop.get("alignment"),
        "tab alignment",
        &["start", "center", "end", "character"],
    )?;
    match (alignment, stop.get("character")) {
        ("character", Some(character)) => {
            one_char(Some(character), "tab character")?;
        },
        ("character", None) => return Err("character-aligned tab needs character".into()),
        (_, Some(_)) => return Err("only a character-aligned tab accepts character".into()),
        (_, None) => {},
    }
    Ok(())
}

fn validate_style(value: &Value) -> Result<(), ValidationError> {
    if value.is_string() {
        enum_string(Some(value), "style profile", PROFILES)?;
        return Ok(());
    }
    let style = object(value, "style")?;
    let names: BTreeSet<&str> = STYLE_CHOICES
        .iter()
        .map(|(name, _)| *name)
        .chain(std::iter::once("profile"))
        .collect();
    for (name, setting) in style {
        if !names.contains(name.as_str()) {
            return Err(format!("unknown style setting {name:?}").into());
        }
        if name == "profile" {
            enum_string(Some(setting), "style profile", PROFILES)?;
            continue;
        }
        let choices = STYLE_CHOICES
            .iter()
            .find_map(|(candidate, choices)| (*candidate == name).then_some(*choices))
            .ok_or_else(|| format!("unknown style setting {name:?}"))?;
        enum_string(Some(setting), name, choices)?;
    }
    let answer = |name: &str| style.get(name).and_then(Value::as_str);
    if !compatible_kinsoku(
        answer("kinsoku.level"),
        answer("kinsoku.grouped_numeral_before_western"),
        answer("kinsoku.relaxation_mechanism"),
    ) {
        return Err("incompatible settings for very-strict kinsoku".into());
    }
    Ok(())
}

/// Each profile sets the grouped numeral boundary to `breakable` and relaxation to `reclassify`.
/// The strictest level requires explicit overrides of both choices.
fn compatible_kinsoku(
    level: Option<&str>,
    numeral: Option<&str>,
    relaxation: Option<&str>,
) -> bool {
    level != Some("very-strict") || (numeral == Some("unbreakable") && relaxation == Some("matrix"))
}

fn validate_line(value: &Value) -> Result<(), ValidationError> {
    let line = object(value, "line")?;
    only_fields(
        line,
        &[
            "range",
            "inline_origin",
            "block_origin",
            "inline_extent",
            "block_extent",
            "clusters",
            "attachments",
            "trims",
        ],
        "line",
    )?;
    range(required(line, "range")?, "line range")?;
    i32_value(line.get("inline_origin"), "line inline_origin")?;
    i32_value(line.get("block_origin"), "line block_origin")?;
    non_negative_i32(line.get("inline_extent"), "line inline_extent")?;
    non_negative_i32(line.get("block_extent"), "line block_extent")?;
    for placement in array(required(line, "clusters")?, "line clusters")? {
        validate_placement(placement)?;
    }
    for attachment in array(required(line, "attachments")?, "line attachments")? {
        validate_attachment(attachment)?;
    }
    for trim in array(required(line, "trims")?, "line trims")? {
        validate_trim(trim)?;
    }
    Ok(())
}

/// One conditional space a line took out of a caller's advance (§3.1.2, ADR 0017).
///
/// Every field is checked the way every other integer that crosses this protocol is: the amount is a non-negative `i32` in the caller's own units, and the side is one of the two §3.1.2 states.
/// `rule` is the sentence the amount rests on, which `xtask conform`'s own `check_trims` holds to §3.1.2 or a Table 1 cell of that amount with that referent.
fn validate_trim(value: &Value) -> Result<(), ValidationError> {
    let trim = object(value, "trim")?;
    only_fields(trim, &["cluster", "amount", "side", "rule"], "trim")?;
    offset(trim.get("cluster"), "trim cluster")?;
    non_negative_i32(trim.get("amount"), "trim amount")?;
    let side = string(trim.get("side"), "trim side")?;
    if side != "before" && side != "after" {
        return Err(format!("unknown trim side {side:?}").into());
    }
    let rule = string(trim.get("rule"), "trim rule")?;
    if rule.is_empty() {
        return Err("trim rule is empty".into());
    }
    Ok(())
}

fn validate_placement(value: &Value) -> Result<(), ValidationError> {
    let placement = object(value, "cluster placement")?;
    only_fields(
        placement,
        &[
            "origin",
            "range",
            "inline",
            "block",
            "advance",
            "size",
            "frame",
            "writing_mode",
            "transform",
        ],
        "cluster placement",
    )?;
    let origin = object(required(placement, "origin")?, "placement origin")?;
    if origin.len() != 1 || !(origin.contains_key("cluster") || origin.contains_key("construct")) {
        return Err("placement origin needs exactly one cluster or construct ordinal".into());
    }
    let ordinal = origin.get("cluster").or_else(|| origin.get("construct"));
    offset(ordinal, "placement origin ordinal")?;
    range(required(placement, "range")?, "placement range")?;
    i32_value(placement.get("inline"), "placement inline")?;
    i32_value(placement.get("block"), "placement block")?;
    non_negative_i32(placement.get("advance"), "placement advance")?;
    validate_size(required(placement, "size")?)?;
    frame(placement.get("frame"))?;
    writing_mode(placement.get("writing_mode"))?;
    transform(placement.get("transform"))?;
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

fn validate_size(value: &Value) -> Result<(), ValidationError> {
    let size = object(value, "size").map_err(|e| e.field("invalid request size"))?;
    only_fields(size, &["inline", "block"], "size").map_err(|e| e.field("invalid request size"))?;
    positive_i32(size.get("inline"), "size inline").map_err(|e| e.field("invalid size inline"))?;
    positive_i32(size.get("block"), "size block").map_err(|e| e.field("invalid size block"))?;
    Ok(())
}

fn frame(value: Option<&Value>) -> Result<&str, ValidationError> {
    enum_string(value, "frame", &["full-em", "proportional", "half-em"])
}

fn writing_mode(value: Option<&Value>) -> Result<&str, ValidationError> {
    enum_string(value, "writing_mode", &["horizontal-tb", "vertical-rl"])
}

fn transform(value: Option<&Value>) -> Result<&str, ValidationError> {
    enum_string(
        value,
        "transform",
        &["identity", "rotate-clockwise", "tate-chu-yoko"],
    )
}

fn range(value: &Value, name: &str) -> Result<(usize, usize), ValidationError> {
    let (start, end) = offset_pair(value, name)?;
    if start >= end {
        return Err(format!("{name} must be non-empty and ordered").into());
    }
    Ok((start, end))
}

fn offset_pair(value: &Value, name: &str) -> Result<(usize, usize), ValidationError> {
    let values = array(value, name)?;
    if values.len() != 2 {
        return Err(format!("{name} must contain exactly two offsets").into());
    }
    let start = offset(values.first(), &format!("{name} start"))?;
    let end = offset(values.get(1), &format!("{name} end"))?;
    Ok((start, end))
}

fn only_fields(
    object: &Map<String, Value>,
    allowed: &[&str],
    name: &str,
) -> Result<(), ValidationError> {
    if let Some(field) = object
        .keys()
        .find(|field| !allowed.contains(&field.as_str()))
    {
        return Err(format!("unknown {name} field {field:?}").into());
    }
    Ok(())
}

fn required<'a>(object: &'a Map<String, Value>, name: &str) -> Result<&'a Value, ValidationError> {
    Ok(object
        .get(name)
        .ok_or_else(|| format!("{name} is required"))?)
}

fn object<'a>(value: &'a Value, name: &str) -> Result<&'a Map<String, Value>, ValidationError> {
    Ok(value
        .as_object()
        .ok_or_else(|| format!("{name} must be an object"))?)
}

fn array<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], ValidationError> {
    Ok(value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("{name} must be an array"))?)
}

fn string<'a>(value: Option<&'a Value>, name: &str) -> Result<&'a str, ValidationError> {
    Ok(value
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{name} must be a string"))?)
}

fn non_empty_string<'a>(value: Option<&'a Value>, name: &str) -> Result<&'a str, ValidationError> {
    let value = string(value, name)?;
    if value.is_empty() {
        Err(format!("{name} must not be empty").into())
    } else {
        Ok(value)
    }
}

fn enum_string<'a>(
    value: Option<&'a Value>,
    name: &str,
    choices: &[&str],
) -> Result<&'a str, ValidationError> {
    let value = string(value, name)?;
    if choices.contains(&value) {
        Ok(value)
    } else {
        Err(format!("unknown {name} {value:?}").into())
    }
}

#[derive(Debug)]
pub(crate) enum UnitError {
    Missing,
    Range(std::num::TryFromIntError),
    NonPositive,
}

impl UnitError {
    fn describe(self, name: &str) -> ValidationError {
        match self {
            Self::Missing => format!("{name} must be an integer"),
            Self::Range(error) => format!("{name} is outside i32: {error}"),
            Self::NonPositive => format!("{name} must be positive"),
        }
        .into()
    }
}

fn checked_unit(value: Option<i64>) -> Result<i32, UnitError> {
    let value = value.ok_or(UnitError::Missing)?;
    i32::try_from(value).map_err(UnitError::Range)
}

fn i32_value(value: Option<&Value>, name: &str) -> Result<i32, ValidationError> {
    checked_unit(value.and_then(Value::as_i64)).map_err(|error| error.describe(name))
}

fn non_negative_i32(value: Option<&Value>, name: &str) -> Result<i32, ValidationError> {
    let value = i32_value(value, name)?;
    if value < 0 {
        Err(format!("{name} must not be negative").into())
    } else {
        Ok(value)
    }
}

pub(crate) fn positive_unit(value: Option<i64>) -> Result<i32, UnitError> {
    let value = checked_unit(value)?;
    if value <= 0 {
        Err(UnitError::NonPositive)
    } else {
        Ok(value)
    }
}

fn positive_i32(value: Option<&Value>, name: &str) -> Result<i32, ValidationError> {
    positive_unit(value.and_then(Value::as_i64)).map_err(|error| error.describe(name))
}

fn positive_u16(value: Option<&Value>, name: &str) -> Result<u16, ValidationError> {
    let value = value
        .and_then(Value::as_u64)
        .and_then(|value| match u16::try_from(value) {
            Ok(narrowed) => Some(narrowed),
            Err(_) => None,
        })
        .ok_or_else(|| format!("{name} must be a u16 integer"))?;
    if value == 0 {
        Err(format!("{name} must be positive").into())
    } else {
        Ok(value)
    }
}

fn offset(value: Option<&Value>, name: &str) -> Result<usize, ValidationError> {
    Ok(value
        .and_then(Value::as_u64)
        .and_then(|value| match usize::try_from(value) {
            Ok(narrowed) => Some(narrowed),
            Err(_) => None,
        })
        .ok_or_else(|| format!("{name} must be a non-negative platform-sized integer"))?)
}

fn one_char(value: Option<&Value>, name: &str) -> Result<char, ValidationError> {
    let value = string(value, name)?;
    let mut characters = value.chars();
    let character = characters
        .next()
        .ok_or_else(|| format!("{name} must not be empty"))?;
    if characters.next().is_some() {
        Err(format!("{name} must contain one Unicode scalar").into())
    } else {
        Ok(character)
    }
}

#[cfg(test)]
fn field_pointers(value: &Value, path: &str, paths: &mut Vec<String>) {
    paths.push(path.to_owned());
    if let Some(members) = value.as_object() {
        for (key, child) in members {
            let key = key.replace('~', "~0").replace('/', "~1");
            field_pointers(child, &format!("{path}/{key}"), paths);
        }
    }
    if let Some(items) = value.as_array() {
        for (index, child) in items.iter().enumerate() {
            field_pointers(child, &format!("{path}/{index}"), paths);
        }
    }
}

#[cfg(test)]
pub(crate) fn check_field_types(
    id: &str,
    original: &Value,
    rejects: impl Fn(&Value) -> bool,
) -> std::io::Result<usize> {
    if rejects(original) {
        return Err(std::io::Error::other(format!(
            "{id} rejected the original input"
        )));
    }
    let mut case = original.clone();
    let mut seen = BTreeSet::new();
    let mut pointers = Vec::new();
    field_pointers(original, "", &mut pointers);
    for path in pointers {
        let missing = || std::io::Error::other(format!("{id} missing {path}"));
        let field = case.pointer_mut(&path).ok_or_else(missing)?;
        let wrong_type = if field.is_boolean() {
            Value::from(0)
        } else {
            Value::Bool(false)
        };
        let saved = std::mem::replace(field, wrong_type);
        if !rejects(&case) {
            return Err(std::io::Error::other(format!(
                "{id} {path} accepted a wrong type in place of {saved}"
            )));
        }
        *case.pointer_mut(&path).ok_or_else(missing)? = saved;
        if !seen.insert(path) {
            return Err(std::io::Error::other(format!("duplicate field in {id}")));
        }
    }
    if &case != original {
        return Err(std::io::Error::other(format!("could not restore {id}")));
    }
    Ok(seen.len())
}

#[cfg(test)]
mod tests {
    use super::{
        TextFormat, Value, frame, i32_value, non_empty_string, non_negative_i32, offset, one_char,
        only_fields, positive_i32, positive_u16, transform, validate_annotation,
        validate_attachment, validate_construct, validate_diagnostic, validate_line,
        validate_placement, validate_request, validate_response, validate_size,
        validate_source_range, validate_tab_stop, validate_trim, writing_mode,
    };
    use serde_json::json;

    #[test]
    fn the_endnote_reader_preserves_an_explicit_two_cell_indent() {
        let mark = json!({"block_id":"opening", "offset":3});
        let implicit = json!({"anchor":mark});
        let explicit = json!({"anchor":mark, "continuation_indent":2});
        let read = |value: &Value| {
            super::endnote_input(value.as_object().expect("endnote fields"))
                .expect("valid indent")
                .1
        };
        assert_ne!(read(&implicit), read(&explicit));
    }

    #[test]
    fn a_document_keeps_endnote_fields_until_the_engine_runs() {
        let mut block = json!({
            "id":"n", "kind":"endnote", "anchor":{"block_id":"p","offset":0},
            "text":{"source":"n","frame":"full-em","size":{"inline":7,"block":7},
                "clusters":[{"advance":7,"range":[0,1]}]},
            "first_line_characters":12, "line_gap":0
        });
        let read = |value: &Value| {
            super::paragraph_block(value, "horizontal-tb", 140)
                .expect("endnote block")
                .endnote
                .expect("endnote fields")
                .1
        };
        let implicit = read(&block);
        block["continuation_indent"] = json!(2);
        assert_ne!(read(&block), implicit);
    }

    #[test]
    fn table_options_distinguish_explicit_choices_from_omitted_fields() {
        let table = json!({
            "id":"t", "anchor":{"block_id":"opening","offset":3},
            "inline":1200, "rows":[17, 1], "gap":0, "caption":[3], "header":[5]
        });
        let omitted = super::table_input(&table).expect("table defaults");
        for (key, choice) in [("repeat_header", "page"), ("split_rule", "continuation")] {
            let mut specified = table.clone();
            specified[key] = json!(choice);
            let parsed = super::table_input(&specified).expect("explicit option");
            assert_ne!(omitted, parsed);
        }
    }

    #[test]
    fn a_figure_keeps_the_gap_unset_until_it_reaches_a_page() {
        let mut page = json!({
            "writing_mode":"horizontal-tb",
            "page":{"line_gap":1,"column_gap":2,"em":8,"characters_per_line":40,"lines_per_column":25,"columns":1},
            "blocks":[{"id":"p","kind":"paragraph","text":{
                "source":"p","size":{"inline":8,"block":8},"frame":"full-em",
                "clusters":[{"advance":8,"range":[0,1]}]}}],
            "illustrations":[{"id":"i","anchor":{"block_id":"p","offset":0},
                "size":{"inline":120,"block":80},"wrap":{"side":"inline-end"}}]
        });
        let read = |v: &Value| {
            let doc = super::read_document(v).expect("valid document");
            doc.figures.first().expect("illustration").2
        };
        let from_page = read(&page);
        page["illustrations"][0]["wrap"]["gap"] = json!(8);
        assert_ne!(from_page, read(&page));
    }

    #[test]
    fn a_figure_preserves_an_explicit_default_weight() {
        let mut picture = json!({
            "id":"i", "anchor":{"block_id":"p","offset":0}, "size":{"inline":120,"block":80}
        });
        let automatic = super::figure_input(&picture).expect("automatic weight").1;
        picture["weight"] = json!([2, 1]);
        let explicit = super::figure_input(&picture).expect("explicit weight").1;
        assert_ne!(automatic, explicit);
    }

    #[test]
    fn a_cut_in_preserves_an_explicit_choice_of_full_depth() {
        let mut block = json!({"id":"heading", "kind":"cut-in-heading", "gap":0});
        let read = |v: &Value| {
            super::shared_heading(v.as_object().expect("heading"), true).expect("cut-in")
        };
        let implicit = read(&block);
        block["compact_foot"] = json!(false);
        assert_ne!(implicit, read(&block));
    }

    #[test]
    fn the_heading_reader_preserves_an_explicit_automatic_boundary() {
        let mut block = json!({"id":"chapter", "kind":"heading", "line_span":2});
        let read =
            |v: &Value| super::block_heading(v.as_object().expect("block")).expect("heading");
        let implicit = read(&block);
        block["break_before"] = json!("auto");
        assert_ne!(implicit, read(&block));
    }

    #[test]
    fn a_spanning_heading_keeps_an_explicit_default_boundary() {
        let mut block = json!({"id":"t", "kind":"heading", "line_span":2, "column_span":2});
        let read =
            |v: &Value| super::block_heading(v.as_object().expect("block")).expect("heading");
        let implicit = read(&block);
        block["even_page_end"] = json!("keep");
        assert_ne!(implicit, read(&block));
    }

    #[test]
    fn the_requested_page_number_has_its_own_dimensions() {
        let mut labels = json!({"page_number":{"inline":9,"block":3}});
        let number = super::page_labels(&labels).expect("folio").1;
        labels["odd_head"] = json!({"text":"A","size":{"inline":4,"block":7}});
        let with_heading = super::page_labels(&labels).expect("folio and heading").1;
        assert_eq!(number, with_heading);
        let read = |width| {
            let data = json!({"page":{"labels":{"page_number":{"inline":width,"block":3}}}});
            let object = data.as_object().expect("document");
            let doc = super::empty_document(object, None).expect("labels");
            doc.labels.expect("folio").1
        };
        assert_ne!(read(9), read(10));
    }

    #[test]
    fn each_protocol_accepts_only_its_own_request_and_version() {
        let paragraph = valid_request("a", &json!([{"range":[0,1], "advance":500}]));
        let document = json!({"writing_mode":"horizontal-tb", "line_extent":2000, "blocks":[]});
        let check = |protocol: &str, request: &Value| {
            let envelope = json!({
                "protocol":protocol, "spec":super::SPEC, "id":"input", "request":request
            });
            super::validate_envelope(&envelope, false)
        };
        let text = "jlreq.conformance.paragraph/1";
        let blocks = "jlreq.conformance.document/1";
        assert_eq!(check(text, &paragraph), Ok(()));
        assert_eq!(check(blocks, &document), Ok(()));
        assert!(check(text, &document).is_err());
        assert!(check(blocks, &paragraph).is_err());
        for name in [
            "jlreq.conformance/1",
            "jlreq.conformance/2",
            "jlreq.conformance.paragraph/2",
            "jlreq.conformance.document/2",
        ] {
            for request in [&paragraph, &document] {
                let error = check(name, request).expect_err("unsupported protocol");
                assert_eq!(
                    error.to_string(),
                    format!("protocol is {name:?}, expected {text:?} or {blocks:?}")
                );
            }
        }
    }

    fn valid_request(source: &str, clusters: &Value) -> Value {
        json!({
            "source": source,
            "size": {"inline": 1000, "block": 1000},
            "frame": "full-em",
            "clusters": clusters,
            "line_extent": 2000
        })
    }

    fn valid_placement() -> Value {
        json!({
            "origin": {"cluster": 0},
            "range": [0, 1],
            "inline": 0,
            "block": 0,
            "advance": 500,
            "size": {"inline": 1000, "block": 1000},
            "frame": "full-em",
            "writing_mode": "horizontal-tb",
            "transform": "identity"
        })
    }

    fn valid_line() -> Value {
        json!({
            "range": [0, 1],
            "inline_origin": 0,
            "block_origin": 0,
            "inline_extent": 500,
            "block_extent": 1000,
            "clusters": [valid_placement()],
            "attachments": [],
            "trims": []
        })
    }

    /// A line that reports §3.1.2's conditional space taken out of a caller's advance.
    fn valid_trim() -> Value {
        json!({"cluster": 0, "amount": 500, "side": "after", "rule": "3.1.2"})
    }

    #[test]
    fn a_trim_states_its_cluster_amount_side_and_rule() {
        validate_trim(&valid_trim()).unwrap();

        {
            let mut trim = valid_trim();
            trim["side"] = json!("beside");
            assert!(
                validate_trim(&trim).is_err(),
                "a third side is not one §3.1.2 states"
            );
        }

        {
            let mut trim = valid_trim();
            trim["amount"] = json!(-1);
            assert!(
                validate_trim(&trim).is_err(),
                "a trim never gives width back"
            );
        }

        {
            let mut trim = valid_trim();
            trim["rule"] = json!("");
            assert!(
                validate_trim(&trim).is_err(),
                "a trim cites the sentence it rests on"
            );
        }

        {
            let mut trim = valid_trim();
            trim["extra"] = json!(true);
            assert!(validate_trim(&trim).is_err(), "the field set is closed");
        }

        let mut line = valid_line();
        line["trims"] = json!([valid_trim()]);
        validate_line(&line).unwrap();
    }

    #[test]
    fn scalar_helpers_return_the_validated_value() {
        assert_eq!(frame(Some(&json!("half-em"))), Ok("half-em"));
        assert_eq!(writing_mode(Some(&json!("vertical-rl"))), Ok("vertical-rl"));
        assert_eq!(
            transform(Some(&json!("rotate-clockwise"))),
            Ok("rotate-clockwise")
        );
        assert_eq!(non_empty_string(Some(&json!("code")), "name"), Ok("code"));
        assert_eq!(i32_value(Some(&json!(-17)), "number"), Ok(-17));
        assert_eq!(non_negative_i32(Some(&json!(0)), "number"), Ok(0));
        assert_eq!(non_negative_i32(Some(&json!(17)), "number"), Ok(17));
        assert_eq!(positive_i32(Some(&json!(17)), "number"), Ok(17));
        assert_eq!(positive_u16(Some(&json!(17)), "number"), Ok(17));
        assert_eq!(offset(Some(&json!(17)), "offset"), Ok(17));
        assert_eq!(one_char(Some(&json!("字")), "character"), Ok('字'));
    }

    #[test]
    fn scalar_helpers_reject_each_boundary_class() {
        frame(Some(&json!("other"))).unwrap_err();
        writing_mode(Some(&json!("sideways"))).unwrap_err();
        transform(Some(&json!("mirror"))).unwrap_err();
        non_empty_string(Some(&json!("")), "name").unwrap_err();
        i32_value(Some(&json!(2_147_483_648_i64)), "number").unwrap_err();
        non_negative_i32(Some(&json!(-1)), "number").unwrap_err();
        positive_i32(Some(&json!(0)), "number").unwrap_err();
        positive_i32(Some(&json!(-1)), "number").unwrap_err();
        positive_u16(Some(&json!(0)), "number").unwrap_err();
        positive_u16(Some(&json!(65_536)), "number").unwrap_err();
        one_char(Some(&json!("")), "character").unwrap_err();
        one_char(Some(&json!("ab")), "character").unwrap_err();
    }

    #[test]
    fn request_breaks_must_be_internal_utf8_boundaries() {
        let ascii_clusters = json!([{"range": [0, 1], "advance": 500}]);
        for offset in [0, 1] {
            let mut request = valid_request("a", &ascii_clusters);
            request["breaks"] = json!([{"offset": offset, "kind": "allowed"}]);
            assert!(validate_request(&request).is_err(), "offset {offset}");
        }

        let mut request = valid_request("é", &json!([{"range": [0, 2], "advance": 500}]));
        request["breaks"] = json!([{"offset": 1, "kind": "allowed"}]);
        assert!(validate_request(&request).is_err());
    }

    #[test]
    fn first_line_indent_is_a_non_negative_extent_smaller_than_the_line() {
        let mut request = valid_request("a", &json!([{"range": [0, 1], "advance": 500}]));
        request["first_line_indent"] = json!(-1);
        assert!(
            validate_request(&request).is_err(),
            "a negative value is an offset, not an indent"
        );

        request["first_line_indent"] = json!(2_000);
        assert!(
            validate_request(&request).is_err(),
            "an indent leaves a positive first-line measure"
        );

        request["first_line_indent"] = json!(1_999);
        assert!(
            validate_request(&request).is_ok(),
            "the largest useful indent is admitted"
        );
    }

    #[test]
    fn shaped_text_requires_exact_ordered_utf8_coverage() {
        let mut request = valid_request(
            "ab",
            &json!([
                {"range": [0, 1], "advance": 500},
                {"range": [0, 2], "advance": 500}
            ]),
        );
        assert!(validate_request(&request).is_err(), "non-contiguous start");

        request["clusters"] = json!([{"range": [0, 3], "advance": 500}]);
        assert!(validate_request(&request).is_err(), "end beyond source");

        request = valid_request("é", &json!([{"range": [0, 1], "advance": 500}]));
        assert!(validate_request(&request).is_err(), "end inside a scalar");

        request = valid_request(
            "é",
            &json!([
                {"range": [0, 1], "advance": 250},
                {"range": [1, 2], "advance": 250}
            ]),
        );
        assert!(
            validate_request(&request).is_err(),
            "two adjacent ranges cannot hide a shared non-boundary"
        );

        request = valid_request("ab", &json!([{"range": [0, 1], "advance": 500}]));
        assert!(validate_request(&request).is_err(), "incomplete coverage");
    }

    #[test]
    fn nested_request_validators_reject_invalid_values_directly() {
        let annotation = json!({
            "source": "a",
            "size": {"inline": 1000, "block": 1000},
            "frame": "full-em",
            "clusters": [{"range": [0, 1], "advance": 500}],
            "extra": true
        });
        validate_annotation(&annotation, "annotation").unwrap_err();

        assert!(
            validate_construct(
                &json!({"kind": "unknown", "range": [0, 1]}),
                "a",
                TextFormat::Paragraph
            )
            .is_err()
        );

        let source = "éa";
        let invalid_start = json!({"range": [1, 2]});
        validate_source_range(
            invalid_start.as_object().expect("range object"),
            source,
            "range",
        )
        .unwrap_err();
        let invalid_end = json!({"range": [0, 1]});
        validate_source_range(
            invalid_end.as_object().expect("range object"),
            source,
            "range",
        )
        .unwrap_err();

        assert!(validate_tab_stop(&json!({"position": 0, "alignment": "character"})).is_err());
        assert!(validate_size(&json!({"inline": 0, "block": 1000})).is_err());
    }

    #[test]
    fn response_validators_reject_invalid_values_directly() {
        assert!(validate_line(&json!({"clusters": [], "attachments": []})).is_err());

        let mut placement = valid_placement();
        placement["origin"] = json!({"cluster": 0, "construct": 0});
        assert!(validate_placement(&placement).is_err());
        placement["origin"] = json!({"other": 0});
        assert!(validate_placement(&placement).is_err());

        let attachment = json!({
            "construct": 0,
            "range": [0, 1],
            "inline": 0,
            "block": 0,
            "advance": 0,
            "size": {"inline": 1000, "block": 1000},
            "writing_mode": "horizontal-tb",
            "transform": "identity",
            "symbol": "・"
        });
        assert!(validate_attachment(&attachment).is_err());

        let diagnostic = json!({
            "code": "",
            "severity": "warning",
            "range": null,
            "jlreq": "3.1"
        });
        assert!(validate_diagnostic(&diagnostic).is_err());
    }

    #[test]
    fn diagnostic_accepts_both_nullable_and_concrete_ranges() {
        let mut diagnostic = json!({
            "code": "layout.test",
            "severity": "info",
            "range": null,
            "jlreq": "3.1"
        });
        validate_diagnostic(&diagnostic).unwrap();
        diagnostic["range"] = json!([0, 1]);
        validate_diagnostic(&diagnostic).unwrap();
        diagnostic["range"] = json!([0, 0]);
        assert!(validate_diagnostic(&diagnostic).is_err());
    }

    #[test]
    fn field_sets_and_complete_response_are_closed() {
        let value = json!({"known": true, "unknown": false});
        assert!(only_fields(value.as_object().expect("field object"), &["known"], "test").is_err());

        validate_response(&json!({
            "lines": [valid_line()],
            "diagnostics": []
        }))
        .unwrap();
    }

    /// A refusal response is a code the protocol carries in band and an ordered range, and nothing beside them.
    #[test]
    fn a_refusal_response_is_closed_over_its_code_and_range() {
        let refusal = |code: &str, range: Value| json!({"refusal": {"code": code, "range": range}});
        assert_eq!(
            validate_response(&refusal("input.break-inside-construct", json!([4, 4]))),
            Ok(())
        );
        assert_eq!(
            validate_response(&refusal("input.duplicate-break", json!([4, 4]))),
            Err("unknown refusal code \"input.duplicate-break\"".into())
        );
        assert_eq!(
            validate_response(&refusal("input.break-inside-construct", json!([5, 4]))),
            Err("refusal range must be ordered".into())
        );
        let mut beside_lines = refusal("input.break-inside-construct", json!([4, 4]));
        beside_lines["lines"] = json!([]);
        assert_eq!(
            validate_response(&beside_lines),
            Err("unknown refusal response field \"lines\"".into())
        );
        let mut with_a_message = refusal("input.break-inside-construct", json!([4, 4]));
        with_a_message["refusal"]["message"] = json!("indivisible");
        assert_eq!(
            validate_response(&with_a_message),
            Err("unknown refusal field \"message\"".into())
        );
    }

    fn invalid_refusals(valid: &Value) -> [Value; 4] {
        let [mut beside, mut extra, mut empty, mut missing] =
            std::array::from_fn(|_| valid.clone());
        beside["lines"] = json!([]);
        extra["refusal"]["message"] = json!("detail");
        empty["refusal"]["block_id"] = json!("");
        missing["refusal"]
            .as_object_mut()
            .expect("refusal object")
            .remove("block_id")
            .expect("block identifier");
        [beside, extra, empty, missing]
    }

    #[test]
    fn field_checks_need_an_accepted_document_refusal_as_their_starting_point() {
        let rejects = |value: &Value| super::validate_document_response(value).is_err();
        for (code, range) in [
            ("input.break-inside-construct", [1, 1]),
            ("compose.construct-limit", [0, 1]),
            ("compose.tab-stop-limit", [0, 0]),
            ("compose.transition-limit", [0, 2]),
            ("layout.heading-does-not-fit", [0, 1]),
            ("layout.footnote-does-not-fit", [1, 2]),
            ("layout.sidenote-does-not-fit", [0, 2]),
            ("layout.line-does-not-fit", [0, 1]),
            ("layout.illustration-does-not-fit", [0, 0]),
            ("layout.table-does-not-fit", [0, 0]),
            ("layout.label-does-not-fit", [0, 0]),
        ] {
            let valid = json!({"refusal":{"block_id":"p","code":code,"range":range}});
            let checked = super::check_field_types(code, &valid, rejects).expect("valid record");
            assert_eq!(checked, 7, "{code}");
            for invalid in invalid_refusals(&valid) {
                let error = super::check_field_types(code, &invalid, rejects)
                    .expect_err("rejecting every input cannot establish field coverage");
                assert_eq!(
                    error.to_string(),
                    format!("{code} rejected the original input"),
                    "{invalid}"
                );
            }
        }
    }
}
