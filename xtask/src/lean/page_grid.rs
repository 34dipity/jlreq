// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Map the checked grid products, the count of gaps and the physical axis exchange to Lean.
//!
//! The subtraction in the active extent method determines how many gaps enter the model.
//! The constructors must apply the operation to the line, column and block axes in order.

use super::Tree;
use super::center::{Error, definitions, required};

const ROOT: &str = "crates/jlreq-core/src/lib.rs";
const AXIS: &str = "crates/jlreq-core/src/axis.rs";
const REGION: &str = "crates/jlreq-core/src/region.rs";
const CURSOR: &str = "crates/jlreq-core/src/region/grid/cursor.rs";
const ELEMENTS: &str = "crates/jlreq-core/src/region/grid/cursor/elements.rs";
const TABLE: &str = "crates/jlreq-core/src/region/grid/cursor/table.rs";
const NOTE_LINES: &str = "crates/jlreq-core/src/region/grid/parallel.rs";
const NOTE_AREA: &str = "crates/jlreq-core/src/region/grid/parallel/area.rs";
const NOTE_PLACEMENT: &str = "crates/jlreq-core/src/region/grid/parallel/area/placement.rs";
const MARGINS: &str = "crates/jlreq-core/src/region/grid/labels.rs";
const FIGURE: &str = "crates/jlreq-core/src/region/grid/illustration.rs";
const FOOTNOTES: &str = "crates/jlreq-core/src/region/grid/footnotes.rs";
const GRID: &str = "crates/jlreq-core/src/region/grid.rs";
const PLAN: &str = "crates/jlreq-core/src/region/page_plan.rs";
const DRAWING: &str = "crates/jlreq/src/result/page_geometry.rs";
const RESERVATIONS: &str = "crates/jlreq-core/src/region/page_plan/footnotes.rs";
const WRAPPING: &str = "crates/jlreq-core/src/region/page_plan/wrapping.rs";
const ENGINE: &str = "crates/jlreq-conformance/src/sample_engine.rs";
const DOCUMENT: &str = "crates/jlreq-conformance/src/footnotes.rs";
const FACADE: &str = "crates/jlreq/src/engine/layout.rs";
const MODEL: &str = "proofs/lean/Jlreq/PageGrid.lean";

fn page_modules(tree: &Tree) -> Result<(), Error> {
    for (file, module) in [
        (ROOT, "region"),
        (FACADE, "footnotes"),
        ("crates/jlreq/src/document.rs", "illustrations"),
        (FACADE, "labels"),
        (ENGINE, "footnotes"),
        (REGION, "grid"),
        ("crates/jlreq/src/result.rs", "page_geometry"),
        (REGION, "page_plan"),
        (PLAN, "tables"),
        (PLAN, "footnotes"),
        (PLAN, "wrapping"),
        (PLAN, "inline_heading"),
        (PLAN, "endnote"),
        (PLAN, "spanning"),
        (PLAN, "relative"),
        (GRID, "cursor"),
        (CURSOR, "table"),
        (CURSOR, "elements"),
        (GRID, "footnotes"),
        (GRID, "illustration"),
        (GRID, "labels"),
        (GRID, "parallel"),
        (NOTE_LINES, "area"),
        (NOTE_AREA, "placement"),
        ("crates/jlreq/src/pages.rs", "parallel"),
        ("crates/jlreq/src/replay.rs", "parallel"),
        (GRID, "spanning"),
    ] {
        tree.module_link(file, module)?;
    }
    Ok(())
}

/// The wire reader reaches the same page search, heading lookups and reservations as the grid.
pub(super) fn check_pagination(tree: &Tree) -> Result<(), Error> {
    super::search::check_page_search(tree)?;
    inline_terms(tree)?;
    reservations(tree)
}

fn reservations(tree: &Tree) -> Result<(), Error> {
    tree.primitives(required(tree, GRID)?, GEOMETRY)?;
    tree.primitives(required(tree, CURSOR)?, HEADING)?;
    tree.primitives(required(tree, PLAN)?, HEADING_PLAN)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/page_plan/endnote.rs")?,
        ENDNOTE,
    )?;
    tree.primitives(required(tree, TABLE)?, TABLE_FLOW)?;
    tree.primitives(required(tree, RESERVATIONS)?, RESERVE_NOTES)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/page_plan/tables.rs")?,
        TABLE_PLAN,
    )?;
    tree.primitives(required(tree, "crates/jlreq-core/src/model.rs")?, NOTE_SIZE)?;
    tree.primitives(required(tree, FOOTNOTES)?, NOTES)?;
    tree.primitives(required(tree, AXIS)?, PAGE_UNITS)?;
    tree.primitives(required(tree, DOCUMENT)?, PAGE_RESPONSE)?;
    tree.primitives(required(tree, DOCUMENT)?, NOTE_ROWS)?;
    tree.primitives(required(tree, FIGURE)?, ILLUSTRATION)
}

pub(super) fn check(tree: &Tree) -> Result<(), Error> {
    if !tree.paths.contains(ROOT) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    page_modules(tree)?;
    reservations(tree)?;
    tree.primitives(required(tree, REGION)?, REGION_BREAKS)?;
    tree.primitives(required(tree, DOCUMENT)?, TABLE_ROW)?;
    tree.primitives(required(tree, PLAN)?, LINE_PLAN)?;
    tree.primitives(required(tree, PLAN)?, CLOSING)?;
    tree.primitives(required(tree, PLAN)?, BLANK_LINES)?;
    tree.primitives(required(tree, ELEMENTS)?, COLUMN)?;
    tree.primitives(required(tree, WRAPPING)?, WRAP_SLOTS)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/page_plan/relative.rs")?,
        RELATIVE,
    )?;
    tree.primitives(required(tree, PLAN)?, NEXT_SLOT)?;
    let geometry = required(tree, DRAWING)?;
    let edge = if tree
        .primitives(geometry, &TRANSLATION.replace("EDGE", "checked_add"))
        .is_ok()
    {
        "+"
    } else {
        tree.primitives(geometry, &TRANSLATION.replace("EDGE", "checked_sub"))?;
        "-"
    };
    tree.primitives(
        required(tree, "crates/jlreq/src/engine/layout/footnotes.rs")?,
        ROW_ORDER,
    )?;
    tree.primitives(required(tree, "crates/jlreq/src/pages.rs")?, FRAGMENTS)?;
    tree.primitives(required(tree, FACADE)?, SOURCE_INDEX)?;
    tree.primitives(required(tree, "crates/jlreq/src/result.rs")?, CARET_INDEX)?;
    tree.primitives(required(tree, "crates/jlreq/src/units.rs")?, METRIC)?;
    tree.primitives(
        required(tree, "crates/jlreq/src/engine/preparation.rs")?,
        SCALE,
    )?;
    parallel_paragraphs(tree)?;
    saved_areas(tree)?;
    parallel_area(tree)?;
    parallel_positions(tree)?;
    parallel_notes(tree)?;
    interlinear_marks(tree)?;
    spanning_column(tree)?;
    folded_prefix(tree)?;
    page_coordinates(tree, edge)
}

fn parallel_paragraphs(tree: &Tree) -> Result<(), Error> {
    tree.primitives(
        required(tree, "crates/jlreq/src/document.rs")?,
        PARALLEL_ROLE,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq/src/replay.rs")?,
        PARALLEL_RECORD,
    )?;
    let source = required(tree, "crates/jlreq/src/engine/layout/footnotes/parallel.rs")?;
    for (test, choice) in [
        ("area.uses_spread()", "perSpread"),
        ("!area.uses_spread()", "!perSpread"),
    ] {
        if tree
            .primitives(source, &PARALLEL_PARAGRAPH.replace("SELECTION", test))
            .is_ok()
        {
            let model = PARALLEL_BINDING.replace("PER_SPREAD", choice);
            return definitions(tree, MODEL, "PageGrid", &model);
        }
    }
    Err(Error::Unsupported("placement of parallel note paragraphs"))
}

const PARALLEL_BINDING: &str = r"def parallelReference (start stop byte : Nat) : Prop :=
  start ≤ byte ∧ byte < stop

def parallelLookup (byte : Nat) : List (Nat × Nat × Nat) → Option Nat
  | [] => none
  | (start,stop,row) :: rest =>
    if stop ≤ byte then parallelLookup byte rest
    else if start ≤ byte then some row else none

def parallelEntry (first : Bool) (offset between lineGap : Nat) : Option Nat × Nat :=
  if first then (some offset, between) else (none, lineGap)

def parallelRows (offset between lineGap : Nat) : List Nat → List (Nat × Option Nat × Nat)
  | [] => []
  | row :: rest => (row,parallelEntry true offset between lineGap) ::
      rest.map (fun r => (r,parallelEntry false offset between lineGap))

def parallelChoice (perSpread : Bool) (single paired : List (Nat × Nat)) : List (Nat × Nat) :=
  if PER_SPREAD then paired else single";

const PARALLEL_ROLE: &str = r"
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlockRole {
    Body,
    Heading(crate::BlockHeading),
    Spanning(crate::SpanningHeading),
    Inline(crate::InlineHeading),
    Footnote(Anchor),
    Sidenote(Anchor),
    Parallel(Anchor),
    Endnote(crate::Endnote),
}

impl DocumentBlock {
    pub(crate) fn margin_note(&self) -> Option<(&Anchor, bool)> {
        self.footnote()
            .map(|anchor| (anchor, false))
            .or_else(|| self.sidenote().map(|anchor| (anchor, true)))
    }

    pub(crate) fn note_anchor(&self) -> Option<&Anchor> {
        self.margin_note()
            .map(|(anchor, _)| anchor)
            .or_else(|| self.parallel_note())
            .or_else(|| self.endnote().map(crate::Endnote::anchor))
    }

    #[must_use]
    pub const fn parallel_note(&self) -> Option<&Anchor> {
        if let BlockRole::Parallel(anchor) = &self.role {
            Some(anchor)
        } else {
            None
        }
    }
}

impl DocumentBuilder {
    pub fn parallel_note(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Parallel(anchor),
        })
    }
}
";

const PARALLEL_RECORD: &str = r#"
fn write_records(out: &mut String, document: &Document) {
    if let Some(labels) = document.page_labels() {
        write_labels(out, labels);
    }
    for block in document.blocks() {
        out.push_str(RecordKind::Block.name());
        field_range(out, BlockField::Range, &block.range);
        field_quoted(out, BlockField::Id, block.id());
        if let Some(anchor) = block.footnote() {
            field_quoted(out, BlockField::Target, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(anchor) = block.sidenote() {
            field_quoted(out, BlockField::Sidenote, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(anchor) = block.parallel_note() {
            field_quoted(out, BlockField::Parallel, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(note) = block.endnote() {
            write_endnote(out, note);
        }
        if let Some(title) = block.inline_heading() {
            write_inline_heading(out, title);
        }
        if let Some(heading) = block.heading() {
            field_i32(out, BlockField::Span, heading.line_span());
            if let Some(span) = block.spanning_heading() {
                field_i32(out, BlockField::Columns, span.columns());
                if let Some(start) = span.requested_column() {
                    field_i32(out, BlockField::FirstColumn, start);
                }
            }
            field_name(out, BlockField::Start, heading.start().name());
            field_name(
                out,
                BlockField::Even,
                if heading.moves_from_even_page() {
                    "move"
                } else {
                    "keep"
                },
            );
        }
        out.push('\n');
    }
    write_images(out, document);
    write_tables(out, document);
    write_spans(out, document);
    write_paragraphs(out, document);
    write_breaks(out, document);
    for construct in &document.constructs {
        write_construct(out, construct);
    }
}

named!(BlockField {
    Heading => "heading",
    Gap => "gap",
    Indent => "indent",
    LineGap => "line-gap",
    Compact => "compact-foot",
    Target => "footnote-of",
    Sidenote => "sidenote-of",
    Parallel => "parallel-of",
    Endnote => "endnote-of",
    FirstLine => "first-line-characters",
    Continuation => "continuation-indent",
    Offset => "offset",
    Span => "line-span",
    Columns => "column-span",
    FirstColumn => "first-column",
    Start => "break-before",
    Even => "even-page-end",
    Range => "range",
    Id => "id",
});

fn read_endnote(
    fields: &Fields<'_, BlockField>,
    target: &str,
) -> Result<crate::document::BlockRole, LayoutError> {
    use BlockField as Key;
    if read_heading(fields)?.is_some()
        || [
            Key::Heading,
            Key::Sidenote,
            Key::Parallel,
            Key::Target,
            Key::Gap,
            Key::Indent,
            Key::Compact,
        ]
        .into_iter()
        .any(|key| fields.get(key).is_some())
    {
        return Err(malformed(
            "an endnote cannot also be a heading or another kind of note",
        ));
    }
    let byte = fields
        .get(Key::Offset)
        .ok_or_else(|| malformed("an endnote requires an offset"))?;
    let mut note = crate::Endnote::new(crate::Anchor::new(target, number(byte)?));
    if let Some(n) = fields.get(Key::FirstLine) {
        note = note.with_first_line_characters(number(n)?)?;
    }
    match fields.get(Key::Continuation) {
        None | Some("2") => {},
        Some("1") => note = note.with_single_cell_indent(),
        _ => {
            return Err(malformed(
                "an endnote continuation indent must be one or two cells",
            ));
        },
    }
    if let Some(n) = fields.get(Key::LineGap) {
        note = note.gap(crate::units::block_extent(number(n)?))?;
    }
    Ok(crate::document::BlockRole::Endnote(note))
}

fn read_role(fields: &Fields<'_, BlockField>) -> Result<crate::document::BlockRole, LayoutError> {
    use crate::document::BlockRole;
    if let Some(target) = fields.get(BlockField::Endnote) {
        return read_endnote(fields, target);
    }
    if fields.get(BlockField::FirstLine).is_some() || fields.get(BlockField::Continuation).is_some()
    {
        return Err(malformed(
            "endnote line lengths and indents require a target",
        ));
    }
    match (
        read_heading(fields)?,
        read_inline_heading(fields)?,
        fields.get(BlockField::Target),
        fields.get(BlockField::Sidenote),
        fields.get(BlockField::Parallel),
        fields.get(BlockField::Offset),
    ) {
        (None, None, None, None, None, None) => Ok(BlockRole::Body),
        (Some(title), None, None, None, None, None) => Ok(title),
        (None, Some(title), None, None, None, None) => Ok(BlockRole::Inline(title)),
        (None, None, None, None, Some(target), Some(offset)) => Ok(BlockRole::Parallel(
            crate::Anchor::new(target, number(offset)?),
        )),
        (None, None, None, Some(target), None, Some(offset)) => Ok(BlockRole::Sidenote(
            crate::Anchor::new(target, number(offset)?),
        )),
        (None, None, Some(target), None, None, Some(offset)) => Ok(BlockRole::Footnote(
            crate::Anchor::new(target, number(offset)?),
        )),
        _ => Err(malformed(
            "expected a single heading style or one note target with an offset",
        )),
    }
}
"#;

const PARALLEL_PARAGRAPH: &str = r#"
use super::{
    Anchor, Document, LayoutError, PageGrid, PagePosition, Row, Rows, Source, TextLine,
    incomplete_page,
};
use crate::LayoutOptions;
use crate::units::{Positive26_6, raw_block_extent, raw_inline_extent};
use jlreq_core::{ParallelNoteArea, ParallelNoteLine};
use std::{collections::BTreeMap, ops::Range};

pub(in crate::engine::layout) const fn missing() -> LayoutError {
    LayoutError::invalid_document(
        "document.missing-parallel-area",
        None,
        "a parallel note requires a reserved area on the page",
    )
}

pub(in crate::engine::layout) fn options(
    options: &LayoutOptions,
    area: ParallelNoteArea,
) -> Result<LayoutOptions, LayoutError> {
    let cell = Positive26_6::from_raw(area.cell()).ok_or_else(missing)?;
    let mut note = options.clone();
    note.font_size = cell;
    note.line_extent =
        Positive26_6::from_raw(raw_inline_extent(area.line_extent())).ok_or_else(missing)?;
    note.line_gap = raw_block_extent(area.line_gap());
    note.first_line_indent = 0_i32;
    Ok(note)
}

pub(in crate::engine::layout) fn style<'a>(
    options: &'a LayoutOptions,
    note_options: Option<&'a LayoutOptions>,
    parallel: Option<&Anchor>,
) -> Result<&'a LayoutOptions, LayoutError> {
    if parallel.is_some() {
        note_options.ok_or_else(missing)
    } else {
        Ok(options)
    }
}

fn reference(body: &[(Range<usize>, PagePosition)], byte: usize) -> Option<PagePosition> {
    let index = body.partition_point(|(range, _)| range.end <= byte);
    let (range, position) = body.get(index)?;
    range.contains(&byte).then_some(*position)
}

fn in_order(
    notes: Vec<(&Anchor, Vec<TextLine>)>,
    document: &Document,
) -> Result<Vec<(usize, Vec<TextLine>)>, LayoutError> {
    let starts = document
        .blocks()
        .iter()
        .map(|b| (b.id(), b.range().start))
        .collect::<BTreeMap<_, _>>();
    let mut pending = Vec::with_capacity(notes.len());
    for (anchor, rows) in notes {
        let byte = starts
            .get(anchor.block_id())
            .and_then(|n| n.checked_add(anchor.offset()))
            .ok_or_else(crate::document::invalid_anchor)?;
        pending.push((byte, rows));
    }
    pending.sort_by_key(|entry| entry.0);
    Ok(pending)
}

fn measured_line(
    grid: PageGrid,
    mark: PagePosition,
    line: &TextLine,
    first: bool,
) -> Result<ParallelNoteLine, LayoutError> {
    let area = grid.parallel_area().ok_or_else(missing)?;
    let (target, gap) = if first {
        let offset = grid.parallel_target(mark).ok_or_else(incomplete_page)?;
        (Some(offset), area.note_gap())
    } else {
        (None, area.line_gap())
    };
    Ok(ParallelNoteLine::new(
        mark.page(),
        target,
        line.block_extent_26_6(),
        gap,
    )?)
}

impl Rows {
    pub(in crate::engine::layout) fn parallel(
        &mut self,
        notes: Vec<(&Anchor, Vec<TextLine>)>,
        document: &Document,
        grid: PageGrid,
    ) -> Result<(), LayoutError> {
        if notes.is_empty() {
            return Ok(());
        }
        let area = grid.parallel_area().ok_or_else(missing)?;
        let body = self
            .0
            .iter()
            .filter(|row| matches!(row.source, Source::Body))
            .map(|row| (row.line.range(), row.position))
            .collect::<Vec<_>>();
        let mut lines = Vec::new();
        let mut texts = Vec::new();
        for (byte, rows) in in_order(notes, document)? {
            let mark = reference(&body, byte).ok_or_else(crate::document::invalid_anchor)?;
            let id = rows.first().ok_or_else(incomplete_page)?.range().start;
            for (index, row) in rows.into_iter().enumerate() {
                lines.push(measured_line(grid, mark, &row, index == 0)?);
                texts.push((id, row));
            }
        }
        let positions = if SELECTION {
            grid.place_vertical_parallel_notes_by_spread(&lines)?
        } else {
            grid.place_parallel_notes(&lines)?
        };
        if positions.len() != texts.len() {
            return Err(incomplete_page());
        }
        for ((id, line), (page, start)) in texts.into_iter().zip(positions) {
            let position = grid
                .parallel_position(page, start, line.block_extent_26_6())
                .ok_or_else(incomplete_page)?;
            self.0.push(Row {
                line,
                position,
                source: Source::Parallel(id),
            });
        }
        Ok(())
    }
}
"#;

fn saved_areas(tree: &Tree) -> Result<(), Error> {
    tree.primitives(
        required(tree, "crates/jlreq/src/replay/parallel.rs")?,
        AREA_CODEC,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq/src/pages/parallel.rs")?,
        AREA_FORMAT,
    )?;
    tree.primitives(required(tree, "crates/jlreq/src/replay.rs")?, AREA_RECORD)?;
    let options = required(tree, "crates/jlreq/src/options.rs")?;
    for (conflict, same) in [("!=", "=="), ("==", "!=")] {
        if tree
            .primitives(options, &AREA_OPTIONS.replace("CONFLICT", conflict))
            .is_ok()
        {
            let model = AREA_FIELDS.replace("MATCH", same);
            return definitions(tree, MODEL, "PageGrid", &model);
        }
    }
    Err(Error::Unsupported("replay of parallel note areas"))
}

const AREA_FIELDS: &str = r"def parallelCharacters (noteCell measure : Nat) : Nat :=
  measure / noteCell

def parallelMode (expected vertical spread : Bool) : Bool :=
  (vertical MATCH expected) && (!spread || vertical)

def savedParallelArea (cell measure line gap : Nat) (clearance : Option Nat) :
    Nat × Nat × Nat × Nat × Option Nat :=
  (cell,parallelCharacters cell measure,line,gap,clearance)";

const AREA_OPTIONS: &str = r#"impl LayoutOptions {
    #[must_use]
    pub fn for_pages(format: crate::PageFormat) -> Self {
        let mut options = Self::new(LineExtent(format.measure), FontSize(format.em));
        options.line_gap = crate::units::raw_block_extent(format.grid.line_gap());
        if let Some(area) = format.parallel_area() {
            options.writing_mode = area.writing_mode();
        }
        options.page_format = Some(format);
        options
    }

    pub(crate) fn check_parallel_area(&self) -> Result<(), LayoutError> {
        if self
            .page_format
            .and_then(crate::PageFormat::parallel_area)
            .is_some_and(|area| area.writing_mode() CONFLICT self.writing_mode)
        {
            return Err(LayoutError::invalid_option(
                OptionKind::PageFormat,
                "the writing mode must match the parallel note edge",
            ));
        }
        Ok(())
    }
}"#;

const AREA_FORMAT: &str = r"use super::PageFormat;
use crate::units::{
    Positive26_6, block_extent, inline_extent, non_negative, raw_block_extent, raw_inline_extent,
    to_f32,
};
use crate::{FontSize, LayoutError, OptionKind, ParallelNoteEdge, WritingMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelNoteArea {
    pub(crate) font_size: FontSize,
    pub(crate) core: jlreq_core::ParallelNoteArea,
}

impl ParallelNoteArea {
    pub fn try_new(
        edge: ParallelNoteEdge,
        font_size: FontSize,
        characters: i32,
    ) -> Result<Self, LayoutError> {
        Ok(Self {
            font_size,
            core: jlreq_core::ParallelNoteArea::new(edge, font_size.0.raw(), characters)?,
        })
    }

    fn from_core(core: jlreq_core::ParallelNoteArea) -> Option<Self> {
        let font_size = FontSize(Positive26_6::from_raw(core.cell())?);
        Some(Self { font_size, core })
    }

    pub fn with_line_gap(self, gap: f32) -> Result<Self, LayoutError> {
        let units = non_negative(gap, OptionKind::LineGap)?;
        Ok(Self {
            core: self.core.with_line_gap(block_extent(units))?,
            ..self
        })
    }

    pub fn with_note_gap(self, gap: f32) -> Result<Self, LayoutError> {
        let units = non_negative(gap, OptionKind::ParallelNoteGap)?;
        Ok(Self {
            core: self.core.with_note_gap(block_extent(units))?,
            ..self
        })
    }

    #[must_use]
    pub fn line_gap(self) -> f32 {
        to_f32(raw_block_extent(self.core.line_gap()))
    }

    #[must_use]
    pub fn note_gap(self) -> f32 {
        to_f32(raw_block_extent(self.core.note_gap()))
    }

    #[must_use]
    pub fn clearance(self) -> Option<f32> {
        self.core
            .clearance()
            .map(|gap| to_f32(raw_inline_extent(gap)))
    }

    pub fn with_clearance(self, distance: f32) -> Result<Self, LayoutError> {
        let units = non_negative(distance, OptionKind::ParallelClearance)?;
        Ok(Self {
            core: self.core.with_clearance(inline_extent(units))?,
            ..self
        })
    }

    pub fn by_spread(self) -> Result<Self, LayoutError> {
        Ok(Self {
            core: self.core.by_spread()?,
            ..self
        })
    }

    #[must_use]
    pub const fn edge(self) -> ParallelNoteEdge {
        self.core.edge()
    }

    #[must_use]
    pub const fn font_size(self) -> FontSize {
        self.font_size
    }

    #[must_use]
    pub const fn characters_per_line(self) -> i32 {
        raw_inline_extent(self.core.line_extent()).div_euclid(self.core.cell())
    }

    #[must_use]
    pub const fn writing_mode(self) -> WritingMode {
        self.core.writing_mode()
    }
}

impl PageFormat {
    pub fn with_parallel_area(mut self, area: ParallelNoteArea) -> Result<Self, LayoutError> {
        self.grid = self.grid.with_parallel_area(area.core)?;
        self.checked()
    }

    #[must_use]
    pub fn parallel_area(self) -> Option<ParallelNoteArea> {
        self.grid
            .parallel_area()
            .and_then(ParallelNoteArea::from_core)
    }
}";

const AREA_CODEC: &str = r#"use super::{
    Fields, OptionField as Key, field_i32, field_name, malformed, non_negative_units, number,
    positive_units, unknown_field,
};
use crate::units::{block_extent, inline_extent, raw_block_extent, raw_inline_extent};
use crate::{FontSize, LayoutError, OptionKind, PageFormat, ParallelNoteArea, ParallelNoteEdge};

pub(super) fn write(out: &mut String, area: ParallelNoteArea) {
    let core = area.core;
    field_name(out, Key::ParallelEdge, area.edge().name());
    field_i32(out, Key::ParallelCell, core.cell());
    field_i32(out, Key::ParallelCharacters, area.characters_per_line());
    field_i32(out, Key::ParallelLineGap, raw_block_extent(core.line_gap()));
    field_i32(out, Key::ParallelNoteGap, raw_block_extent(core.note_gap()));
    if let Some(gap) = core.clearance() {
        field_i32(out, Key::ParallelClearance, raw_inline_extent(gap));
    }
    if core.uses_spread() {
        field_name(out, Key::ParallelAdjustment, "spread");
    }
}

pub(super) fn present(fields: &Fields<'_, Key>) -> bool {
    [
        Key::ParallelEdge,
        Key::ParallelCell,
        Key::ParallelCharacters,
        Key::ParallelLineGap,
        Key::ParallelNoteGap,
        Key::ParallelClearance,
        Key::ParallelAdjustment,
    ]
    .into_iter()
    .any(|key| fields.get(key).is_some())
}

pub(super) fn read(fields: &Fields<'_, Key>, grid: PageFormat) -> Result<PageFormat, LayoutError> {
    use ParallelNoteEdge::{Foot, ForeEdge, Head, Right};
    if !present(fields) {
        return Ok(grid);
    }
    let need = |key| {
        fields.get(key).ok_or_else(|| {
            malformed("a parallel note area needs an edge, cell size and character count")
        })
    };
    let name = need(Key::ParallelEdge)?;
    let edge = [Head, Foot, Right, ForeEdge]
        .into_iter()
        .find(|p| p.name() == name)
        .ok_or_else(unknown_field)?;
    let cell = positive_units(need(Key::ParallelCell)?, OptionKind::FontSize)?;
    let font_size = FontSize(cell);
    let count = number(need(Key::ParallelCharacters)?)?;
    let mut area = jlreq_core::ParallelNoteArea::new(edge, cell.raw(), count)?;
    let spacing = |key, kind| {
        fields
            .get(key)
            .map(|v| non_negative_units(v, kind).map(block_extent))
            .transpose()
    };
    let line =
        spacing(Key::ParallelLineGap, OptionKind::LineGap)?.unwrap_or_else(|| area.line_gap());
    area = area.with_line_gap(line)?.with_note_gap(
        spacing(Key::ParallelNoteGap, OptionKind::ParallelNoteGap)?.unwrap_or(line),
    )?;
    if let Some(gap) = fields.get(Key::ParallelClearance) {
        area = area.with_clearance(inline_extent(non_negative_units(
            gap,
            OptionKind::ParallelClearance,
        )?))?;
    }
    let core = match fields.get(Key::ParallelAdjustment) {
        Some("spread") => area.by_spread()?,
        None | Some("page") => area,
        _ => return Err(unknown_field()),
    };
    grid.with_parallel_area(ParallelNoteArea { font_size, core })
}"#;

const AREA_RECORD: &str = r#"named!(OptionField {
    Characters => "characters-per-line",
    Lines => "lines-per-column",
    Columns => "columns",
    ColumnGap => "column-gap",
    OrphanLines => "orphan-minimum-lines",
    WidowLines => "widow-minimum-lines",
    ParallelEdge => "parallel-edge",
    ParallelCell => "parallel-cell",
    ParallelCharacters => "parallel-characters",
    ParallelLineGap => "parallel-line-gap",
    ParallelNoteGap => "parallel-note-gap",
    ParallelClearance => "parallel-clearance",
    ParallelAdjustment => "parallel-adjustment",
    LineExtent => "line-extent",
    FontSize => "font-size",
    WritingMode => "writing-mode",
    Alignment => "alignment",
    BaseDirection => "base-direction",
    LineGap => "line-gap",
    TabWidth => "tab-width",
    FirstLineIndent => "first-line-indent",
    Widow => "widow",
    RubyInline => "ruby-inline",
    RubyBlock => "ruby-block",
    Language => "language",
});

fn write_line_minima(out: &mut String, format: PageFormat) {
    for (key, count) in [
        (OptionField::OrphanLines, format.orphan()),
        (OptionField::WidowLines, format.widow()),
    ] {
        if count.get() != 1 {
            field_i32(out, key, i32::from(count.get()));
        }
    }
}

fn write_options(out: &mut String, options: &LayoutOptions) {
    out.push_str(RecordKind::Option.name());
    if let Some(format) = options.page_format {
        field_i32(out, OptionField::Characters, format.characters_per_line());
        field_i32(out, OptionField::Lines, format.lines_per_column());
        field_i32(out, OptionField::Columns, format.columns());
        field_i32(
            out,
            OptionField::ColumnGap,
            crate::units::raw_inline_extent(format.grid.column_gap()),
        );
        write_line_minima(out, format);
        if let Some(area) = format.parallel_area() {
            parallel::write(out, area);
        }
    } else {
        field_i32(out, OptionField::LineExtent, options.line_extent.raw());
    }
    field_i32(out, OptionField::FontSize, options.font_size.raw());
    field_name(
        out,
        OptionField::WritingMode,
        writing_mode_name(options.writing_mode),
    );
    field_name(
        out,
        OptionField::Alignment,
        alignment_name(options.alignment),
    );
    field_name(
        out,
        OptionField::BaseDirection,
        base_direction_name(options.base_direction),
    );
    field_i32(out, OptionField::LineGap, options.line_gap);
    field_usize(out, OptionField::TabWidth, usize::from(options.tab_width));
    field_i32(out, OptionField::FirstLineIndent, options.first_line_indent);
    write_widow(out, OptionField::Widow, options.widow);
    field_usize(
        out,
        OptionField::RubyInline,
        usize::from(options.ruby_scale.inline),
    );
    field_usize(
        out,
        OptionField::RubyBlock,
        usize::from(options.ruby_scale.block),
    );
    field_quoted(out, OptionField::Language, &options.language);
    out.push('\n');

    for feature in &options.features {
        out.push_str(RecordKind::Feature.name());
        out.push(' ');
        out.push_str(&tag_text(feature.tag));
        out.push('=');
        out.push_str(&feature.value.to_string());
        out.push('\n');
    }
    for variation in &options.variations {
        out.push_str(RecordKind::Variation.name());
        out.push(' ');
        out.push_str(&tag_text(variation.tag));
        out.push('=');
        out.push_str(&variation.value.to_string());
        out.push('\n');
    }
    for stop in &options.tab_stops {
        out.push_str(RecordKind::TabStop.name());
        field_i32(out, TabStopField::Position, stop.position.raw());
        field_name(
            out,
            TabStopField::Alignment,
            &tab_alignment_name(stop.alignment),
        );
        out.push('\n');
    }

    write_limits(out, options.limits);
    write_policy(out, options);
}

impl Reader {
    fn dimensions(fields: &Fields<'_, OptionField>) -> Result<LayoutOptions, LayoutError> {
        let page = [
            OptionField::Characters,
            OptionField::Lines,
            OptionField::Columns,
            OptionField::ColumnGap,
        ]
        .map(|key| fields.get(key));
        let has_page = page.iter().any(Option::is_some)
            || fields.get(OptionField::OrphanLines).is_some()
            || fields.get(OptionField::WidowLines).is_some()
            || parallel::present(fields);
        let size = fields
            .get(OptionField::FontSize)
            .ok_or_else(|| malformed("an option record needs a font size"))?;
        let em = FontSize(positive_units(size, OptionKind::FontSize)?);
        let line_gap = fields
            .get(OptionField::LineGap)
            .map(|value| non_negative_units(value, OptionKind::LineGap))
            .transpose()?
            .unwrap_or_default();
        if let Some(extent) = fields.get(OptionField::LineExtent) {
            if has_page {
                return Err(malformed("a page grid already determines the line extent"));
            }
            let extent = LineExtent(positive_units(extent, OptionKind::LineExtent)?);
            let mut options = LayoutOptions::new(extent, em);
            options.line_gap = line_gap;
            return Ok(options);
        }
        let [Some(chars), Some(lines), Some(columns), Some(gap)] = page else {
            return Err(malformed(
                "an option record needs a line extent or a complete page grid",
            ));
        };
        let counts = GridCounts {
            characters_per_line: number(chars)?,
            lines_per_column: number(lines)?,
            columns: number(columns)?,
        };
        let grid = PageFormat::try_new(em, counts)?.gaps(
            crate::units::block_extent(line_gap),
            crate::units::inline_extent(non_negative_units(gap, OptionKind::ColumnGap)?),
        )?;
        let grid = parallel::read(fields, grid)?;
        let minimum = |key| {
            fields
                .get(key)
                .map_or(Ok(std::num::NonZeroU16::MIN), number)
        };
        Ok(LayoutOptions::for_pages(
            grid.with_orphan(minimum(OptionField::OrphanLines)?)
                .with_widow(minimum(OptionField::WidowLines)?),
        ))
    }

    fn read_option(&mut self, rest: &str) -> Result<(), LayoutError> {
        let fields = fields_of::<OptionField>(rest)?;
        let mut options = Self::dimensions(&fields)?;
        for field in &fields {
            match field.key {
                OptionField::WritingMode => {
                    options.writing_mode =
                        writing_mode_of(&field.value).ok_or_else(unknown_field)?;
                },
                OptionField::Alignment => {
                    options.alignment = alignment_of(&field.value).ok_or_else(unknown_field)?;
                },
                OptionField::BaseDirection => {
                    options.base_direction =
                        base_direction_of(&field.value).ok_or_else(unknown_field)?;
                },
                OptionField::LineExtent
                | OptionField::FontSize
                | OptionField::LineGap
                | OptionField::Characters
                | OptionField::Lines
                | OptionField::Columns
                | OptionField::ColumnGap
                | OptionField::OrphanLines
                | OptionField::WidowLines
                | OptionField::ParallelEdge
                | OptionField::ParallelCell
                | OptionField::ParallelCharacters
                | OptionField::ParallelLineGap
                | OptionField::ParallelNoteGap
                | OptionField::ParallelClearance
                | OptionField::ParallelAdjustment => {},
                OptionField::TabWidth => options.tab_width = number(&field.value)?,
                OptionField::FirstLineIndent => {
                    options.first_line_indent =
                        non_negative_units(&field.value, OptionKind::FirstLineIndent)?;
                },
                OptionField::Widow => options.widow = widow_of(&field.value)?,
                OptionField::RubyInline => {
                    options.ruby_scale.inline = EmFraction::new(number(&field.value)?);
                },
                OptionField::RubyBlock => {
                    options.ruby_scale.block = EmFraction::new(number(&field.value)?);
                },
                OptionField::Language => field.value.clone_into(&mut options.language),
            }
        }
        options.check_parallel_area()?;
        self.options.set(
            options,
            malformed("a bundle states its options more than once"),
        )
    }
}"#;

fn parallel_positions(tree: &Tree) -> Result<(), Error> {
    let source = required(tree, NOTE_PLACEMENT)?;
    for left in ["left", "!left"] {
        if tree
            .primitives(source, &BAND_POINTS.replace("LEFT", left))
            .is_ok()
        {
            let model = POSITION_TERMS.replace("LEFT", left);
            return definitions(tree, MODEL, "PageGrid", &model);
        }
    }
    Err(Error::Unsupported("parallel note edges"))
}

const BAND_POINTS: &str = r"use super::{ParallelNoteArea, ParallelNoteEdge};
use crate::axis::{BlockExtent, BlockOffset, InlineOffset, PagePoint};
use crate::region::grid::{PageGrid, PagePosition};

impl ParallelNoteArea {
    pub(in crate::region::grid) const fn leading(self, left: bool) -> bool {
        match self.edge {
            ParallelNoteEdge::Head => true,
            ParallelNoteEdge::Foot | ParallelNoteEdge::Right => false,
            ParallelNoteEdge::ForeEdge => LEFT,
        }
    }
}

impl PageGrid {
    fn parallel_edge(
        self,
        vertical: bool,
        start: BlockOffset,
        depth: BlockExtent,
    ) -> Option<BlockOffset> {
        let far = BlockOffset::zero().advanced_by(self.size.block());
        if start < BlockOffset::zero() || start >= far || !depth.is_positive() {
            return None;
        }
        let rest = start.extent_to(far).checked_sub(depth)?;
        if rest.is_negative() {
            return None;
        }
        Some(if vertical {
            BlockOffset::zero().advanced_by(rest)
        } else {
            start
        })
    }

    #[must_use]
    pub fn parallel_target(self, position: PagePosition) -> Option<BlockOffset> {
        let area = self.parallel?;
        let (_, across) = PagePoint::margin_offsets(position.origin.coordinates(), area.vertical());
        self.parallel_edge(area.vertical(), across.narrow(), position.line_depth)
    }

    #[must_use]
    pub fn parallel_position(
        self,
        page: usize,
        offset: BlockOffset,
        depth: BlockExtent,
    ) -> Option<PagePosition> {
        if page == 0 {
            return None;
        }
        let area = self.parallel?;
        let left = Self::left_page(area.writing_mode(), page);
        let inline = if area.leading(left) {
            InlineOffset::zero()
        } else {
            let before = self.size.inline().checked_sub(area.line_extent())?;
            InlineOffset::zero().advanced_by(before)
        };
        let block = self.parallel_edge(area.vertical(), offset, depth)?;
        let origin = if area.vertical() {
            PagePoint::vertical(block, inline)
        } else {
            PagePoint::horizontal(inline, block)
        };
        Some(PagePosition {
            page,
            column: self.columns.checked_sub(1)?,
            left,
            origin,
            interlinear: BlockExtent::zero(),
            line_depth: depth,
        })
    }
}";

const POSITION_TERMS: &str = r"def parallelFrame (limit body depth band : Nat) : Option (Nat × Nat) :=
  if body + band ≤ limit then some (body + band,depth) else none

def parallelBefore (head fore left : Bool) : Bool :=
  head || (fore && LEFT)

def parallelBands (before : Bool) (body gap measure : Nat) : Nat × Nat :=
  if before then (gap + measure, 0) else (0, body + gap + measure - measure)

def parallelEdge (vertical : Bool) (limit start depth : Nat) : Option Nat :=
  if start < limit ∧ 0 < depth ∧ depth ≤ limit - start then
    some (if vertical then limit - start - depth else start)
  else none";

fn parallel_area(tree: &Tree) -> Result<(), Error> {
    let source = required(tree, NOTE_AREA)?;
    for (guard, test) in [(">=", "<"), (">", "≤")] {
        if tree
            .primitives(source, &NOTE_BAND.replace("GUARD", guard))
            .is_ok()
        {
            let model = BAND_TERMS.replace("GUARD", test);
            return definitions(tree, MODEL, "PageGrid", &model);
        }
    }
    Err(Error::Unsupported("parallel note dimensions"))
}

const BAND_TERMS: &str = r"def parallelMeasure (limit cell characters : Nat) : Option Nat :=
  if 0 < cell ∧ 0 < characters ∧ cell * characters ≤ limit then some (cell * characters)
  else none

def parallelGap (noteCell : Nat) : Nat :=
  (noteCell + 1) / 2

def parallelSpacing (line : Nat) (between : Option Nat) : Nat :=
  between.getD line

def parallelReservation (limit body cell measure : Nat) (clearance : Option Nat) : Option Nat :=
  let total := measure + clearance.getD (body + body)
  if cell GUARD body ∧ total ≤ limit then some total else none";

const NOTE_BAND: &str = r#"use crate::axis::{BlockExtent, InlineExtent};
use crate::model::{InputError, InputErrorCode, Size, WritingMode};

mod placement;

#[cfg(kani)]
mod kani_laws;

const fn invalid_area() -> InputError {
    InputError::new(
        InputErrorCode::InvalidSize,
        None,
        "parallel notes need positive cells and counts, nonnegative gaps and a compatible edge",
    )
}

/// Edge of the text area occupied by parallel notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParallelNoteEdge {
    /// Above the vertical text.
    Head,
    /// Below the vertical text.
    Foot,
    /// To the right of the horizontal text on both pages.
    Right,
    /// Beside the horizontal text, away from the binding.
    ForeEdge,
}

impl ParallelNoteEdge {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Foot => "foot",
            Self::Right => "right",
            Self::ForeEdge => "fore-edge",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParallelNoteArea {
    edge: ParallelNoteEdge,
    cell: i32,
    line_extent: InlineExtent,
    line_gap: BlockExtent,
    note_gap: BlockExtent,
    clearance: Option<InlineExtent>,
    spread: bool,
}

impl ParallelNoteArea {
    pub fn new(edge: ParallelNoteEdge, cell: i32, characters: i32) -> Result<Self, InputError> {
        let size = Size::square(cell)?;
        let line_extent = size
            .inline()
            .grid_span(characters, InlineExtent::zero())
            .ok_or_else(invalid_area)?;
        let line_gap = size.block().half_rounded_up();
        Ok(Self {
            edge,
            cell,
            line_extent,
            line_gap,
            note_gap: line_gap,
            clearance: None,
            spread: false,
        })
    }

    pub const fn with_line_gap(mut self, gap: BlockExtent) -> Result<Self, InputError> {
        if gap.is_negative() {
            return Err(invalid_area());
        }
        self.line_gap = gap;
        Ok(self)
    }

    pub const fn with_note_gap(mut self, gap: BlockExtent) -> Result<Self, InputError> {
        if gap.is_negative() {
            return Err(invalid_area());
        }
        self.note_gap = gap;
        Ok(self)
    }

    pub const fn with_clearance(mut self, clearance: InlineExtent) -> Result<Self, InputError> {
        if clearance.is_negative() {
            return Err(invalid_area());
        }
        self.clearance = Some(clearance);
        Ok(self)
    }

    pub const fn by_spread(mut self) -> Result<Self, InputError> {
        if !self.vertical() {
            return Err(invalid_area());
        }
        self.spread = true;
        Ok(self)
    }

    #[must_use]
    pub const fn edge(self) -> ParallelNoteEdge {
        self.edge
    }

    #[must_use]
    pub const fn writing_mode(self) -> WritingMode {
        if self.vertical() {
            WritingMode::VerticalRl
        } else {
            WritingMode::HorizontalTb
        }
    }

    const fn vertical(self) -> bool {
        matches!(
            self.edge,
            ParallelNoteEdge::Head | ParallelNoteEdge::Foot
        )
    }

    #[must_use]
    pub const fn uses_spread(self) -> bool {
        self.spread
    }

    #[must_use]
    pub const fn cell(self) -> i32 {
        self.cell
    }

    #[must_use]
    pub const fn line_extent(self) -> InlineExtent {
        self.line_extent
    }

    #[must_use]
    pub const fn line_gap(self) -> BlockExtent {
        self.line_gap
    }

    #[must_use]
    pub const fn note_gap(self) -> BlockExtent {
        self.note_gap
    }

    #[must_use]
    pub const fn clearance(self) -> Option<InlineExtent> {
        self.clearance
    }

    #[must_use]
    pub fn reservation(self, body: i32) -> Option<InlineExtent> {
        if self.cell GUARD body {
            return None;
        }
        let gap = match self.clearance {
            Some(gap) => gap,
            None => {
                let body = crate::axis::inline_extent(body);
                body.checked_add(body)?
            },
        };
        self.line_extent.checked_add(gap)
    }
}"#;

fn parallel_notes(tree: &Tree) -> Result<(), Error> {
    let source = required(tree, NOTE_LINES)?;
    for (guard, same) in [("==", "="), ("!=", "≠")] {
        let grammar = PARALLEL_LINES.replace("SAME_PAGE", guard);
        for lower in ["max", "min"] {
            let scan = grammar.replace("FLOOR", lower);
            for split in ["max", "min"] {
                if tree
                    .primitives(source, &scan.replace("REQUIRED", split))
                    .is_ok()
                {
                    let model = PARALLEL_TERMS
                        .replace("SAME_PAGE", same)
                        .replace("FLOOR", lower)
                        .replace("REQUIRED", split);
                    return definitions(tree, MODEL, "PageGrid", &model);
                }
            }
        }
    }
    Err(Error::Unsupported("parallel note alignment and carry"))
}

const PARALLEL_TERMS: &str = r"def parallelRoom (first : Bool) (free gap depth : Nat) : Option Nat :=
  let cost := (if first then 0 else gap) + depth
  if cost ≤ free then some (free - cost) else none

def parallelCount (first : Bool) (free : Nat) : List (Nat × Nat) → Nat
  | [] => 0
  | (gap,depth) :: rows =>
    match parallelRoom first free gap depth with
    | none => 0
    | some left => 1 + parallelCount false left rows

def parallelCost (first : Bool) : List (Nat × Nat) → Nat
  | [] => 0
  | (gap,depth) :: rows =>
    (if first then depth else gap + depth) + parallelCost false rows

def parallelTarget (source page target : Nat) : Nat :=
  if source SAME_PAGE page then target else 0

def parallelStart (packed shift slack target : Nat) : Nat :=
  min (FLOOR target (packed + shift)) (packed + slack)

def parallelForward (shift : Nat) : List (Nat × Nat) → List Nat
  | [] => []
  | (packed,target) :: rest =>
    let required := max shift (target - packed)
    required :: parallelForward required rest

def parallelBackward (slack : Nat) : List Nat → List Nat
  | [] => []
  | requested :: rest =>
    let later := parallelBackward slack rest
    min requested (later.headD slack) :: later

def parallelShifts (slack shift : Nat) : List (Nat × Nat) → List Nat
  | [] => []
  | (packed,target) :: rest =>
    let applied := parallelStart packed shift slack target - packed
    applied :: parallelShifts slack applied rest

def parallelLeaves (limit previous reference : Nat) : Option (Nat × Nat) :=
  let next := max reference (previous + 1)
  if next > limit then none
  else if next = 1 then some (1,1)
  else
    let even := next - next % 2
    if even + 1 ≤ limit then some (even,even + 1) else none

def parallelCut (localRows front required : Nat) : Nat :=
  REQUIRED (min localRows front) required

def parallelLeafTarget (packed : Bool) (source page target stop : Nat) : Nat :=
  if packed || source < page then 0
  else if source > page then stop
  else target

def parallelRetreat (following : Nat) : List (Nat × Nat) → List (Nat × Nat)
  | [] => []
  | (gap,depth) :: rows => (following,depth) :: parallelRetreat gap rows

def parallelRequired (room : Nat) (rows : List (Nat × Nat)) : Nat :=
  rows.length - parallelCount false room (parallelRetreat 0 rows.reverse)

def parallelSplit (room localRows : Nat) (rows : List (Nat × Nat)) : Nat :=
  parallelCut localRows (parallelCount true room rows) (parallelRequired room rows)";

const PARALLEL_LINES: &str = r#"use super::PageGrid;
use crate::axis::{BlockExtent, BlockOffset};
use crate::model::{InputError, InputErrorCode};
use alloc::vec::Vec;

mod area;

pub use area::{ParallelNoteArea, ParallelNoteEdge};

#[cfg(kani)]
mod kani_laws;

const fn invalid() -> InputError {
    InputError::new(
        InputErrorCode::InvalidLineExtent,
        None,
        "a parallel note needs an ordered reference and room for every line",
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelNoteLine {
    page: usize,
    target: Option<BlockOffset>,
    depth: BlockExtent,
    gap: BlockExtent,
}

impl ParallelNoteLine {
    pub fn new(
        page: usize,
        target: Option<BlockOffset>,
        depth: BlockExtent,
        gap: BlockExtent,
    ) -> Result<Self, InputError> {
        if page == 0
            || target.is_some_and(|at| at < BlockOffset::zero())
            || !depth.is_positive()
            || gap.is_negative()
        {
            return Err(invalid());
        }
        Ok(Self {
            page,
            target,
            depth,
            gap,
        })
    }

    fn take(self, free: BlockExtent, first: bool) -> Option<BlockExtent> {
        let gap = if first { BlockExtent::zero() } else { self.gap };
        let room = free.checked_sub(gap)?;
        let left = room.checked_sub(self.depth)?;
        (!left.is_negative()).then_some(left)
    }

    fn goal(self, page: usize) -> BlockOffset {
        if self.page SAME_PAGE page {
            self.target.unwrap_or_else(BlockOffset::zero)
        } else {
            BlockOffset::zero()
        }
    }

    fn align(
        self,
        row: &mut (usize, BlockOffset),
        shift: BlockExtent,
        slack: BlockExtent,
    ) -> BlockExtent {
        let (page, position) = row;
        let packed = *position;
        let lower = packed.advanced_by(shift);
        let upper = packed.advanced_by(slack);
        let target = self.goal(*page);
        *position = target.FLOOR(lower).min(upper);
        packed.extent_to(*position)
    }
}

fn validate(lines: &[ParallelNoteLine], limit: BlockExtent) -> Result<(), InputError> {
    let mut previous = 0_usize;
    let end = BlockOffset::zero().advanced_by(limit);
    for line in lines {
        if line.page < previous
            || line.target.is_none() && line.page != previous
            || line.target.is_some_and(|offset| offset >= end)
            || line.depth > limit
        {
            return Err(invalid());
        }
        previous = line.page;
    }
    Ok(())
}

/// A full page keeps its packed positions.
/// Otherwise the unused extent gives the latest start of every line in a backward pass.
fn fill_page(
    lines: &[ParallelNoteLine],
    page: usize,
    limit: BlockExtent,
    rows: &mut Vec<(usize, BlockOffset)>,
) -> Option<usize> {
    let start = rows.len();
    let end = BlockOffset::zero().advanced_by(limit);
    let mut free = limit;
    for line in lines {
        if line.page > page {
            break;
        }
        let Some(left) = line.take(free, rows.len() == start) else {
            return rows.len().checked_sub(start);
        };
        let position = end.retreated_by(left).retreated_by(line.depth);
        rows.push((page, position));
        free = left;
    }
    let filled = rows.get_mut(start..)?;
    let mut shift = BlockExtent::zero();
    for (line, row) in lines.iter().zip(&mut *filled) {
        shift = line.align(row, shift, free);
    }
    Some(filled.len())
}

fn spread_pages(previous: usize, reference: usize) -> Option<(usize, usize)> {
    let next = reference.max(previous.checked_add(1)?);
    if next == 1 {
        return Some((1, 1));
    }
    let even = next.checked_sub(next % 2)?;
    Some((even, even.checked_add(1)?))
}

fn packed_prefix(lines: &[ParallelNoteLine], last: usize, limit: BlockExtent) -> Option<usize> {
    let mut free = limit;
    let mut count = 0_usize;
    for line in lines.iter().take_while(|line| line.page <= last) {
        let Some(left) = line.take(free, count == 0) else {
            break;
        };
        free = left;
        count = count.checked_add(1)?;
    }
    Some(count)
}

/// Work backwards to find the fewest lines that must stay on the first leaf.
/// The gap belongs to the following line.
fn required_prefix(lines: &[ParallelNoteLine], limit: BlockExtent) -> Option<usize> {
    let mut following = BlockExtent::zero();
    let mut free = limit;
    for (index, line) in lines.iter().enumerate().rev() {
        let left = free
            .checked_sub(following)
            .and_then(|room| room.checked_sub(line.depth));
        let Some(remaining) = left.filter(|space| !space.is_negative()) else {
            return index.checked_add(1);
        };
        following = line.gap;
        free = remaining;
    }
    Some(0)
}

fn spread_cut(local: usize, front: usize, required: usize) -> usize {
    local.min(front).REQUIRED(required)
}

const fn on_leaf(
    line: &ParallelNoteLine,
    page: usize,
    packed: bool,
    end: BlockOffset,
) -> ParallelNoteLine {
    let source = line.page;
    let target = if packed || source < page {
        Some(BlockOffset::zero())
    } else if source > page {
        Some(end)
    } else {
        line.target
    };
    ParallelNoteLine {
        page,
        target,
        ..*line
    }
}

impl PageGrid {
    fn spread_leaf(
        self,
        lines: &[ParallelNoteLine],
        (page, packed): (usize, bool),
        rows: &mut Vec<(usize, BlockOffset)>,
    ) -> Option<()> {
        let limit = self.size.block();
        let end = BlockOffset::zero().advanced_by(limit);
        let leaf = lines
            .iter()
            .map(|line| on_leaf(line, page, packed, end))
            .collect::<Vec<_>>();
        let placed = fill_page(&leaf, page, limit, rows)?;
        (placed == lines.len()).then_some(())
    }

    fn spread(
        self,
        lines: &[ParallelNoteLine],
        (first, last): (usize, usize),
        rows: &mut Vec<(usize, BlockOffset)>,
    ) -> Option<usize> {
        let limit = self.size.block();
        if first == last {
            return fill_page(lines, first, limit, rows);
        }
        let front = packed_prefix(lines, last, limit)?;
        let back = packed_prefix(lines.get(front..)?, last, limit)?;
        let count = front.checked_add(back)?;
        let packed = lines.get(count).is_some_and(|line| last >= line.page);
        let here = lines.get(..count)?;
        let cut = if packed {
            front
        } else {
            let local = here.partition_point(|line| line.page <= first);
            spread_cut(local, front, required_prefix(here, limit)?)
        };
        self.spread_leaf(here.get(..cut)?, (first, packed), rows)?;
        self.spread_leaf(here.get(cut..)?, (last, packed), rows)?;
        Some(count)
    }

    pub fn place_vertical_parallel_notes_by_spread(
        self,
        mut lines: &[ParallelNoteLine],
    ) -> Result<Vec<(usize, BlockOffset)>, InputError> {
        validate(lines, self.size.block())?;
        let mut rows = Vec::with_capacity(lines.len());
        let mut previous = 0_usize;
        while let Some(line) = lines.first() {
            let (first, last) = spread_pages(previous, line.page).ok_or_else(invalid)?;
            let used = self
                .spread(lines, (first, last), &mut rows)
                .ok_or_else(invalid)?;
            if used == 0 {
                return Err(invalid());
            }
            lines = lines.get(used..).ok_or_else(invalid)?;
            previous = last;
        }
        Ok(rows)
    }

    pub fn place_parallel_notes(
        self,
        mut lines: &[ParallelNoteLine],
    ) -> Result<Vec<(usize, BlockOffset)>, InputError> {
        let limit = self.size.block();
        validate(lines, limit)?;
        let mut rows = Vec::with_capacity(lines.len());
        let mut page = 0_usize;
        while let Some(first) = lines.first() {
            page = first.page.max(page.checked_add(1).ok_or_else(invalid)?);
            let used = fill_page(lines, page, limit, &mut rows).ok_or_else(invalid)?;
            if used == 0 {
                return Err(invalid());
            }
            lines = lines.get(used..).ok_or_else(invalid)?;
        }
        Ok(rows)
    }
}"#;

fn interlinear_marks(tree: &Tree) -> Result<(), Error> {
    tree.primitives(
        required(tree, "crates/jlreq-core/src/pipeline/composition.rs")?,
        RENDER_MARKS,
    )?;
    let source = required(tree, "crates/jlreq-core/src/pipeline/placement.rs")?;
    for (method, shift) in [("retreated_by", "-"), ("advanced_by", "+")] {
        let expected = MARKS.replace("SHIFT", method);
        for edge in ["max", "min"] {
            if tree
                .primitives(source, &expected.replace("EDGE", edge))
                .is_ok()
            {
                return definitions(
                    tree,
                    MODEL,
                    "PageGrid",
                    &MARK_POSITION
                        .replace("SHIFT", shift)
                        .replace("PROTECT", edge),
                );
            }
        }
    }
    Err(Error::Unsupported("interlinear reference mark"))
}

const MARK_POSITION: &str = r"def markOrigin (edge : Int) (width : Nat) : Int :=
  PROTECT (max (-9223372036854775808) (edge SHIFT width)) 0

def bandDepth (body annotation mirrored : Nat) : Nat × Nat × Nat :=
  (annotation, body, body + annotation + mirrored)";

const RENDER_MARKS: &str = r"
impl Composer {
    fn place_line(
        &mut self,
        preparation: &LinePreparation<'_>,
        block_origin: WideOffset<Block>,
        trace: &mut Trace,
    ) -> Result<(Line, i64, LineDepth), ComposeError> {
        let body = self.prepare_line_body(preparation, trace)?;
        self.finish_placed_line(preparation, PositionedLine { body, block_origin }, trace)
    }
    fn finish_placed_line(
        &mut self,
        preparation: &LinePreparation<'_>,
        positioned: PositionedLine,
        trace: &mut Trace,
    ) -> Result<(Line, i64, LineDepth), ComposeError> {
        let &LinePreparation {
            paragraph,
            style,
            context,
            ..
        } = preparation;
        let PositionedLine { body, block_origin } = positioned;
        let range = context.source_range(paragraph.text.clusters())?;
        let PlannedLineBody {
            rendered,
            ruby,
            alignment_offset,
            jidori,
            ..
        } = body;
        let RenderedLineBody {
            placed,
            cursor,
            block_extent,
        } = rendered;

        trace_placed_clusters(
            context,
            &placed.clusters,
            |offset| block_origin.translated_by(offset).narrow(),
            trace,
        );

        let occupied = WideOffset::<Inline>::from_wide(alignment_offset)
            .extent_to(cursor)
            .units();
        let hanging = placed_line_hanging(context.with_style(paragraph, style), occupied, trace);
        record_line_reasoning(
            &JidoriRecording {
                paragraph,
                context,
                runs: &jidori,
            },
            trace,
        );
        let PlacedBody {
            clusters: placed,
            exact_inline,
        } = placed;
        let mut line = Line {
            range,
            inline_origin: WideOffset::<Inline>::from_wide(alignment_offset).narrow(),
            block_origin: block_origin.narrow(),
            inline_extent: WideExtent::<Inline>::from_wide(line_width(occupied, hanging)).narrow(),
            block_extent,
            clusters: placed,
            attachments: Vec::new(),
            trims: line_trims(paragraph, context.start, context.end),
        };
        let exact_block_extent = place_attachments(
            AttachmentInput {
                input: context.with_style(paragraph, style),
                exact: ExactLine {
                    block_origin,
                    positions: &exact_inline,
                    ruby: Some(ruby),
                },
            },
            &mut line,
            &mut self.line_scratch.construct_ordinals,
            trace,
        )?;
        trace_line_finished(
            line_site(paragraph, context.ordinal(), context.start, context.end),
            &line,
            trace,
        );
        Ok((line, line_width(occupied, hanging), exact_block_extent))
    }
}
";

const MARKS: &str = r"
#[derive(Debug, PartialEq, Eq)]
pub(super) struct LineDepth {
    pub(super) full: WideExtent<Block>,
    pub(super) before: BlockExtent,
    pub(super) reserved: BlockExtent,
}

impl LineDepth {
    fn from_bands(body: BlockExtent, annotation: BlockExtent, mirrored: BlockExtent) -> Self {
        let full = WideExtent::from_extent(body)
            .clamped_add(WideExtent::from_extent(annotation))
            .clamped_add(WideExtent::from_extent(mirrored));
        Self {
            full,
            before: annotation,
            reserved: body,
        }
    }
}

struct AttachmentFrame<'a> {
    line: &'a mut Line,
    exact_inline: &'a [WideOffset<Inline>],
    trace: &'a mut Trace,
    attachment_extent: BlockExtent,
    mirrored_extent: BlockExtent,
    ruby_plans: Option<vec::IntoIter<PlannedRubyConstruct>>,
}

pub(super) fn place_attachments(
    input: AttachmentInput<'_>,
    line: &mut Line,
    construct_ordinals: &mut Vec<usize>,
    trace: &mut Trace,
) -> Result<LineDepth, crate::ComposeError> {
    let AttachmentInput {
        input: settings,
        exact,
    } = input;
    let LineInput {
        paragraph, context, ..
    } = settings;
    let mut frame = AttachmentFrame {
        line,
        exact_inline: exact.positions,
        trace,
        attachment_extent: BlockExtent::zero(),
        mirrored_extent: BlockExtent::zero(),
        ruby_plans: exact.ruby.map(|ruby| ruby.constructs.into_iter()),
    };
    paragraph.collect_constructs_overlapping(context.start, context.end, construct_ordinals);
    for ordinal in construct_ordinals.iter().copied() {
        let Some(attachment) = paragraph.constructs.get(ordinal) else {
            continue;
        };
        frame.place_construct(settings, ordinal, attachment.structure())?;
    }
    let AttachmentFrame {
        line: placed_line,
        attachment_extent,
        mirrored_extent,
        ruby_plans,
        ..
    } = frame;
    if ruby_plans.is_some_and(|mut plans| plans.next().is_some()) {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    let depth = LineDepth::from_bands(placed_line.block_extent, attachment_extent, mirrored_extent);
    placed_line.block_extent = depth.full.narrow();
    let annotation_side = match paragraph.writing_mode {
        WritingMode::HorizontalTb => WideExtent::from_extent(attachment_extent),
        WritingMode::VerticalRl => WideExtent::from_extent(attachment_extent).reflected(),
    };
    open_the_annotation_side(placed_line, exact.block_origin.advanced_by(annotation_side));
    Ok(depth)
}

#[derive(Clone, Copy)]
enum OrnamentKind {
    Reference,
    Script(crate::construct::ScriptPosition),
}

impl OrnamentKind {
    const fn mirrored(self) -> bool {
        matches!(
            self,
            Self::Script(crate::construct::ScriptPosition::Subscript)
        )
    }
}

impl AttachmentFrame<'_> {
    fn place_construct(
        &mut self,
        input: LineInput<'_>,
        ordinal: usize,
        kind: &ConstructKind,
    ) -> Result<(), crate::ComposeError> {
        match kind {
            ConstructKind::Ruby(ruby) => self.place_ruby(
                input,
                RubyConstruct {
                    construct: ordinal,
                    ruby,
                },
            )?,
            ConstructKind::Emphasis { range, mark } => self.place_emphasis(
                input,
                EmphasisMark {
                    construct: ordinal,
                    range,
                    mark: *mark,
                },
            ),
            ConstructKind::ReferenceMark { range, mark } => self.place_run(
                input,
                AttachedRun {
                    ordinal,
                    range,
                    mark,
                    kind: OrnamentKind::Reference,
                },
            ),
            ConstructKind::Script {
                range,
                annotation: mark,
                position,
            } => self.place_run(
                input,
                AttachedRun {
                    ordinal,
                    range,
                    mark,
                    kind: OrnamentKind::Script(*position),
                },
            ),
            ConstructKind::TateChuYoko(_)
            | ConstructKind::Warichu(_)
            | ConstructKind::Furiwake { .. }
            | ConstructKind::Jidori { .. }
            | ConstructKind::Formula(_) => {},
        }
        Ok(())
    }
    fn place_run(&mut self, input: LineInput<'_>, run: AttachedRun<'_>) {
        let placed = place_attached_run(input.paragraph, self.line, self.exact_inline, run);
        if run.kind.mirrored() {
            self.mirrored_extent = self.mirrored_extent.max(placed);
        } else {
            self.attachment_extent = self.attachment_extent.max(placed);
        }
        if self.trace.wants(Categories::ORNAMENT) {
            let fact = match run.kind {
                OrnamentKind::Reference => Fact::ReferenceMark {
                    construct: run.ordinal,
                    advance: annotation_run_advance(run.mark),
                    size: run.mark.size().inline(),
                },
                OrnamentKind::Script(_) => Fact::Script {
                    construct: run.ordinal,
                    mirrored: run.kind.mirrored(),
                    advance: annotation_run_advance(run.mark),
                    size: run.mark.size().inline(),
                },
            };
            self.trace.push(
                line_site(
                    input.paragraph,
                    input.context.ordinal(),
                    input.context.start,
                    input.context.end,
                ),
                fact,
            );
        }
    }
}

fn mark_origin(
    end: WideOffset<Inline>,
    annotation_extent: WideExtent<Inline>,
) -> WideOffset<Inline> {
    end.SHIFT(annotation_extent).EDGE(WideOffset::zero())
}

fn place_attached_run(
    paragraph: &Paragraph,
    line: &mut Line,
    exact_inline: &[WideOffset<Inline>],
    run: AttachedRun<'_>,
) -> BlockExtent {
    let AttachedRun {
        ordinal,
        range,
        mark,
        kind,
    } = run;

    let Some((start, end)) = bounds_for_range(line, exact_inline, range) else {
        return BlockExtent::zero();
    };
    let annotation_extent = mark
        .clusters()
        .iter()
        .fold(WideExtent::zero(), |sum, cluster| {
            sum.clamped_add(WideExtent::from_extent(cluster.advance()))
        });
    let mut inline = if paragraph.on_grid && matches!(kind, OrnamentKind::Reference) {
        mark_origin(end, annotation_extent)
    } else {
        start.advanced_by(
            start
                .extent_to(end)
                .clamped_sub(annotation_extent)
                .half_trunc(),
        )
    };
    let turn = match kind {
        OrnamentKind::Reference => None,
        OrnamentKind::Script(_) => {
            let horizontal = paragraph.constructs.iter().any(|construct| {
                matches!(construct.structure(), ConstructKind::TateChuYoko(span)
                    if span.start <= range.start && range.end <= span.end)
            });
            Some(inline_turn(paragraph.writing_mode, !horizontal))
        },
    };
    let mut extent = BlockExtent::zero();
    for cluster in mark.clusters() {
        let size = cluster.size_override().unwrap_or_else(|| mark.size());
        let block = if kind.mirrored() {
            mirrored_attachment_block(paragraph, line)
        } else {
            attachment_block(paragraph, size)
        };
        line.attachments.push(Attachment {
            construct: ordinal,
            base_range: range.clone(),
            range: cluster.range(),
            inline: inline.narrow(),
            block,
            advance: cluster.advance(),
            size,
            writing_mode: paragraph.writing_mode,
            transform: turn.unwrap_or_else(|| {
                annotation_transform(
                    paragraph.writing_mode,
                    cluster.frame_override().unwrap_or_else(|| mark.frame()),
                )
            }),
            symbol: None,
        });
        extent = extent.max(size.block());
        inline = inline.advanced_by(WideExtent::from_extent(cluster.advance()));
    }
    extent
}

/// The exact inline extent of the placements a line set for the source bytes `range`: the first one's position, and the furthest any of them reaches.
///
/// `exact_inline` is the exact position of each of the line's clusters, so the extent is the one the base has and not one measured between clamped positions.
pub(super) fn bounds_for_range(
    line: &Line,
    exact_inline: &[WideOffset<Inline>],
    range: &Range<usize>,
) -> Option<(WideOffset<Inline>, WideOffset<Inline>)> {
    let mut matching = line
        .clusters
        .iter()
        .zip(exact_inline.iter().copied())
        .filter(|(placement, _)| ranges_overlap(&placement.range, range));
    let (first, start) = matching.next()?;
    let mut end = placement_inline_end(first, start);
    for (placement, placement_start) in matching {
        end = end.max(placement_inline_end(placement, placement_start));
    }
    Some((start, end))
}

/// Where a placement that starts at the exact inline position `start` ends along the line: past its advance, or past its block size for a tate-chu-yoko member, which stands across the line.
pub(super) fn placement_inline_end(
    placement: &ClusterPlacement,
    start: WideOffset<Inline>,
) -> WideOffset<Inline> {
    start.advanced_by(placement_inline_extent(placement))
}

fn placement_inline_extent(placement: &ClusterPlacement) -> WideExtent<Inline> {
    if placement.transform == CoordinateTransform::TateChuYoko {
        WideExtent::from_extent(placement.size.block().turned())
    } else {
        WideExtent::from_extent(placement.advance)
    }
}
";

fn folded_prefix(tree: &Tree) -> Result<(), Error> {
    let source = required(tree, "crates/jlreq-core/src/region/page_plan/spanning.rs")?;
    for (outside, inside) in [(">=", "<"), (">", "≤")] {
        let grammar = FOLD_LINES.replace("OUTSIDE", outside);
        for (cmp, relation) in [("<", "<"), ("<=", "≤")] {
            for (collect, member) in [(">=", "≤"), (">", "<")] {
                let expected = grammar.replace("FOOT", cmp).replace("COLLECT", collect);
                if tree.primitives(source, &expected).is_ok() {
                    return definitions(
                        tree,
                        MODEL,
                        "PageGrid",
                        &FOLD_POSITION
                            .replace("INSIDE", inside)
                            .replace("FOOT", relation)
                            .replace("MEMBER", member),
                    );
                }
            }
        }
    }
    Err(Error::Unsupported("text before a spanning heading"))
}

const FOLD_LINES: &str = r#"
impl PagePlan {
    pub fn with_spanning_heading(
        mut self,
        index: usize,
        heading: SpanningHeading,
    ) -> Result<Self, InputError> {
        if heading.measure(self.grid).is_none() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a spanning heading must fit the page",
            ));
        }
        self = self.with_heading(index, heading.heading())?;
        self.spans.insert(index, heading);
        Ok(self)
    }

    pub(crate) fn spanning(&self, index: usize) -> Option<SpanningHeading> {
        self.spans.get(&index).copied()
    }

    pub(crate) fn spanning_measure(
        &self,
        heading: SpanningHeading,
    ) -> Option<crate::axis::InlineExtent> {
        heading.measure(self.grid)
    }

    pub(crate) fn has_spans(&self) -> bool {
        !self.spans.is_empty()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BodyFold {
    first: PageSlot,
    through: usize,
    pub(crate) count: usize,
    rows: usize,
}

impl BodyFold {
    pub(crate) fn heading(self) -> Option<PageSlot> {
        let Ok(rows) = i32::try_from(self.rows) else {
            return None;
        };
        Some(PageSlot {
            used: self.first.used.checked_add(rows)?,
            ..self.first
        })
    }

    pub(crate) const fn precedes(self, slot: PageSlot) -> bool {
        self.through <= slot.ordinal
    }

    pub(crate) fn line(self, index: usize) -> Option<PageSlot> {
        if index OUTSIDE self.count {
            return None;
        }
        let ordinal = self
            .first
            .ordinal
            .checked_add(index.checked_div(self.rows)?)?;
        let Ok(offset) = i32::try_from(index.checked_rem(self.rows)?) else {
            return None;
        };
        Some(PageSlot {
            ordinal,
            used: self.first.used.checked_add(offset)?,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SpanColumns {
    movable: Vec<(usize, usize)>,
    fixed: Option<PageSlot>,
    reserved: Vec<(usize, usize, i32)>,
}

impl SpanColumns {
    pub(crate) fn start(&self, mut at: PageSlot) -> PageSlot {
        for &(first, end, used) in &self.reserved {
            if (first..end).contains(&at.ordinal) {
                at.used = at.used.max(used);
            }
        }
        at
    }

    fn edge_distance(&self, column: usize) -> Option<core::num::NonZeroUsize> {
        self.reserved
            .iter()
            .flat_map(|&(first, end, _)| [first, end])
            .filter_map(|edge| core::num::NonZeroUsize::new(edge.checked_sub(column)?))
            .min()
    }

    pub(crate) fn ordinary_heading(
        &self,
        plan: &PagePlan,
        head: (super::BlockHeading, WritingMode),
        (start, depths): (PageSlot, &[crate::axis::BlockExtent]),
    ) -> Option<(super::LineSpace, Vec<super::PagePosition>)> {
        let placed = plan.heading_space(head, start, depths)?;
        let mut first = self.start(placed.0.at);
        if first == placed.0.at {
            return Some(placed);
        }
        let (heading, _) = head;
        while first.used > 0_i32
            && (heading.start() != HeadingStart::Auto
                || heading.line_span() >= plan.grid.lines_per_column().checked_sub(first.used)?)
        {
            let distance = self.edge_distance(first.ordinal)?;
            first = self.start(PageSlot {
                ordinal: first.ordinal.checked_add(distance.get())?,
                used: 0,
            });
        }
        plan.heading_space(head, first, depths)
    }

    pub(crate) fn suffix(
        &self,
        plan: &PagePlan,
        at: PageSlot,
        first: i32,
    ) -> Option<(i32, PageSlot)> {
        let floor = self.start(at.next()?).used;
        let after = at.shifted(first, floor)?;
        (after.used <= plan.grid.lines_per_column()).then_some((floor, after))
    }

    pub(crate) fn next_fit(
        &self,
        at: PageSlot,
        fits: impl Fn(PageSlot) -> bool,
    ) -> Option<PageSlot> {
        let mut next = self.start(at.next()?);
        while !fits(next) {
            let distance = self.edge_distance(next.ordinal)?;
            next = self.start(PageSlot {
                ordinal: next.ordinal.checked_add(distance.get())?,
                used: 0,
            });
        }
        Some(next)
    }

    pub(super) fn placement_attempts(&self, rows: usize) -> Option<usize> {
        let edges = self.reserved.len().checked_mul(2)?;
        rows.checked_add(1)?.checked_add(edges)
    }

    pub(super) fn carry(
        &self,
        plan: &PagePlan,
        at: PageSlot,
        remaining: Option<crate::axis::BlockExtent>,
    ) -> Option<(PageSlot, u128)> {
        let cost = plan.break_cost(at, 0, remaining)?;
        let mut next = at.next()?;
        if remaining.is_none() && at.used > 0_i32 && self.start(PageSlot { used: 0, ..at }) == at {
            let distance = self.edge_distance(at.ordinal)?;
            next.ordinal = at.ordinal.checked_add(distance.get())?;
        }
        let Ok(count) = u128::try_from(next.ordinal.checked_sub(at.ordinal)?) else {
            return None;
        };
        Some((self.start(next), cost.checked_mul(count)?))
    }

    fn page(&mut self, plan: &PagePlan, at: PageSlot) -> Option<()> {
        let Ok(columns) = usize::try_from(plan.grid.columns()) else {
            return None;
        };
        let page = at.ordinal.checked_sub(at.ordinal.checked_rem(columns)?)?;
        if self
            .movable
            .first()
            .is_some_and(|&(column, _)| column < page)
        {
            self.movable.clear();
        }
        self.reserved.retain(|&(_, end, _)| end > page);
        self.fixed = self.fixed.filter(|p| p.ordinal >= page);
        Some(())
    }

    fn window(
        grid: super::PageGrid,
        span: SpanningHeading,
        at: PageSlot,
    ) -> Option<(usize, usize)> {
        let Ok(columns) = usize::try_from(grid.columns()) else {
            return None;
        };
        let local = at.ordinal.checked_rem(columns)?;
        let page = at.ordinal.checked_sub(local)?;
        let last = grid.columns().checked_sub(span.columns())?;
        let Ok(column) = i32::try_from(local) else {
            return None;
        };
        let line = at.used.min(grid.lines_per_column().checked_sub(1)?);
        let first = span.first_column(grid, column, line)?;
        let Ok(lower) = usize::try_from(first) else {
            return None;
        };
        let Ok(upper) = usize::try_from(span.requested_column().unwrap_or(last)) else {
            return None;
        };
        Some((page.checked_add(lower)?, page.checked_add(upper)?))
    }

    fn remember(
        &mut self,
        grid: super::PageGrid,
        span: SpanningHeading,
        at: PageSlot,
    ) -> Option<()> {
        let (first, last) = Self::window(grid, span, at)?;
        let ordinal = at.ordinal;
        self.movable.retain(|&(column, _)| column >= first);
        if ordinal < first {
            return Some(());
        }
        let key = ordinal.min(last);
        if let Some((_, count)) = self.movable.last_mut().filter(|entry| entry.0 == key) {
            *count = count.checked_add(1)?;
        } else {
            self.movable.push((key, 1));
        }
        Some(())
    }

    pub(crate) fn record(
        &mut self,
        (plan, index): (&PagePlan, usize),
        slots: (PageSlot, PageSlot),
        unobstructed: bool,
    ) -> Option<()> {
        if !plan.has_spans() {
            return Some(());
        }
        let (at, after) = slots;
        self.page(plan, after)?;
        let Some((_, &span)) = plan.spans.range(index..).next() else {
            self.movable.clear();
            self.fixed = None;
            return Some(());
        };
        if unobstructed
            && plan.bands.is_empty()
            && after.ordinal == at.ordinal
            && at.used.checked_add(1) == Some(after.used)
        {
            self.remember(plan.grid, span, after)?;
        } else {
            self.movable.clear();
            self.fixed = Some(after);
        }
        Some(())
    }

    pub(crate) fn reserve(
        &mut self,
        plan: &PagePlan,
        fold: BodyFold,
        after: PageSlot,
    ) -> Option<()> {
        self.page(plan, after)?;
        self.movable.clear();
        self.fixed = Some(after);
        self.reserved
            .push((after.ordinal, fold.through, after.used));
        Some(())
    }

    fn over(
        &self,
        heading: SpanningHeading,
        first: usize,
        (lines, booked): (i32, Option<PageSlot>),
    ) -> Option<BodyFold> {
        let Ok(columns) = usize::try_from(heading.columns()) else {
            return None;
        };
        let through = first.checked_add(columns)?;
        let mut first_slot = PageSlot {
            ordinal: first,
            used: 0,
        };
        if let Some(fixed) = self.fixed {
            if fixed.ordinal > first {
                return None;
            }
            if fixed.ordinal == first {
                first_slot.used = fixed.used;
            }
        }
        if let Some(slot) = booked.filter(|entry| (first..through).contains(&entry.ordinal)) {
            first_slot.used = first_slot.used.max(slot.used);
        }
        for &(start, end, used) in &self.reserved {
            if start < through && first < end {
                first_slot.used = first_slot.used.max(used);
            }
        }
        let count = self
            .movable
            .iter()
            .filter(|&&(col, _)| col COLLECT first)
            .try_fold(0_usize, |total, (_, amount)| total.checked_add(*amount))?;
        let fold = BodyFold {
            first: first_slot,
            through,
            count,
            rows: count.div_ceil(columns),
        };
        let bottom = fold
            .heading()?
            .used
            .checked_add(heading.heading().line_span())?;
        (bottom FOOT lines).then_some(fold)
    }

    pub(crate) fn turn(
        &self,
        plan: &PagePlan,
        head: (SpanningHeading, WritingMode),
        (at, booked): (PageSlot, Option<PageSlot>),
    ) -> Option<BodyFold> {
        let (heading, mode) = head;
        let grid = plan.grid;
        let Ok(columns) = usize::try_from(grid.columns()) else {
            return None;
        };
        let policy = heading.heading().start();
        let cursor = PageCursor::resume(grid, mode, at)
            .heading_start(policy)?
            .slot();
        let column = cursor.ordinal.checked_rem(columns)?;
        let page = cursor.ordinal.checked_sub(column)?;
        let page_end = page.checked_add(columns)?;
        let Ok(local) = i32::try_from(column) else {
            return None;
        };
        let Ok(preferred) = usize::try_from(heading.first_column(grid, local, cursor.used)?) else {
            return None;
        };
        let initial = page.checked_add(preferred)?;
        let explicit = heading.requested_column().is_some();
        let first = if !explicit && policy == HeadingStart::Column {
            cursor.ordinal
        } else {
            initial
        };
        let available = |start| {
            let fold = self.over(heading, start, (grid.lines_per_column(), booked))?;
            (policy == HeadingStart::Auto
                || fold.heading()?.used == 0_i32 && start >= cursor.ordinal)
                .then_some(fold)
        };
        let options = [
            Some(first),
            first.checked_add(1),
            cursor.ordinal.checked_add(1),
        ];
        for start in options.into_iter().flatten() {
            if explicit && start != initial {
                continue;
            }
            if let Some(fold) = available(start).filter(|fold| fold.through <= page_end) {
                return Some(fold);
            }
        }
        let Ok(offset) = usize::try_from(heading.requested_column().unwrap_or(0_i32)) else {
            return None;
        };
        let stride = if matches!(policy, HeadingStart::Recto | HeadingStart::Verso) {
            columns.checked_mul(2)?
        } else {
            columns
        };
        let next = page.checked_add(stride)?;
        let candidate = next.checked_add(offset)?;
        available(candidate).or_else(|| available(candidate.checked_add(stride)?))
    }
}
"#;

const FOLD_POSITION: &str = r"def foldLine (first base total columns index : Nat) : Option (Nat × Nat) :=
  let rows := alignPage total columns
  if index INSIDE total then some (first + index / rows, base + index % rows) else none

def headingFoot (base total columns slots lines : Nat) : Bool :=
  decide (base + alignPage total columns + slots FOOT lines)

def futureStart (lines last col used : Nat) : Nat :=
  min (if used < lines - used then col - 1 else col) last

def keepColumn (first last start column : Nat) : Bool :=
  decide (first ≤ column) && decide (start MEMBER min column last)

def reservedRow (column : Nat) : List (Nat × Nat × Nat) → Nat
  | [] => 0
  | (start,stop,height) :: rest =>
    if start ≤ column ∧ column < stop then max height (reservedRow column rest)
    else reservedRow column rest

def columnRun (column boundary : Nat) : List (Nat × Nat × Nat) → Nat
  | [] => boundary
  | (start,stop,_) :: rest =>
    min (if column < start then start else boundary)
      (min (if column < stop then stop else boundary) (columnRun column boundary rest))

def carriedNote (em gap free column depth : Nat) (walls : List (Nat × Nat × Nat)) : Option Nat :=
  admitNote true free (span em (reservedRow column walls) gap) gap depth

def firstOpening (column boundary last : Nat) (walls : List (Nat × Nat × Nat)) : Nat :=
  if _h : column < boundary ∧ last < reservedRow column walls then
    firstOpening (columnRun column boundary walls) boundary last walls
  else column

def headingLimit (lines slots : Nat) (automatic : Bool) : Nat :=
  if automatic then lines - slots - 1 else 0

def headingColumn (column boundary lines slots : Nat) (automatic : Bool)
    (walls : List (Nat × Nat × Nat)) : Nat :=
  firstOpening column boundary (headingLimit lines slots automatic) walls

def pictureFloor (base first stop column depth : Nat) : Nat :=
  if first ≤ column ∧ column < stop then max base depth else base

def beyondHeading (stop column : Nat) : Bool :=
  decide (stop ≤ column)

def retryPage (page : Nat) (paired : Bool) : Nat :=
  page + (if paired then 2 else 1)";

fn spanning_column(tree: &Tree) -> Result<(), Error> {
    let source = required(tree, "crates/jlreq-core/src/region/grid/spanning.rs")?;
    for (comparison, relation) in [("<", "<"), ("<=", "≤")] {
        if tree
            .primitives(source, &SPANNING.replace("MIDPOINT", comparison))
            .is_ok()
        {
            return definitions(
                tree,
                MODEL,
                "PageGrid",
                &FIRST_COLUMN.replace("MIDPOINT", relation),
            );
        }
    }
    Err(Error::Unsupported("spanning heading column"))
}

const SPANNING: &str = r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpanningHeading {
    block: BlockHeading,
    columns: i32,
    requested: Option<i32>,
}

impl SpanningHeading {
    pub const fn new(block: BlockHeading, columns: i32) -> Result<Self, InputError> {
        if columns < 2_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a spanning heading needs at least two columns",
            ));
        }
        Ok(Self {
            block,
            columns,
            requested: None,
        })
    }

    pub const fn with_first_column(mut self, column: i32) -> Result<Self, InputError> {
        if column < 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a column index must be nonnegative",
            ));
        }
        self.requested = Some(column);
        Ok(self)
    }

    #[must_use]
    pub const fn heading(self) -> BlockHeading {
        self.block
    }

    #[must_use]
    pub const fn columns(self) -> i32 {
        self.columns
    }

    #[must_use]
    pub const fn requested_column(self) -> Option<i32> {
        self.requested
    }

    fn last_start(self, grid: PageGrid) -> Option<i32> {
        let last = grid.columns().checked_sub(self.columns)?;
        (self.requested.unwrap_or(0) <= last).then_some(last)
    }

    #[must_use]
    pub fn measure(self, grid: PageGrid) -> Option<InlineExtent> {
        self.last_start(grid)?;
        grid.line_extent()
            .grid_span(self.columns, grid.column_gap())
    }

    #[must_use]
    pub fn first_column(self, grid: PageGrid, column: i32, line: i32) -> Option<i32> {
        if !(0_i32..grid.columns()).contains(&column) || !(0_i32..grid.lines_per_column()).contains(&line) {
            return None;
        }
        let last = self.last_start(grid)?;
        let earlier = column > 0_i32 && line MIDPOINT grid.lines_per_column().checked_sub(line)?;
        let start = column.checked_sub(i32::from(earlier))?;
        Some(self.requested.unwrap_or_else(|| start.min(last)))
    }
}
"#;

const FIRST_COLUMN: &str = r"def spanColumn (columns lines width column line : Nat) (requested : Option Nat) : Option Nat :=
  if column < columns ∧ line < lines ∧ 2 ≤ width ∧ requested.getD 0 + width ≤ columns then
    let preferred := if 0 < column ∧ line MIDPOINT lines - line then column - 1 else column
    some (requested.getD (min preferred (columns - width)))
  else none";

fn label_axes(tree: &Tree) -> Result<(&'static str, &'static str), Error> {
    tree.primitives(required(tree, FACADE)?, LABEL_ENTRY)?;
    tree.primitives(
        required(tree, "crates/jlreq/src/engine/preparation.rs")?,
        LABEL_LIMIT,
    )?;
    tree.primitives(required(tree, "crates/jlreq/src/replay.rs")?, SAVED_LABELS)?;
    tree.primitives(required(tree, "crates/jlreq/src/pages.rs")?, LABEL_CONFIG)?;
    let source = required(tree, "crates/jlreq/src/engine/layout/labels.rs")?;
    let axes = [("height", "2"), ("width", "1")];
    for (fore, vertical) in axes {
        for (flat, horizontal) in axes {
            let body = PRINT_LABELS
                .replace("FORE_LENGTH", fore)
                .replace("FLAT_LENGTH", flat);
            if tree.primitives(source, &body).is_ok() {
                return Ok((vertical, horizontal));
            }
        }
    }
    Err(Error::Unsupported("label printing"))
}

fn picture_method(tree: &Tree) -> Result<&'static str, Error> {
    tree.primitives(required(tree, FACADE)?, REGISTER)?;
    tree.primitives(
        required(tree, "crates/jlreq/src/engine/preparation.rs")?,
        PAGE_ERROR,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq/src/replay.rs")?,
        SAVED_PICTURES,
    )?;
    let images = required(tree, "crates/jlreq/src/document/illustrations.rs")?;
    for (test, relation) in [
        (
            "matches!(image.0.item.flow, PictureFlow::Wrap { .. })",
            "==",
        ),
        (
            "!matches!(image.0.item.flow, PictureFlow::Wrap { .. })",
            "!=",
        ),
    ] {
        if tree
            .primitives(images, &IMAGES.replace("WRAP_KIND", test))
            .is_ok()
        {
            return Ok(relation);
        }
    }
    Err(Error::Unsupported("picture registrations"))
}

fn inline_terms(tree: &Tree) -> Result<(&'static str, &'static str), Error> {
    let source = required(
        tree,
        "crates/jlreq-core/src/region/page_plan/inline_heading.rs",
    )?;

    for last in ["20", "21"] {
        let grammar = INLINE_LINES.replace("CUT_LAST", last);
        for (cmp, term) in [("<", "<"), ("<=", "≤")] {
            if tree
                .primitives(source, &grammar.replace("SPACE_FOR_BODY", cmp))
                .is_ok()
            {
                return Ok((term, last));
            }
        }
    }
    Err(Error::Unsupported("inline heading widths and line counts"))
}

fn page_coordinates(tree: &Tree, edge: &str) -> Result<(), Error> {
    let (clearance, last) = inline_terms(tree)?;
    let kind = picture_method(tree)?;
    let (fore, flat) = label_axes(tree)?;
    let engine = required(tree, ENGINE)?;
    tree.primitives(engine, super::wire::CHECKED_DOCUMENT)?;
    let parity = if tree
        .primitives(engine, &PAGE_DISPATCH.replace("EVEN_PAGE", "0"))
        .is_ok()
    {
        "0"
    } else {
        tree.primitives(engine, &PAGE_DISPATCH.replace("EVEN_PAGE", "1"))?;
        "1"
    };
    let labels = required(tree, MARGINS)?;
    let test = if tree
        .primitives(labels, &LABELS.replace("GAP_TEST", ">"))
        .is_ok()
    {
        "<"
    } else {
        tree.primitives(labels, &LABELS.replace("GAP_TEST", ">="))?;
        "≤"
    };
    let axis = required(tree, AXIS)?;
    for decrement in ["0", "1"] {
        if tree
            .primitives(axis, &EXTENT.replace("SUBTRACT", decrement))
            .is_ok()
        {
            let projected = TERMS
                .replace("SUBTRACT", decrement)
                .replace("EDGE", edge)
                .replace("BODY_TEST", clearance)
                .replace("CUT_LAST", last)
                .replace("SAME_KIND", kind)
                .replace("GAP_TEST", test)
                .replace("EVEN_PAGE", parity)
                .replace("FORE_DIMENSION", fore)
                .replace("FLAT_DIMENSION", flat);
            return definitions(tree, MODEL, "PageGrid", &projected);
        }
    }
    Err(Error::Unsupported("checked cell or gap count"))
}

const TERMS: &str = "def span (body count gap : Nat) : Nat :=
  body * count + gap * (count - SUBTRACT)

def checkedSpan (body count gap limit : Nat) : Option Nat :=
  if body * count ≤ limit then
    if gap * (count - SUBTRACT) ≤ limit then
      if body * count + gap * (count - SUBTRACT) ≤ limit then
        some (body * count + gap * (count - SUBTRACT))
      else none
    else none
  else none

def dimensions (vertical : Bool) (em chars lines columns lineGap columnGap : Nat) :
    Nat × Nat :=
  let inline := span (span em chars 0) columns columnGap
  let block := span em lines lineGap
  if vertical then (block, inline) else (inline, block)

def cellStart (body index gap : Nat) : Nat :=
  span body (index + 1) gap - body

def lineOrigin (vertical : Bool) (em width lines columns leading gutter column line : Nat) :
    Option (Nat × Nat) :=
  if column < columns ∧ line < lines then
    let columnStart := cellStart width column gutter
    if vertical then some (cellStart em (lines - 1 - line) leading, columnStart)
    else some (columnStart, cellStart em line leading)
  else none

def columnAddress (columns ordinal : Nat) : Nat × Nat :=
  (ordinal / columns + 1, ordinal % columns)

def pairInset (narrow : Bool) (edge folio em : Nat) : Nat :=
  edge + folio + (em + if narrow then (em + 1) / 2 else em)

def foreEdge (height em head folio : Nat) : Option (Nat × Nat) :=
  if 4 * em + head + folio + 5 * em ≤ height then some (4 * em, height - 5 * em - folio)
  else none

def leafCopy (odd even : Option Nat) (number : Bool) (page : Nat) (printed : Bool) :
    Option Nat × Option Nat :=
  if printed then (if page % 2 = EVEN_PAGE then even else odd, if number then some page else none)
  else (none, none)

def bookLabels (odd even : Option Nat) (number : Bool) (first : Nat) (leaves : List Bool) :
    List (Option Nat × Option Nat) :=
  match leaves with
  | [] => []
  | occupied :: rest => leafCopy odd even number first occupied ::
      bookLabels odd even number (first + 1) rest

def labelExceptions (odd even : Option Nat) (number : Bool)
    (hideHead hideNumber foot : List Nat) (page : Nat) (printed : Bool) :
    Option Nat × Option (Nat × Bool) :=
  let labels := leafCopy odd even number page printed
  (if page ∈ hideHead then none else labels.1,
   if page ∈ hideNumber then none else labels.2.map (fun n => (n, decide (page ∈ foot))))

def selectedLeaves (odd even : Option Nat) (number : Bool)
    (hideHead hideNumber foot : List Nat) (first : Nat) (leaves : List Bool) :
    List (Option Nat × Option (Nat × Bool)) :=
  match leaves with
  | [] => []
  | occupied :: rest =>
    labelExceptions odd even number hideHead hideNumber foot first occupied ::
    selectedLeaves odd even number hideHead hideNumber foot (first + 1) rest

def labelFrame (fore : Bool) (page : Nat × Nat) : Bool × Nat :=
  (fore, if fore then page.FORE_DIMENSION else page.FLAT_DIMENSION)

def numberOverlap (first stop top bottom along across span depth : Int) : Bool :=
  decide (across < bottom ∧ top < across + depth ∧ along < stop ∧ first < along + span)

def numberAdjacent (leading : Bool) (limit first stop along across span depth : Int) : Bool :=
  decide ((if leading then across ≤ 0 ∧ 0 < across + depth
           else across < limit ∧ limit ≤ across + depth) ∧
    along < stop ∧ first < along + span)

def marginGap (vertical : Bool) (em : Nat) (specified : Option Nat) : Option Nat :=
  match specified with
  | none => some (if vertical then em else em + (em + 1) / 2)
  | some gap => if em GAP_TEST gap ∨ (vertical = true ∧ em = gap) then some gap else none

def marginOrigin (left top : Bool) (width height inset gap advance depth : Nat) : Int × Int :=
  (if left then inset else (width : Int) - inset - advance,
   if top then -(gap : Int) - depth else (height : Int) + gap)

def spreadSide (vertical : Bool) (page : Nat) : Nat × Bool :=
  (page / 2, if vertical then decide (page % 2 = 1) else decide (page % 2 = 0))

def cutSlots (compact : Bool) (rows remaining : Nat) : Nat :=
  if rows = 1 ∨ (compact = true ∧ rows = 2 ∧ remaining = 2) then 2 else 3

def cutRows (count : Nat) : Nat :=
  if count ≤ 6 then 1 else if count ≤ CUT_LAST then 2 else 3

def cutMeasure (em title : Nat) : Nat :=
  span em (coveringLines ((em + 1) / 2 + title + em) em 0) 0

def runInLine (lines slot em depth advance measure : Nat) (gap : Option Nat) :
    Option (Nat × Nat × Nat × Nat) :=
  let reserved := advance + gap.getD em
  if slot < lines ∧ depth ≤ em ∧ reserved BODY_TEST measure ∧ reserved < 2 ^ 31 then
    some (slot, (em - depth) - ((em - depth + 1) / 2), reserved, measure - reserved)
  else none

def headingFits (vertical moveEven : Bool) (columns ordinal lines slot reserved : Nat) : Bool :=
  let remaining := lines - slot
  if reserved != remaining then decide (reserved < remaining)
  else !moveEven && columns == 1 && vertical && ordinal % 2 == 1

def headingLeading (room gap first : Nat) : List Nat → Option Nat
  | [] =>
    if first = 0 ∨ room < first then none
    else some ((room - first) - ((room - first + 1) / 2))
  | item :: rest =>
    if first = 0 ∨ room < first + gap then none
    else headingLeading (room - first - gap) gap item rest

def alignPage (ordinal columns : Nat) : Nat :=
  (ordinal + columns - 1) / columns

def pageStart (first : Nat) (recto : Option Bool) : Nat :=
  match recto with
  | none => first
  | some oddPage =>
    if (oddPage && first % 2 == 1) || (!oddPage && first % 2 == 0) then first + 1 else first

def closingHeight (total columns reserved : Nat) : Nat :=
  max (alignPage total columns) (reserved + 1)

def endnoteFirst (span body cell : Nat) : Nat :=
  let target := span - body - body
  if target < cell then cell else
  let spare := target % cell
  let lower := target - spare
  if spare > cell - spare ∧ lower + cell ≤ span then lower + cell else lower

def endnoteLine (span first cell : Nat) (later single : Bool) : Option (Nat × Nat) :=
  let extra := if later then (if single then cell else cell + cell) else 0
  if cell = 0 ∨ span < first ∨ first ≤ extra then none
  else some (first - extra, span - (first - extra))

def endnoteSlack (last : Bool) (total em gap : Nat) : Nat × Nat :=
  let free := span em (coveringLines total em gap) gap - total
  if last then (free, 0) else (0, free)

def sideBand (free used gap : Nat) (pending fresh : List Nat) : List Nat × List Nat :=
  let ds := pending ++ fresh
  let n := reserveNotes true free used gap ds
  (ds.take n, ds.drop n)

def sideEdge (depth : Nat) (later : List Nat) : Nat × Nat :=
  let x := bandCost false later
  (x, x + depth + (depth + 1) / 2 + 1)

def sideColumn (limit cols mark : Nat) : Option Nat :=
  let page := mark / cols
  let dest := (page + page % 2) * cols + (cols - 1)
  if 0 < cols ∧ dest ≤ limit then some dest else none

def noteMeasure (available cell : Nat) : Option (Nat × Nat) :=
  if cell = 0 ∨ available < cell then none
  else some (available - available % cell, available % cell)

def noteCost (first : Bool) (depth : Nat) : Nat :=
  depth + (depth + 1) / 2 + if first then 2 else 0

def noteRoom (first : Bool) (free depth : Nat) : Option Nat :=
  let gap := (depth + 1) / 2
  if free < depth then none
  else if free - depth < gap then none
  else if first && free - depth - gap < 2 then none
  else some (free - depth - gap - if first then 2 else 0)

def notePrefix (first : Bool) (room : Nat) : List Nat → Nat
  | [] => 0
  | d :: ds =>
    match noteRoom first room d with
    | none => 0
    | some rest => notePrefix false rest ds + 1

def bandCost (first : Bool) : List Nat → Nat
  | [] => 0
  | d :: ds => noteCost first d + bandCost false ds

def weightedProduct (extent weight : Nat) : Option Nat :=
  if extent * weight ≤ 4611686018427387903 then some (extent * weight) else none

def keepsIllustration (depth room inside outside : Nat) : Bool :=
  if depth ≤ room then true
  else decide (room * outside ≥ (depth - room) * inside)

def coveringLines (depth em gap : Nat) : Nat :=
  (depth + gap - 1) / (em + gap) + 1

def tableHeader (present first every vertical : Bool) (page : Nat) : Bool :=
  present && (first || every || !vertical || decide (page % 2 = 0))

def dataPrefix (room : Nat) : List Nat → Nat
  | [] => 0
  | row :: rest =>
    if row > room then 0 else dataPrefix (room - row) rest + 1

def tableCount (room : Nat) (caption header rows : List Nat) : Nat :=
  if caption.sum > room then 0
  else if header.sum > room - caption.sum then 0
  else dataPrefix (room - caption.sum - header.sum) rows

def afterTable (start room : Nat) (caption header rows : List Nat) : Option Nat :=
  let count := tableCount room caption header rows
  if count = 0 then none else some (start + count)

def bodyLimit (free gap : Nat) (notes : Bool) : Int :=
  if notes then (free : Int) - gap else free

def admitNote (first : Bool) (free used gap depth : Nat) : Option Nat :=
  match noteRoom first free depth with
  | none => none
  | some rest =>
    if (used : Int) ≤ bodyLimit rest gap (decide (used > 0)) then some rest else none

def reserveNotes (first : Bool) (free used gap : Nat) : List Nat → Nat
  | [] => 0
  | d :: ds =>
    match admitNote first free used gap d with
    | none => 0
    | some rest => reserveNotes false rest used gap ds + 1

def pictureStream (wrapped : Bool) (images : List (Nat × Bool)) : List Nat :=
  (images.filter (fun image => image.2 SAME_KIND wrapped)).map Prod.fst

def pictureRoom (edge em gap limit slot : Nat) : Nat :=
  if slot < limit then edge - cellStart em slot gap else 0

def displacedSlot (column first slot : Nat) : Nat × Nat :=
  (column + 1, slot - first)

def shiftedSlot (column first floor slot : Nat) : Nat × Nat :=
  (column + 1, floor + (slot - first))

def movableOrigin (edge depth : Nat) (origins : List Nat) : Option Nat :=
  origins.find? (fun start => decide (start + depth ≤ edge))

def wrapMeasure (width figure gap cell least : Nat) : Option (Nat × Nat) :=
  let room := width - figure - gap
  let text := room - room % cell
  if cell = 0 ∨ least = 0 ∨ text < least * cell ∨ 4 * text ≤ width then none
  else some (text, width - figure - text)

def releases (first after anchor : Nat) : Bool :=
  decide (¬ anchor < first ∧ anchor < after)

def overlapsBand (first after used stop : Nat) : Bool :=
  decide (first < stop ∧ used < after)

def atReference (paragraph first after source byte : Nat) : Bool :=
  decide (¬ (source < paragraph ∨ (source = paragraph ∧ byte < first)) ∧
    (source < paragraph ∨ (source = paragraph ∧ byte < after)))

def scaledMetric (value width depth : Int) : Int :=
  let q := (value * width).tdiv depth
  if -2147483648 ≤ q ∧ q ≤ 2147483647 then q
  else if q < 0 then -2147483648 else 2147483647

def bySource (rows : List (Nat × Nat)) : List (Nat × Nat) :=
  rows.mergeSort (fun a b => decide (a.1 ≤ b.1))

def onPage (vertical : Bool) (em : Int) (slot origin point : Int × Int) : Int × Int :=
  if vertical then (point.1 + (slot.1 EDGE em - origin.1), point.2 + slot.2)
  else (point.1 + slot.1, point.2 + (slot.2 - origin.2))

def markedSlot (vertical : Bool) (before : Nat) (slot : Int × Int) : Int × Int :=
  if vertical then (slot.1 + before, slot.2) else (slot.1, slot.2 - before)";

const METRIC: &str = r"
/// Scale a shaping metric by the ratio of the two ems and clamp only the quotient.
pub(crate) fn scaled_metric(
    value: i32,
    inline: jlreq_core::InlineExtent,
    block: jlreq_core::BlockExtent,
) -> i32 {
    clamp_metric(metric_quotient(metric_product(value, inline), block))
}

/// The product of two signed 32-bit values fits a signed 64-bit integer.
fn metric_product(value: i32, inline: jlreq_core::InlineExtent) -> i64 {
    i64::from(value)
        .checked_mul(i64::from(raw_inline_extent(inline)))
        .unwrap_or_default()
}

/// The positive block em prevents both exceptional divisions.
fn metric_quotient(product: i64, block: jlreq_core::BlockExtent) -> i64 {
    product
        .checked_div(i64::from(raw_block_extent(block)))
        .unwrap_or_default()
}

/// Keep the near edge of the signed 26.6 range on overflow.
fn clamp_metric(scaled: i64) -> i32 {
    match i32::try_from(scaled) {
        Ok(metric) => metric,
        Err(_) if scaled.is_negative() => i32::MIN,
        Err(_) => i32::MAX,
    }
}
";

const SCALE: &str = r"
impl InlineCondensation {
    fn new(inline: InlineExtent, block: BlockExtent) -> Option<Self> {
        let inline_units = crate::units::raw_inline_extent(inline);
        let block_units = crate::units::raw_block_extent(block);
        (inline_units != block_units && block.is_positive()).then_some(Self { inline, block })
    }

    fn metric(self, value: i32) -> i32 {
        crate::units::scaled_metric(value, self.inline, self.block)
    }
}
";

const IMAGES: &str = r"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PictureFlow {
    Wrap {
        side: IllustrationSide,
        clearance: Option<(jlreq_core::InlineExtent, i32)>,
    },
    Relative {
        inside: i32,
        outside: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Illustration {
    pub(crate) size: jlreq_core::Size,
    pub(crate) flow: PictureFlow,
}

impl Illustration {
    pub fn try_new(inline: f32, block: f32) -> Result<Self, LayoutError> {
        Self::from_dimensions(
            positive(inline, OptionKind::IllustrationInline)?,
            positive(block, OptionKind::IllustrationBlock)?,
        )
    }

    pub(crate) fn from_dimensions(
        inline: Positive26_6,
        block: Positive26_6,
    ) -> Result<Self, LayoutError> {
        let size = jlreq_core::Size::new(inline.inline_extent(), block.block_extent())?;
        Ok(Self {
            size,
            flow: PictureFlow::Wrap {
                side: IllustrationSide::InlineStart,
                clearance: None,
            },
        })
    }

    #[must_use]
    pub const fn relative(mut self) -> Self {
        self.flow = PictureFlow::Relative {
            inside: 2_i32,
            outside: 1_i32,
        };
        self
    }

    pub fn with_weight(mut self, inside: i32, outside: i32) -> Result<Self, LayoutError> {
        jlreq_core::Illustration::new(self.size).with_weight(inside, outside)?;
        self.flow = PictureFlow::Relative { inside, outside };
        Ok(self)
    }

    pub fn wrap_with(
        self,
        side: IllustrationSide,
        gap: f32,
        minimum_cells: i32,
    ) -> Result<Self, LayoutError> {
        let gap = non_negative(gap, OptionKind::IllustrationGap)?;
        self.wrapped(
            side,
            Some((crate::units::inline_extent(gap), minimum_cells)),
        )
    }

    pub(crate) fn wrapped(
        mut self,
        side: IllustrationSide,
        clearance: Option<(jlreq_core::InlineExtent, i32)>,
    ) -> Result<Self, LayoutError> {
        if let Some((gap, n)) = clearance {
            WrappedIllustration::new(jlreq_core::Illustration::new(self.size), side)
                .with_clearance(gap, n)?;
        }
        self.flow = PictureFlow::Wrap { side, clearance };
        Ok(self)
    }

    pub(crate) fn register(
        self,
        pages: PagePlan,
        index: usize,
        byte: usize,
    ) -> Result<PagePlan, LayoutError> {
        let image = jlreq_core::Illustration::new(self.size);
        Ok(match self.flow {
            PictureFlow::Wrap { side, clearance } => {
                let wrapped = WrappedIllustration::new(image, side);
                let placed = match clearance {
                    Some((gap, n)) => wrapped.with_clearance(gap, n)?,
                    None => wrapped,
                };
                pages.with_block_illustration(index, byte, placed)
            },
            PictureFlow::Relative { inside, outside } => {
                pages.with_relative_illustration(index, byte, image.with_weight(inside, outside)?)
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedIllustration {
    source: Anchored<Illustration>,
    reference: usize,
    pub(crate) position: PagePosition,
    placement: Option<IllustrationPosition>,
    bounds: Rect,
}

impl PlacedIllustration {
    pub(crate) fn collect(
        images: &[(Anchored<Illustration>, usize)],
        results: &[PageLayout],
        mode: WritingMode,
    ) -> Option<Vec<Self>> {
        let (wrapped, relative) = images
            .iter()
            .enumerate()
            .partition::<Vec<_>, _>(|(_, image)| {
                WRAP_KIND
            });
        let mut placed = vec![None; images.len()];
        for result in results {
            for image in result.illustrations() {
                let &(id, pic) = wrapped.get(image.index)?;
                *placed.get_mut(id)? = Some(Self::place(pic, image.item, mode, None));
            }
            for image in result.relative_illustrations() {
                let &(id, pic) = relative.get(image.index)?;
                *placed.get_mut(id)? = Some(Self::place(
                    pic,
                    image.item.position,
                    mode,
                    Some(image.item.rule),
                ));
            }
        }
        let mut ordered = placed.into_iter().collect::<Option<Vec<_>>>()?;
        ordered.sort_by_key(Self::reference);
        Some(ordered)
    }

    fn place(
        source: &(Anchored<Illustration>, usize),
        position: PagePosition,
        mode: WritingMode,
        placement: Option<IllustrationPosition>,
    ) -> Self {
        let (x, y) = position.origin().coordinates();
        let size = source.0.item.size;
        let inline = raw_inline_extent(size.inline());
        let block = raw_block_extent(size.block());
        let bounds = match mode {
            WritingMode::HorizontalTb => Rect::from_fixed(x, y, inline, block),
            WritingMode::VerticalRl => Rect::from_fixed(x, y, block, inline),
        };
        Self {
            source: source.0.clone(),
            reference: source.1,
            position,
            placement,
            bounds,
        }
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.source.id
    }
    #[must_use]
    pub const fn anchor(&self) -> &Anchor {
        &self.source.anchor
    }
    #[must_use]
    pub const fn reference(&self) -> usize {
        self.reference
    }
    #[must_use]
    pub const fn page(&self) -> usize {
        self.position.page()
    }
    #[must_use]
    pub const fn column(&self) -> i32 {
        self.position.column()
    }
    #[must_use]
    pub const fn placement(&self) -> Option<IllustrationPosition> {
        self.placement
    }
    #[must_use]
    pub const fn bounds(&self) -> Rect {
        self.bounds
    }
}
";

const REGISTER: &str = r#"
fn base_shaping_boundaries(document: &Document) -> Cow<'_, [usize]> {
    let mut boundaries: Cow<'_, [usize]> = Cow::Borrowed(&document.mandatory_breaks);
    for construct in &document.constructs {
        if let DocumentConstruct::Ruby {
            kind: crate::RubyKind::Mono | crate::RubyKind::Jukugo,
            base,
            runs,
            ..
        } = construct
            && !runs.is_empty()
        {
            let offsets = boundaries.to_mut();
            offsets.push(base.start);
            offsets.extend(runs.iter().map(|run| run.base().end));
        }
    }
    if let Cow::Owned(offsets) = &mut boundaries {
        offsets.sort_unstable();
        offsets.dedup();
    }
    boundaries
}

impl LayoutEngine {
    fn layout_pages(
        &mut self,
        state: &mut LayoutState<'_>,
        segments: &[super::preparation::ParagraphSegment],
        trace: &mut DocumentTrace,
    ) -> Result<(), LayoutError> {
        let options = state.options;
        let format = options.page_format.ok_or_else(incomplete_page)?;
        let mut measured = Vec::with_capacity(segments.len());
        let mut notes = Vec::new();
        let mut pending = Vec::new();
        let note_options = format
            .grid
            .parallel_area()
            .map(|area| footnotes::parallel::options(options, area))
            .transpose()?;
        let mut pages = jlreq_core::PagePlan::new(format.grid)
            .with_orphan(format.orphan().get())
            .with_widow(format.widow().get())
            .with_blank_lines();
        for (index, segment) in segments.iter().enumerate() {
            let block = state.document.block_at(segment.content.start);
            let parallel = block.and_then(crate::DocumentBlock::parallel_note);
            let style = footnotes::parallel::style(options, note_options.as_ref(), parallel)?;
            let mut plan = plan_paragraph(state.document, style, ParagraphSite { index, segment })?;
            if let Some(named) = block {
                pages = reserve_block(pages, measured.len(), named)?;
                plan.apply_block(state.document, named, format.grid)?;
            }
            plan.record(trace);
            let source = self.measure_paragraph(state, (plan, style), trace)?;
            if let Some(mark) = parallel {
                pending.push((mark, self.compose_fixed(source, state, trace)?));
            } else if let Some(mark) = block.and_then(crate::DocumentBlock::margin_note) {
                notes.push(self.compose_note((mark, source), state, trace)?);
            } else {
                measured.push(source);
            }
        }
        let pages = footnotes::reserve(pages, &measured, &notes, state.document)?;
        let pages = add_objects(pages, state.document, &measured)?;
        let inputs = measured
            .iter()
            .map(|m| (&m.paragraph, m.plan.policy(options)))
            .collect::<Vec<_>>();
        self.composer
            .set_limits(state.call.core_limits(options.limits)?);
        let results = self
            .composer
            .compose_page_sequence(&inputs, &pages)
            .map_err(|error| state.call.page_error(&error, options.limits))?;
        state
            .call
            .charge_core_operations(self.composer.search_transitions(), options.limits)?;
        state.illustrations = crate::PlacedIllustration::collect(
            &state.document.images,
            &results,
            options.writing_mode,
        )
        .ok_or_else(incomplete_page)?;
        let mut placed = footnotes::Rows::default();
        for (source, result) in pair_placements(measured, results)? {
            state.record_objects(&result)?;
            let start = source.plan.segment.content.start;
            let endnote = state
                .document
                .block_at(start)
                .and_then(crate::DocumentBlock::endnote)
                .map(|_| start);
            let rows = state.render(source, result.layout(), trace)?;
            placed.add((rows, endnote), &result, &mut notes)?;
        }
        placed.parallel(pending, state.document, format.grid)?;
        placed.finish(state, &mut notes, format.grid)?;
        state.check_objects()
    }

    fn measure_paragraph<'a>(
        &mut self,
        state: &mut LayoutState<'_>,
        (plan, options): (ParagraphPlan<'a>, &LayoutOptions),
        trace: &mut DocumentTrace,
    ) -> Result<MeasuredParagraph<'a>, LayoutError> {
        let document = state.document;
        let fonts = state.fonts;
        let paragraph_index = plan.index;
        let segment = plan.segment;
        let content = plan.content;
        let mut prepared = self.prepare_text(
            &PrepareRequest {
                source: content,
                paragraph_index,
                global_offset: segment.content.start,
                spans: &document.spans,
                inline_sizes: &[],
                mandatory_breaks: &state.shaping_boundaries,
                fonts,
                options,
                diagnostic_range: None,
            },
            &mut state.call,
            trace,
        )?;

        let warichu = warichu_ranges(document, &segment.content)?;
        for range in &warichu {
            prepared.reduce_to_half(range);
        }
        let shaped = prepared.to_core(content, plan.cell.square_size()?)?;
        let mut construct_paragraph = ConstructParagraph {
            context: LowerRequest {
                document,
                prepared: &prepared,
                fonts,
                options,
            },
            index: paragraph_index,
            range: &segment.content,
            next_construct: &mut state.next_construct,
        };
        let (constructs, attachments, construct_globals) =
            self.lower_constructs(&mut construct_paragraph, &mut state.call, trace)?;
        let paragraph = build_core_paragraph(
            (document, options),
            &plan,
            &prepared,
            CoreParagraphInput { shaped, constructs },
        )?;
        trace_breaks(trace, paragraph_index, &segment.content, paragraph.breaks());
        Ok(MeasuredParagraph {
            plan,
            prepared,
            warichu,
            paragraph,
            attachments,
            construct_globals,
        })
    }
}
impl LayoutState<'_> {
    fn check_objects(&self) -> Result<(), LayoutError> {
        let completed = self
            .tables
            .iter()
            .filter(|part| part.next().is_none())
            .count();
        if self.illustrations.len() != self.document.images.len()
            || completed != self.document.tables.len()
        {
            return Err(incomplete_page());
        }
        Ok(())
    }
    fn record_objects(&mut self, result: &jlreq_core::PageLayout) -> Result<(), LayoutError> {
        let mode = self.options.writing_mode;
        for fragment in result.tables() {
            let table = self
                .document
                .tables
                .get(fragment.index)
                .ok_or_else(incomplete_page)?;
            crate::TableFragment::record(&mut self.tables, table, &fragment.item, mode)
                .ok_or_else(incomplete_page)?;
        }
        Ok(())
    }
}
fn build_core_paragraph(
    (document, options): (&Document, &LayoutOptions),
    plan: &ParagraphPlan<'_>,
    prepared: &PreparedText,
    input: CoreParagraphInput,
) -> Result<jlreq_core::Paragraph, LayoutError> {
    let segment = plan.segment;
    let content = plan.content;
    let ParagraphPlan {
        overrides,
        line_extent,
        alignment,
        first_line_indent,
        widow,
        ..
    } = *plan;
    let CoreParagraphInput { shaped, constructs } = input;
    let breaks = collect_breaks(document, &segment.content, content, prepared)?;
    let explicit_stops = overrides
        .and_then(|style| style.tab_stops.as_deref())
        .unwrap_or(&options.tab_stops);
    let tabs = collect_tab_stops(content, options, line_extent, explicit_stops)?;
    let paragraph = jlreq_core::Paragraph::builder(shaped, line_extent)
        .breaks(breaks.explicit)
        .automatic_breaks(breaks.automatic)
        .constructs(constructs)
        .tab_stops(tabs)
        .alignment(alignment)
        .writing_mode(options.writing_mode)
        .first_line_indent(first_line_indent)
        .widow(widow)
        .build()?;

    Ok(paragraph)
}
impl ParagraphPlan<'_> {
    fn apply_block(
        &mut self,
        document: &Document,
        block: &crate::DocumentBlock,
        grid: jlreq_core::PageGrid,
    ) -> Result<(), LayoutError> {
        if block.heading().is_some()
            || block.inline_heading().is_some()
            || block.note_anchor().is_some()
        {
            self.use_initial_cell(document);
        }
        if block.margin_note().is_some() {
            footnotes::set_measure(self, grid)?;
        }
        Ok(())
    }

    fn use_initial_cell(&mut self, document: &Document) {
        let start = self.segment.content.start;
        let at = document
            .spans
            .partition_point(|(range, _)| range.end <= start);
        if let Some(size) = document
            .spans
            .get(at)
            .filter(|(range, _)| range.contains(&start))
            .and_then(|(_, style)| style.font_size)
        {
            self.cell = size;
        }
    }

}
fn reserve_block(
    pages: jlreq_core::PagePlan,
    index: usize,
    block: &crate::DocumentBlock,
) -> Result<jlreq_core::PagePlan, LayoutError> {
    if let Some(title) = block.spanning_heading() {
        return Ok(pages.with_spanning_heading(index, title)?);
    }
    if let Some(title) = block.heading() {
        return Ok(pages.with_heading(index, title)?);
    }
    if let Some(title) = block.inline_heading() {
        return Ok(pages.with_inline_heading(index, title)?);
    }
    if let Some(note) = block.endnote() {
        return Ok(pages.with_endnote(index, note.format)?);
    }
    Ok(pages)
}
fn add_objects(
    mut pages: jlreq_core::PagePlan,
    document: &Document,
    measured: &[MeasuredParagraph<'_>],
) -> Result<jlreq_core::PagePlan, LayoutError> {
    let locate = |anchor: &crate::Anchor, offset: usize| {
        let index = measured.partition_point(|m| m.plan.segment.content.end <= offset);
        let p = measured.get(index).ok_or_else(incomplete_page)?;
        let byte = anchor.offset();
        if p.paragraph
            .text()
            .clusters()
            .binary_search_by_key(&byte, |c| c.range().start)
            .is_err()
        {
            return Err(crate::document::invalid_anchor());
        }
        Ok((index, byte))
    };
    for (picture, offset) in &document.images {
        let (index, byte) = locate(&picture.anchor, *offset)?;
        pages = picture.item.register(pages, index, byte)?;
    }
    for (table, offset) in &document.tables {
        let (index, byte) = locate(&table.anchor, *offset)?;
        pages = pages.with_table(index, byte, table.item.core());
    }
    Ok(pages)
}

const fn incomplete_page() -> LayoutError {
    LayoutError::invalid_document(
        "document.incomplete-page",
        None,
        "the page plan omits a measured line",
    )
}
"#;

const PAGE_ERROR: &str = r"
impl CallState {
    pub(super) fn page_error(
        &self,
        error: &jlreq_core::PageError,
        limits: ResourceLimits,
    ) -> LayoutError {
        if let jlreq_core::PageError::Composition(cause) = error {
            self.core_error(*cause, limits)
        } else {
            LayoutError::invalid_document(error.code(), None, error.message())
        }
    }
}
";

const SAVED_PICTURES: &str = r#"
fn write_images(out: &mut String, document: &Document) {
    for (name, anchor, item) in document.illustrations() {
        out.push_str(RecordKind::Illustration.name());
        field_quoted(out, ImageField::Id, name);
        field_quoted(out, ImageField::Target, anchor.block_id());
        field_usize(out, ImageField::Offset, anchor.offset());
        field_i32(
            out,
            ImageField::Inline,
            crate::units::raw_inline_extent(item.size.inline()),
        );
        field_i32(
            out,
            ImageField::Block,
            crate::units::raw_block_extent(item.size.block()),
        );
        match item.flow {
            crate::document::PictureFlow::Wrap { side, clearance } => {
                let side = if side == crate::IllustrationSide::InlineStart {
                    "inline-start"
                } else {
                    "inline-end"
                };
                field_name(out, ImageField::Side, side);
                if let Some((gap, minimum)) = clearance {
                    field_i32(out, ImageField::Gap, crate::units::raw_inline_extent(gap));
                    field_i32(out, ImageField::Cells, minimum);
                }
            },
            crate::document::PictureFlow::Relative { inside, outside } => {
                field_i32(out, ImageField::Inside, inside);
                field_i32(out, ImageField::Outside, outside);
            },
        }
        out.push('\n');
    }
}
fn read_image(rest: &str) -> Result<crate::document::Anchored<crate::Illustration>, LayoutError> {
    use ImageField as Key;
    let fields = fields_of::<Key>(rest)?;
    let get = |key| {
        fields
            .get(key)
            .ok_or_else(|| malformed("an illustration field is missing"))
    };
    let target = crate::Anchor::new(get(Key::Target)?, number(get(Key::Offset)?)?);
    let image = crate::Illustration::from_dimensions(
        positive_units(get(Key::Inline)?, OptionKind::IllustrationInline)?,
        positive_units(get(Key::Block)?, OptionKind::IllustrationBlock)?,
    )?;
    let clearance = match (fields.get(Key::Gap), fields.get(Key::Cells)) {
        (None, None) => None,
        (Some(gap), Some(count)) => Some((
            crate::units::inline_extent(non_negative_units(gap, OptionKind::IllustrationGap)?),
            number(count)?,
        )),
        _ => {
            return Err(malformed(
                "a clearance needs a gap and a minimum cell count",
            ));
        },
    };
    Ok(crate::document::Anchored {
        id: get(Key::Id)?.to_owned(),
        anchor: target,
        item: match (
            fields.get(Key::Side),
            fields.get(Key::Inside),
            fields.get(Key::Outside),
        ) {
            (Some("inline-start"), None, None) => {
                image.wrapped(crate::IllustrationSide::InlineStart, clearance)?
            },
            (Some("inline-end"), None, None) => {
                image.wrapped(crate::IllustrationSide::InlineEnd, clearance)?
            },
            (None, Some(inside), Some(outside)) if clearance.is_none() => {
                image.with_weight(number(inside)?, number(outside)?)?
            },
            _ => return Err(unknown_field()),
        },
    })
}
"#;

const ROW_ORDER: &str = r"
pub(super) mod parallel;

pub(super) struct Note<'a> {
    anchor: &'a Anchor,
    side: bool,
    cell: Positive26_6,
    lines: Vec<Option<TextLine>>,
    last: Option<usize>,
}

impl Note<'_> {
    const fn separator(&self, rule: PagePoint, length: i32) -> Rect {
        let (x, y) = rule.coordinates();
        if self.side {
            Rect::from_fixed(x, y, 1, length)
        } else {
            Rect::from_fixed(x, y, length, 1)
        }
    }
}

impl LayoutEngine {
    pub(super) fn compose_note<'a>(
        &mut self,
        input: ((&'a Anchor, bool), MeasuredParagraph<'_>),
        state: &mut LayoutState<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<Note<'a>, LayoutError> {
        let ((anchor, side), measured) = input;
        let cell = measured.plan.cell;
        let rows = self.compose_fixed(measured, state, trace)?;
        Ok(Note {
            anchor,
            side,
            cell,
            lines: rows.into_iter().map(Some).collect(),
            last: None,
        })
    }
}

pub(super) fn reserve(
    mut plan: PagePlan,
    body: &[MeasuredParagraph<'_>],
    notes: &[Note<'_>],
    document: &Document,
) -> Result<PagePlan, LayoutError> {
    if notes.is_empty() {
        return Ok(plan);
    }
    let names = body
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let block = document.block_at(m.plan.segment.content.start)?;
            Some((block.id(), i))
        })
        .collect::<BTreeMap<_, _>>();
    for note in notes {
        let &index = names
            .get(note.anchor.block_id())
            .ok_or_else(incomplete_page)?;
        let rows = note
            .lines
            .iter()
            .flatten()
            .map(|line| (note.cell.inline_extent(), line.block_extent_26_6()))
            .collect::<Vec<_>>();
        plan = if note.side {
            plan.with_sidenote(index, note.anchor.offset(), &rows)?
        } else {
            plan.with_footnote(index, note.anchor.offset(), &rows)?
        };
    }
    Ok(plan)
}

#[derive(Clone, Copy)]
enum Source {
    Body,
    Margin(usize, Option<PagePoint>),
    Endnote(usize),
    Parallel(usize),
}

struct Row {
    line: TextLine,
    position: PagePosition,
    source: Source,
}

#[derive(Default)]
pub(super) struct Rows(Vec<Row>);

impl Rows {
    pub(super) fn add(
        &mut self,
        body: (Vec<TextLine>, Option<usize>),
        layout: &PageLayout,
        notes: &mut [Note<'_>],
    ) -> Result<(), LayoutError> {
        let (body, endnote) = body;
        let source = endnote.map_or(Source::Body, Source::Endnote);
        for (line, &position) in pair_placements(body, layout.positions())? {
            self.0.push(Row {
                line,
                position,
                source,
            });
        }
        for note in layout.footnotes().iter().chain(layout.sidenotes()) {
            let FootnotePlacement::Note {
                index,
                position,
                rule,
            } = note.item
            else {
                return Err(incomplete_page());
            };
            let line = notes
                .get_mut(note.index)
                .and_then(|item| item.lines.get_mut(index))
                .and_then(Option::take)
                .ok_or_else(incomplete_page)?;
            self.0.push(Row {
                line,
                position,
                source: Source::Margin(note.index, rule),
            });
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        state: &mut LayoutState<'_>,
        notes: &mut [Note<'_>],
        grid: PageGrid,
    ) -> Result<(), LayoutError> {
        if notes
            .iter()
            .any(|note| note.lines.iter().any(Option::is_some))
        {
            return Err(incomplete_page());
        }
        self.0.sort_by_key(|r| {
            (
                r.position.page(),
                r.position.column(),
                matches!(r.source, Source::Margin(..)) || matches!(r.source, Source::Parallel(..)),
            )
        });
        let length = raw_inline_extent(grid.line_extent())
            .div_euclid(3_i32)
            .max(1_i32);
        let mut objects = state
            .tables
            .iter()
            .map(|t| t.part.position())
            .chain(state.illustrations.iter().map(|p| p.position))
            .collect::<Vec<_>>();
        objects.sort_by_key(|p| (p.page(), p.column()));
        let mut objects = objects.into_iter().peekable();
        let mut ends = BTreeMap::new();
        for Row {
            mut line,
            position,
            source,
        } in self.0
        {
            let index = state.lines.len();
            line.on_page(position)?;
            while objects
                .peek()
                .is_some_and(|t| (t.page(), t.column()) < (position.page(), position.column()))
            {
                let at = objects.next().ok_or_else(incomplete_page)?;
                PageBody::include(&mut state.pages, at, index..index)?;
            }
            PageBody::record(&mut state.pages, position, index)?;
            match source {
                Source::Body => {},
                Source::Parallel(id) => crate::NoteFragment::record(
                    &mut state.parallel_notes,
                    ends.entry(id).or_default(),
                    (position, None),
                    index,
                )?,
                Source::Endnote(id) => crate::NoteFragment::record(
                    &mut state.endnotes,
                    ends.entry(id).or_default(),
                    (position, None),
                    index,
                )?,
                Source::Margin(id, rule) => {
                    let note = notes.get_mut(id).ok_or_else(incomplete_page)?;
                    let separator = rule.map(|point| note.separator(point, length));
                    crate::NoteFragment::record(
                        if note.side {
                            &mut state.sidenotes
                        } else {
                            &mut state.footnotes
                        },
                        &mut note.last,
                        (position, separator),
                        index,
                    )?;
                },
            }
            state.lines.push(line);
        }
        let index = state.lines.len();
        for at in objects {
            PageBody::include(&mut state.pages, at, index..index)?;
        }
        Ok(())
    }
}
";

const SOURCE_INDEX: &str = r"
impl LayoutState<'_> {
    fn finish(mut self, pages: Vec<crate::Page>) -> TextLayout {
        let document = self.document;
        let fonts = self.fonts;
        let options = self.options;
        let mut source_order = Vec::new();
        if !self.lines.is_sorted_by_key(|line| line.range.start) {
            source_order.extend(0..self.lines.len());
            source_order.sort_by_key(|&i| self.lines.get(i).map(|l| l.range.start));
        }
        assign_line_metadata(&mut self.lines, &source_order);
        self.call.diagnostics.sort_by_key(|diagnostic| {
            diagnostic
                .range
                .as_ref()
                .map_or((usize::MAX, usize::MAX), |range| (range.start, range.end))
        });
        let retained_fonts = self
            .call
            .used_fonts
            .values()
            .filter_map(|id| fonts.get(id).cloned())
            .collect();
        TextLayout {
            blocks: document.blocks.clone(),
            pages,
            footnotes: self.footnotes,
            sidenotes: self.sidenotes,
            parallel_notes: self.parallel_notes,
            endnotes: self.endnotes,
            tables: self.tables,
            source_order,
            illustrations: self.illustrations,
            source: document.text.clone(),
            lines: self.lines,
            fonts: retained_fonts,
            diagnostics: self.call.diagnostics,
            writing_mode: options.writing_mode,
            options: options.clone(),
        }
    }
}
fn assign_line_metadata(lines: &mut [TextLine], source_order: &[usize]) {
    let physical = |i: usize| source_order.get(i).copied().unwrap_or(i);
    for logical in 0..lines.len() {
        let index = physical(logical);
        if let Some(line) = lines.get(index) {
            let different = |i| {
                lines
                    .get(physical(i))
                    .is_none_or(|other| other.paragraph_index != line.paragraph_index)
            };
            let first = logical.checked_sub(1).is_none_or(different);
            let last = logical.checked_add(1).is_none_or(different);
            if let Some(row) = lines.get_mut(index) {
                row.index = index;
                row.first_in_paragraph = first;
                row.last_in_paragraph = last;
            }
        }
    }
}
";

const FRAGMENTS: &str = r"
impl NoteFragment {
    pub(crate) fn record(
        fragments: &mut Vec<Self>,
        previous: &mut Option<usize>,
        placement: (jlreq_core::PagePosition, Option<Rect>),
        line: usize,
    ) -> Result<(), LayoutError> {
        let (at, separator) = placement;
        let end = line.checked_add(1).ok_or_else(invalid_page)?;
        let next = fragments.len();
        if let Some(prior) = *previous {
            let fragment = fragments.get_mut(prior).ok_or_else(invalid_page)?;
            if fragment.page == at.page() && fragment.column == at.column() {
                if fragment.lines.end != line || separator.is_some() {
                    return Err(invalid_page());
                }
                fragment.lines.end = end;
                return Ok(());
            }
            fragment.next = Some(next);
        }
        fragments.push(Self {
            page: at.page(),
            column: at.column(),
            lines: line..end,
            previous: *previous,
            next: None,
            separator,
        });
        *previous = Some(next);
        Ok(())
    }
}
";

const CARET_INDEX: &str = r"
impl TextLayout {
    #[must_use]
    pub fn sidenotes(&self) -> &[crate::NoteFragment] {
        &self.sidenotes
    }
    #[must_use]
    pub fn footnotes(&self) -> &[crate::NoteFragment] {
        &self.footnotes
    }
    pub fn lines_in_source_order(&self) -> impl Iterator<Item = &TextLine> {
        (0..self.lines.len()).filter_map(|i| {
            let index = self.source_order.get(i).copied().unwrap_or(i);
            self.lines.get(index)
        })
    }
    #[must_use]
    pub fn line_index_at(&self, offset: usize) -> Option<usize> {
        if offset > self.source.len() {
            return None;
        }
        if !self.source_order.is_empty() {
            let at = self.source_order.partition_point(|&i| {
                self.lines
                    .get(i)
                    .is_some_and(|line| line.range.start <= offset)
            });
            return self.source_order.get(at.checked_sub(1)?).copied();
        }
        self.lines
            .partition_point(|line| line.range.start <= offset)
            .checked_sub(1)
    }
}
";

const TRANSLATION: &str = r"
struct Translation {
    dx: i64,
    dy: i64,
}

impl Translation {
    fn add(value: i32, delta: i64) -> Result<i32, LayoutError> {
        let translated = i64::from(value).checked_add(delta).ok_or_else(overflow)?;
        let Ok(result) = i32::try_from(translated) else {
            return Err(overflow());
        };
        Ok(result)
    }

    fn point(&self, p: Point) -> Result<Point, LayoutError> {
        Ok(Point::from_fixed(
            Self::add(p.x.raw(), self.dx)?,
            Self::add(p.y.raw(), self.dy)?,
        ))
    }

    fn rect(&self, r: Rect) -> Result<Rect, LayoutError> {
        let Point { x, y } = self.point(Point::from_components(r.x, r.y))?;
        Ok(Rect::from_components(x, y, r.width, r.height))
    }

    fn interlinear(
        edge: i32,
        before: jlreq_core::BlockExtent,
        vertical: bool,
    ) -> Result<i32, LayoutError> {
        let distance = crate::units::raw_block_extent(before);
        if vertical {
            edge.checked_add(distance)
        } else {
            edge.checked_sub(distance)
        }
        .ok_or_else(overflow)
    }

    fn between(from: Fixed26_6, to: i32) -> Result<i64, LayoutError> {
        i64::from(to)
            .checked_sub(i64::from(from.raw()))
            .ok_or_else(overflow)
    }
}

impl TextLine {
    pub(crate) fn on_page(
        &mut self,
        position: jlreq_core::PagePosition,
    ) -> Result<(), LayoutError> {
        self.at_page_point(
            position.origin(),
            crate::units::raw_block_extent(position.line_depth()),
            position.interlinear_before(),
        )
    }

    pub(crate) fn at_page_point(
        &mut self,
        origin: jlreq_core::PagePoint,
        em: i32,
        before: jlreq_core::BlockExtent,
    ) -> Result<(), LayoutError> {
        let (x, y) = origin.coordinates();
        let delta = match self.writing_mode {
            WritingMode::HorizontalTb => {
                let y = Translation::interlinear(y, before, false)?;
                Translation {
                    dx: i64::from(x),
                    dy: Translation::between(self.origin.y, y)?,
                }
            },
            WritingMode::VerticalRl => {
                let x = Translation::interlinear(x, before, true)?;
                Translation {
                    dx: Translation::between(
                        self.origin.x,
                        x.EDGE(em).ok_or_else(overflow)?,
                    )?,
                    dy: i64::from(y),
                }
            },
        };
        self.origin = delta.point(self.origin)?;
        for glyph in &mut self.glyphs {
            glyph.x = Translation::add(glyph.x, delta.dx)?;
            glyph.y = Translation::add(glyph.y, delta.dy)?;
        }
        for gap in &mut self.glyphless_cells {
            gap.cell.bounds = delta.rect(gap.cell.bounds)?;
        }
        self.hit_bounds = Self::hit_bounds_for(&self.glyphs);
        Ok(())
    }
}
";

const NEXT_SLOT: &str = r"
impl PageSlot {
    pub(crate) fn next(self) -> Option<Self> {
        Some(Self {
            ordinal: self.ordinal.checked_add(1)?,
            used: 0,
        })
    }

    pub(crate) fn shifted(self, first: i32, floor: i32) -> Option<Self> {
        let offset = self.used.checked_sub(first)?;
        Some(Self {
            used: floor.checked_add(offset)?,
            ..self.next()?
        })
    }
}
";

const RELATIVE: &str = r"
impl PagePlan {
    #[must_use]
    pub fn with_relative_illustration(
        mut self,
        paragraph: usize,
        byte: usize,
        picture: Illustration,
    ) -> Self {
        let mark = (paragraph, byte);
        let id = self.relative.len();
        let at = self.relative.partition_point(|entry| entry.mark <= mark);
        self.relative.insert(at, Relative { mark, id, picture });
        self
    }

    pub(crate) fn relative_anchors<'a>(
        &self,
        source: impl Fn(usize) -> Option<&'a ShapedText>,
    ) -> bool {
        self.relative.iter().all(|entry| {
            let (block, byte) = entry.mark;
            source(block).is_some_and(|text| {
                text.clusters()
                    .binary_search_by_key(&byte, |cluster| cluster.range().start)
                    .is_ok()
            })
        })
    }

    pub(crate) fn may_displace(&self, start: (usize, usize)) -> bool {
        self.bands.is_empty()
            && self
                .relative
                .last()
                .is_some_and(|entry| start <= entry.mark)
    }

    pub(crate) fn relative_between(
        &self,
        range: Range<(usize, usize)>,
    ) -> impl Iterator<Item = (usize, Illustration)> {
        let first = self
            .relative
            .partition_point(|entry| entry.mark < range.start);
        self.relative
            .iter()
            .skip(first)
            .take_while(move |entry| entry.mark < range.end)
            .map(|entry| (entry.id, entry.picture))
    }

    pub(crate) fn relative_choice(
        &self,
        picture: Illustration,
        room: BlockExtent,
    ) -> Option<IllustrationPosition> {
        picture.position(self.grid, room)
    }

    pub(crate) fn place_relative(
        &self,
        mode: WritingMode,
        at: PageSlot,
        item: (Illustration, IllustrationPosition, BlockExtent),
    ) -> Option<(PagePosition, PageSlot)> {
        let mut cursor = PageCursor::resume(self.grid, mode, at);
        let position = cursor.place_illustration(item.0, item.1, item.2)?;
        Some((position, cursor.slot()))
    }

    pub(crate) fn relative_room(
        &self,
        at: PageSlot,
        remaining: Option<BlockExtent>,
    ) -> (BlockExtent, BlockExtent) {
        let bottom = remaining
            .map_or_else(
                || self.grid.size().block(),
                |free| {
                    free.checked_sub(self.grid.line_gap())
                        .unwrap_or(BlockExtent::zero())
                },
            )
            .max(BlockExtent::zero());
        (bottom, self.relative_space(bottom, at.used))
    }

    pub(crate) fn relative_space(&self, bottom: BlockExtent, slot: i32) -> BlockExtent {
        let origin = block_extent(self.grid.em()).grid_origin(
            slot,
            self.grid.lines_per_column(),
            self.grid.line_gap(),
        );
        origin
            .and_then(|edge| bottom.checked_sub(BlockOffset::zero().extent_to(edge)))
            .unwrap_or(BlockExtent::zero())
            .max(BlockExtent::zero())
    }
}
";

const ENDNOTE: &str = r#"
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct Endnote {
    first: Option<i32>,
    single: bool,
    gap: Option<BlockExtent>,
}
impl Endnote {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            first: None,
            single: false,
            gap: None,
        }
    }
    pub const fn with_first_line_characters(mut self, count: i32) -> Result<Self, InputError> {
        if count <= 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "an endnote line requires a positive cell count",
            ));
        }
        self.first = Some(count);
        Ok(self)
    }
    #[must_use]
    pub const fn with_single_cell_indent(mut self) -> Self {
        self.single = true;
        self
    }
    pub const fn with_line_gap(mut self, gap: BlockExtent) -> Result<Self, InputError> {
        if gap.is_negative() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "an endnote needs a nonnegative line gap",
            ));
        }
        self.gap = Some(gap);
        Ok(self)
    }
    #[must_use]
    pub const fn first_line_characters(self) -> Option<i32> {
        self.first
    }
    #[must_use]
    pub const fn continuation_indent(self) -> i32 {
        if self.single { 1 } else { 2 }
    }
    #[must_use]
    pub const fn requested_line_gap(self) -> Option<BlockExtent> {
        self.gap
    }
    #[must_use]
    pub fn line_gap(self, grid: PageGrid) -> BlockExtent {
        self.gap
            .unwrap_or_else(|| grid.line_gap().half_rounded_up())
    }
    fn first_line(self, grid: PageGrid, cell: InlineExtent) -> Option<InlineExtent> {
        if let Some(count) = self.first {
            return cell.grid_span(count, InlineExtent::zero());
        }
        let body = inline_extent(grid.em());
        let available = grid.line_extent().checked_sub(body)?.checked_sub(body)?;
        if available < cell {
            return Some(cell);
        }
        let (lower, spare) = available.whole_cells(cell)?;
        if spare > cell.checked_sub(spare)? {
            if let Some(upper) = lower.checked_add(cell).filter(|&size| size <= grid.line_extent()) {
                return Some(upper);
            }
        }
        Some(lower)
    }
    #[must_use]
    pub fn measure(
        self,
        grid: PageGrid,
        cell: InlineExtent,
        continuation: bool,
    ) -> Option<(InlineExtent, InlineExtent)> {
        if !cell.is_positive() {
            return None;
        }
        let mut length = self.first_line(grid, cell)?;
        if length > grid.line_extent() {
            return None;
        }
        if continuation {
            length = length.checked_sub(cell)?;
            if !self.single {
                length = length.checked_sub(cell)?;
            }
        }
        if !length.is_positive() {
            return None;
        }
        Some((length, grid.line_extent().checked_sub(length)?))
    }
}
impl PagePlan {
    pub fn with_endnote(mut self, index: usize, note: Endnote) -> Result<Self, InputError> {
        if self.heading(index).is_some()
            || self.inline_heading(index).is_some()
            || self.endnotes.insert(index, note).is_some()
        {
            return Err(InputError::new(
                InputErrorCode::CrossingConstructs,
                None,
                "an endnote needs a separate paragraph",
            ));
        }
        Ok(self)
    }
    pub(crate) fn endnote(&self, index: usize) -> Option<Endnote> {
        self.endnotes.get(&index).copied()
    }
    pub(crate) fn endnote_measure(
        &self,
        note: Endnote,
        cell: InlineExtent,
        continuation: bool,
    ) -> Option<(InlineExtent, InlineExtent)> {
        note.measure(self.grid, cell, continuation)
    }
    pub(crate) fn endnote_space(
        &self,
        note: Endnote,
        band: (PageSlot, BlockExtent),
        row: (InlineExtent, InlineExtent, BlockExtent),
    ) -> Option<(LineSpace, BlockExtent)> {
        let (after, total) = self.column_measure().endnote_space(note, band, row)?;
        let (at, _) = band;
        let (measure, inset, _) = row;
        let strip = LineSpace {
            at,
            after,
            inset,
            measure,
            active: Vec::new(),
            released: Vec::new(),
        };
        Some((strip, total))
    }
    pub(crate) fn endnote_positions(
        &self,
        note: Endnote,
        mode: WritingMode,
        rows: &[(PageSlot, InlineExtent, BlockExtent)],
    ) -> Option<Vec<PagePosition>> {
        let column = self.column_measure();
        let mut positions = Vec::with_capacity(rows.len());
        for group in rows.chunk_by(|a, b| a.0 == b.0) {
            let at = group.first()?.0;
            let total = group.iter().try_fold(BlockExtent::zero(), |used, r| {
                column.extend_note(note, used, r.2)
            })?;
            let cursor = PageCursor::resume(self.grid, mode, at);
            let mut start = column.note_origin(at, total)?;
            for &(_, inset, depth) in group {
                positions.push(cursor.inset_line(start, depth, inset)?);
                start = start
                    .advanced_by(depth)
                    .advanced_by(note.line_gap(self.grid));
            }
        }
        Some(positions)
    }
}
impl<'a, B: IntoIterator<Item = &'a super::Band> + Copy> ColumnMeasure<B> {
    fn extend_note(
        &self,
        note: Endnote,
        previous: BlockExtent,
        depth: BlockExtent,
    ) -> Option<BlockExtent> {
        if !previous.is_positive() {
            return Some(depth);
        }
        previous
            .checked_add(note.line_gap(self.grid))?
            .checked_add(depth)
    }
    fn endnote_space(
        &self,
        note: Endnote,
        band: (PageSlot, BlockExtent),
        row: (InlineExtent, InlineExtent, BlockExtent),
    ) -> Option<(PageSlot, BlockExtent)> {
        let (at, previous) = band;
        let (measure, inset, depth) = row;
        let total = self.extend_note(note, previous, depth)?;
        let (after, available) = self.fit(at, total)?;
        if measure.checked_add(inset)? > available {
            return None;
        }
        Some((after, total))
    }
    fn note_origin(&self, at: PageSlot, total: BlockExtent) -> Option<BlockOffset> {
        let em = block_extent(self.grid.em());
        let gap = self.grid.line_gap();
        let first = em.grid_origin(at.used, self.grid.lines_per_column(), gap)?;
        let count = total.covering_cells(em, gap)?;
        if at.used.checked_add(count)? == self.grid.lines_per_column() {
            let room = em.grid_span(count, gap)?;
            return Some(first.advanced_by(room.checked_sub(total)?));
        }
        Some(first)
    }
}
"#;

const INLINE_LINES: &str = r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineHeading {
    cut: bool,
    compact: bool,
    spacing: Option<(InlineExtent, BlockExtent)>,
    gap: Option<InlineExtent>,
}

impl InlineHeading {
    #[must_use]
    pub const fn run_in() -> Self {
        Self {
            cut: false,
            compact: false,
            spacing: None,
            gap: None,
        }
    }

    #[must_use]
    pub const fn cut_in() -> Self {
        Self {
            cut: true,
            compact: false,
            spacing: None,
            gap: None,
        }
    }

    #[must_use]
    pub const fn is_cut_in(self) -> bool {
        self.cut
    }

    pub const fn with_compact_foot(mut self) -> Result<Self, InputError> {
        if !self.cut {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "only a cut-in heading can occupy multiple slots",
            ));
        }
        self.compact = true;
        Ok(self)
    }

    #[must_use]
    pub const fn uses_compact_foot(self) -> bool {
        self.compact
    }

    pub const fn with_cut_in_spacing(
        mut self,
        indent: InlineExtent,
        line_gap: BlockExtent,
    ) -> Result<Self, InputError> {
        if !self.cut || indent.is_negative() || line_gap.is_negative() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a cut-in heading needs a nonnegative indent and line gap",
            ));
        }
        self.spacing = Some((indent, line_gap));
        Ok(self)
    }

    #[must_use]
    pub const fn cut_in_spacing(self) -> Option<(InlineExtent, BlockExtent)> {
        self.spacing
    }

    const fn slots(self, rows: usize, remaining: i32) -> i32 {
        if !self.cut {
            1_i32
        } else if rows == 1 || (self.compact && rows == 2 && remaining == 2_i32) {
            2_i32
        } else {
            3_i32
        }
    }

    const fn row_count(self, count: usize) -> usize {
        match count {
            _ if !self.cut => 1,
            ..=6 => 1,
            7..=CUT_LAST => 2,
            _ => 3,
        }
    }

    pub(crate) fn shape(self, text: &ShapedText, range: Range<usize>) -> Option<InlineShape> {
        let count = text.clusters().len();
        let rows = self.row_count(count);
        let per_row = count.div_ceil(rows);
        if range.end != range.start.checked_add(per_row)?.min(count) || range.is_empty() {
            return None;
        }
        Some(InlineShape {
            heading: self,
            rows,
            cell: text.size().block(),
        })
    }

    pub(crate) fn metrics(
        start: InlineOffset,
        extent: InlineExtent,
        reserved: BlockExtent,
    ) -> Option<(InlineExtent, BlockExtent)> {
        let advance = InlineOffset::zero().extent_to(start).checked_add(extent)?;
        Some((advance, reserved))
    }

    pub const fn with_gap(mut self, gap: InlineExtent) -> Result<Self, InputError> {
        if gap.is_negative() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "an inline heading needs a nonnegative gap",
            ));
        }
        self.gap = Some(gap);
        Ok(self)
    }

    #[must_use]
    pub const fn gap(self) -> Option<InlineExtent> {
        self.gap
    }

    fn prefix(
        self,
        em: InlineExtent,
        advance: InlineExtent,
        measure: InlineExtent,
    ) -> Option<InlineExtent> {
        let prefix = advance.checked_add(self.gap.unwrap_or(em))?;
        (prefix SPACE_FOR_BODY measure).then_some(prefix)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct InlineShape {
    heading: InlineHeading,
    rows: usize,
    cell: BlockExtent,
}

impl InlineShape {
    fn clearance(
        self,
        em: InlineExtent,
        advance: InlineExtent,
        measure: InlineExtent,
    ) -> Option<(InlineExtent, InlineExtent, BlockExtent)> {
        let heading = self.heading;
        if !heading.cut {
            return Some((
                heading.prefix(em, advance, measure)?,
                InlineExtent::zero(),
                BlockExtent::zero(),
            ));
        }
        let (indent, gap) = heading.spacing.unwrap_or_else(|| {
            (
                em.half_rounded_up(),
                self.cell.half_rounded_up().half_rounded_up(),
            )
        });
        let start = indent.checked_add(advance)?;
        let required = heading.prefix(em, start, measure)?;
        let cells = required.covering_cells(em, InlineExtent::zero())?;
        let occupied = em.grid_span(cells, InlineExtent::zero())?;
        (occupied < measure).then_some((occupied, indent, gap))
    }
}

impl PagePlan {
    pub fn with_inline_heading(
        mut self,
        index: usize,
        heading: InlineHeading,
    ) -> Result<Self, InputError> {
        if self.endnotes.contains_key(&index)
            || self.headings.contains_key(&index)
            || self.inline_headings.insert(index, heading).is_some()
        {
            return Err(InputError::new(
                InputErrorCode::CrossingConstructs,
                None,
                "a paragraph already has a heading reservation",
            ));
        }
        Ok(self)
    }

    pub(crate) fn inline_heading(&self, index: usize) -> Option<InlineHeading> {
        self.inline_headings.get(&index).copied()
    }

    pub(crate) fn unpaired(&self, source: impl Fn(usize) -> Option<WritingMode>) -> Option<usize> {
        self.inline_headings.keys().copied().find(|&index| {
            let body = index.checked_add(1).and_then(|next| {
                if self.headings.contains_key(&next)
                    || self.inline_headings.contains_key(&next)
                    || self.endnotes.contains_key(&next)
                {
                    return None;
                }
                source(next)
            });
            body.is_none() || source(index) != body
        })
    }

    pub(crate) fn inline_space(
        &self,
        at: PageSlot,
        head: (InlineShape, WritingMode),
        rows: &[(InlineExtent, BlockExtent)],
    ) -> Option<(LineSpace, Vec<PagePosition>)> {
        let (shape, mode) = head;
        let remaining = self.grid.lines_per_column().checked_sub(at.used)?;
        let slots = shape.heading.slots(shape.rows, remaining);
        let room = block_extent(self.grid.em()).grid_span(slots, self.grid.line_gap())?;
        let (end, measure) = self.fit(at, room)?;
        let advance = rows.iter().map(|row| row.0).max()?;
        let (occupied, indent, gap) =
            shape.clearance(inline_extent(self.grid.em()), advance, measure)?;
        let positions =
            PageCursor::resume(self.grid, mode, at).inline_positions(room, (indent, gap), rows)?;
        let band = Reservation::heading(at.used, end.used, occupied);
        Some((
            LineSpace {
                at,
                after: at,
                measure,
                inset: InlineExtent::zero(),
                active: vec![band],
                released: Vec::new(),
            },
            positions,
        ))
    }
}
"#;

const WRAP_SLOTS: &str = r"
impl WrappedIllustration {
    fn inset(self, grid: PageGrid) -> Option<InlineExtent> {
        let remaining = grid.line_extent().checked_sub(self.item.size().inline())?;
        if remaining.is_negative() {
            return None;
        }
        Some(match self.side {
            IllustrationSide::InlineStart => InlineExtent::zero(),
            IllustrationSide::InlineEnd => remaining,
        })
    }

    fn restrict(self, grid: PageGrid, edges: &mut Range<InlineExtent>) -> Option<()> {
        let (measure, _) = match self.clearance {
            None => self.item.wrap_measure(grid),
            Some((gap, least)) => self.item.wrap_with(grid, gap, least),
        }?;
        match self.side {
            IllustrationSide::InlineStart => {
                edges.start = edges.start.max(grid.line_extent().checked_sub(measure)?);
            },
            IllustrationSide::InlineEnd => edges.end = edges.end.min(measure),
        }
        (!edges.is_empty()).then_some(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Occupant {
    Picture(usize),
    Heading(InlineExtent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Reservation {
    occupant: Occupant,
    first: i32,
    end: i32,
}

impl Reservation {
    pub(crate) const fn is_heading(self) -> bool {
        matches!(self.occupant, Occupant::Heading(_))
    }
    pub(super) const fn heading(first: i32, end: i32, prefix: InlineExtent) -> Self {
        Self {
            occupant: Occupant::Heading(prefix),
            first,
            end,
        }
    }

    const fn intersects(self, used: i32, after: i32) -> bool {
        self.first < after && used < self.end
    }

    const fn remains(self, after: i32) -> bool {
        self.end > after
    }
}

pub(crate) struct LineSpace {
    pub(crate) at: PageSlot,
    pub(crate) after: PageSlot,
    pub(crate) inset: InlineExtent,
    pub(crate) measure: InlineExtent,
    pub(crate) active: Vec<Reservation>,
    pub(crate) released: Vec<Reservation>,
}

impl PagePlan {
    #[must_use]
    pub fn with_illustration(self, offset: usize, item: WrappedIllustration) -> Self {
        self.with_block_illustration(0, offset, item)
    }

    #[must_use]
    pub fn with_block_illustration(
        mut self,
        paragraph_index: usize,
        byte: usize,
        item: WrappedIllustration,
    ) -> Self {
        let offset = (paragraph_index, byte);
        let index = self.illustrations.len();
        let at = self
            .illustrations
            .partition_point(|(anchor, _, _)| *anchor <= offset);
        self.illustrations.insert(at, (offset, index, item));
        self
    }

    pub(crate) fn valid_anchors<'a>(
        &self,
        source: impl Fn(usize) -> Option<&'a ShapedText>,
    ) -> bool {
        self.illustrations.iter().all(|((block, offset), _, _)| {
            source(*block).is_some_and(|text| {
                text.clusters()
                    .binary_search_by_key(offset, |cluster| cluster.range().start)
                    .is_ok()
            })
        })
    }

    pub(crate) fn picture(
        &self,
        at: PageSlot,
        mode: WritingMode,
        band: Reservation,
    ) -> Option<(usize, PagePosition)> {
        let Occupant::Picture(number) = band.occupant else {
            return None;
        };
        let (_, index, item) = self.illustrations.get(number)?;
        let slot = PageSlot {
            used: band.first,
            ..at
        };
        let bounds = (item.inset(self.grid)?, item.item.size().block());
        Some((*index, self.grid.locate(mode, slot, bounds)?))
    }

    fn release(
        &self,
        at: PageSlot,
        range: Range<(usize, usize)>,
        active: &[Reservation],
    ) -> Option<Vec<Reservation>> {
        let start = self
            .illustrations
            .partition_point(|(offset, _, _)| *offset < range.start);
        let items = self
            .illustrations
            .iter()
            .enumerate()
            .skip(start)
            .take_while(|(_, (offset, _, _))| *offset < range.end);
        let mut first = Self::reserved(at, active).used;
        let mut result = Vec::new();
        for (index, (_, _, item)) in items {
            item.inset(self.grid)?;
            let depth = item.item.size().block();
            let count = depth.covering_cells(block_extent(self.grid.em()), self.grid.line_gap())?;
            let end = first.checked_add(count)?;
            if end > self.grid.lines_per_column() {
                return None;
            }
            result.push(Reservation {
                occupant: Occupant::Picture(index),
                first,
                end,
            });
            first = end;
        }
        Some(result)
    }

    pub(crate) fn reserved(at: PageSlot, active: &[Reservation]) -> PageSlot {
        let used = active.last().map_or(at.used, |band| at.used.max(band.end));
        PageSlot { used, ..at }
    }

    pub(crate) fn line_space(
        &self,
        mut at: PageSlot,
        line: (Range<(usize, usize)>, BlockExtent),
        open: &[Reservation],
    ) -> Option<LineSpace> {
        let (range, depth) = line;
        for band in open {
            if band.first < 0_i32
                || band.first >= band.end
                || band.end > self.grid.lines_per_column()
            {
                return None;
            }
        }
        let released = self.release(at, range, open)?;
        let mut active = open.to_vec();
        active.extend_from_slice(&released);
        'place: for _ in 0..=active.len() {
            let (after, measure) = self.fit(at, depth)?;
            let mut edges = InlineExtent::zero()..self.grid.line_extent();
            for band in &active {
                if band.intersects(at.used, after.used) {
                    let index = match band.occupant {
                        Occupant::Picture(number) => number,
                        Occupant::Heading(prefix) => {
                            edges.start = prefix;
                            edges.end = measure.min(edges.end);
                            if edges.is_empty() {
                                return None;
                            }
                            continue;
                        },
                    };
                    let (_, _, picture) = self.illustrations.get(index)?;
                    if picture.restrict(self.grid, &mut edges).is_none() {
                        at.used = band.end;
                        continue 'place;
                    }
                }
            }
            active.retain(|band| band.remains(after.used));
            return Some(LineSpace {
                at,
                after,
                inset: edges.start,
                measure: measure.min(edges.end.checked_sub(edges.start)?),
                active,
                released,
            });
        }
        None
    }
}
";

const COLUMN: &str = r"
impl Column {
    const fn bottom(
        remaining: BlockExtent,
        gap: BlockExtent,
        has_notes: bool,
    ) -> Option<BlockExtent> {
        if has_notes {
            remaining.checked_sub(gap)
        } else {
            Some(remaining)
        }
    }

    fn edge(&self) -> Option<BlockExtent> {
        Self::bottom(
            self.remaining,
            self.cursor.grid.line_gap,
            !self.notes.is_empty(),
        )
    }

    fn used(&self, slot: i32) -> Option<BlockExtent> {
        let grid = self.cursor.grid;
        if slot == 0_i32 {
            return Some(BlockExtent::zero());
        }
        block_extent(grid.em).grid_span(slot, grid.line_gap)
    }

    fn occupied(&self) -> bool {
        self.cursor.slot != 0_i32 || !self.notes.is_empty()
    }

    fn close_notes(&mut self) -> Option<()> {
        if self.notes.is_empty() {
            return Some(());
        }
        let grid = self.cursor.grid;
        let bottom = grid.bottom_notes(self.cursor.ordinal, &self.notes)?;
        if bottom.len() != self.numbers.len() {
            return None;
        }
        for (index, part) in self.numbers.drain(..).zip(bottom) {
            let FootnotePlacement::Note { position, rule, .. } = part else {
                return None;
            };
            self.rows.push(PlacedElement {
                index,
                position,
                kind: PageElementKind::Footnote(rule),
            });
        }
        self.notes.clear();
        self.remaining = grid.size.block();
        Some(())
    }

    fn advance(&mut self) -> Option<()> {
        if !self.occupied() && self.deferred.is_none() {
            return None;
        }
        self.close_notes()?;
        self.trailing.clear();
        self.cursor = self.cursor.next_column()?;
        if let Some((index, item)) = self.deferred.take() {
            self.insert_figure(index, item, IllustrationPosition::NextColumn)?;
        }
        Some(())
    }

    fn line(&mut self, index: usize, depth: BlockExtent) -> Option<()> {
        let grid = self.cursor.grid;
        let cell = block_extent(grid.em);
        let count = depth.covering_cells(cell, grid.line_gap)?;
        if count > grid.lines {
            return None;
        }
        for _ in 0..3_usize {
            let last = self.cursor.slot.checked_add(count)?;
            if last <= grid.lines && self.used(last)? <= self.edge()? {
                let first = cell.grid_origin(self.cursor.slot, grid.lines, grid.line_gap)?;
                let position = self.cursor.on_line(first, depth)?;
                self.rows.push(PlacedElement {
                    index,
                    position,
                    kind: PageElementKind::Line,
                });
                self.trailing.push((index, self.cursor.slot, depth));
                self.cursor.slot = last;
                return Some(());
            }
            self.advance()?;
        }
        None
    }

    fn note_room(&self, note: FootnoteLine) -> Option<BlockExtent> {
        let space = note.take(self.remaining, self.notes.is_empty())?;
        let leading = Self::bottom(space, self.cursor.grid.line_gap, self.cursor.slot > 0_i32)?;
        (self.used(self.cursor.slot)? <= leading).then_some(space)
    }

    fn note(&mut self, index: usize, note: FootnoteLine) -> Option<()> {
        let grid = self.cursor.grid;
        if self.cursor.mode != WritingMode::HorizontalTb || !note.fits_column(grid) {
            return None;
        }
        for _ in 0..3_usize {
            if let Some(space) = self.note_room(note) {
                self.remaining = space;
                self.numbers.push(index);
                self.notes.push(note);
                return Some(());
            }
            self.advance()?;
        }
        None
    }

    fn heading(
        &mut self,
        index: usize,
        heading: BlockHeading,
        depths: &[BlockExtent],
    ) -> Option<()> {
        if self.deferred.is_some() {
            self.advance()?;
        }
        let mut next = self.cursor;
        let initial = next.heading(heading, depths)?;
        let placements = if next.ordinal == self.cursor.ordinal
            && !self.notes.is_empty()
            && self.used(next.slot)? >= self.edge()?
        {
            self.advance()?;
            next = self.cursor;
            next.heading(heading, depths)?
        } else {
            initial
        };
        if next.ordinal != self.cursor.ordinal {
            self.close_notes()?;
        }
        self.cursor = next;
        for (line, position) in placements.into_iter().enumerate() {
            self.rows.push(PlacedElement {
                index,
                position,
                kind: PageElementKind::Heading(line),
            });
        }
        Some(())
    }

    fn table(&mut self, index: usize, table: DividableTable<'_>) -> Option<()> {
        if !table.valid(self.cursor.grid.line_extent) {
            return None;
        }
        if self.deferred.is_some() {
            self.advance()?;
        }
        let mut start = 0;
        for _ in 0..=table.row_count() {
            let Some((part, after)) = table.fragment(self.cursor, start, self.edge()?) else {
                self.advance()?;
                continue;
            };
            let position = part.position();
            start = part.rows().end;
            self.rows.push(PlacedElement {
                index,
                position,
                kind: PageElementKind::Table(part),
            });
            self.cursor = after;
            if start == table.row_count() {
                return Some(());
            }
            self.advance()?;
        }
        None
    }

    fn first_movable(&self, item: Illustration) -> Option<usize> {
        let grid = self.cursor.grid;
        let cell = block_extent(grid.em);
        let limit = self.edge()?.checked_sub(item.size().block())?;
        for (first, &(_, slot, _)) in self.trailing.iter().enumerate().rev() {
            let before = cell.grid_origin(slot, grid.lines, grid.line_gap)?;
            if BlockOffset::zero().extent_to(before) > limit {
                continue;
            }
            return Some(first);
        }
        Some(self.trailing.len())
    }

    fn displace(&mut self, index: usize, item: Illustration) -> Option<()> {
        let first = self.first_movable(item)?;
        if first < self.trailing.len() {
            let slot = self.trailing.get(first)?.1;
            let moved = self.trailing.split_off(first);
            self.rows
                .truncate(self.rows.len().checked_sub(moved.len())?);
            self.cursor.slot = slot;
            self.insert_figure(index, item, IllustrationPosition::ColumnFoot)?;
            self.advance()?;
            for (source, _, depth) in moved {
                self.line(source, depth)?;
            }
            return Some(());
        }
        self.trailing.clear();
        self.deferred = Some((index, item));
        Some(())
    }

    fn figure(&mut self, index: usize, item: Illustration) -> Option<()> {
        if self.deferred.is_some() {
            self.advance()?;
        }
        let grid = self.cursor.grid;
        let cell = block_extent(grid.em);
        let start = cell.grid_origin(self.cursor.slot, grid.lines, grid.line_gap);
        let room = if let Some(origin) = start {
            let distance = BlockOffset::zero().extent_to(origin);
            let edge = self.edge()?;
            if edge > distance {
                edge.checked_sub(distance)?
            } else {
                BlockExtent::zero()
            }
        } else {
            BlockExtent::zero()
        };
        let placement = item.position(grid, room)?;
        if placement == IllustrationPosition::ColumnFoot {
            return self.displace(index, item);
        }
        self.trailing.clear();
        if placement == IllustrationPosition::AfterReference {
            return self.insert_figure(index, item, placement);
        }
        self.deferred = Some((index, item));
        Some(())
    }

    fn insert_figure(
        &mut self,
        index: usize,
        item: Illustration,
        placement: IllustrationPosition,
    ) -> Option<()> {
        let position = self
            .cursor
            .place_illustration(item, placement, self.edge()?)?;
        self.rows.push(PlacedElement {
            index,
            position,
            kind: PageElementKind::Illustration(placement),
        });
        Some(())
    }

    fn insert(&mut self, index: usize, item: PageElement<'_>) -> Option<()> {
        if !matches!(item, PageElement::Line(_) | PageElement::Illustration(_)) {
            self.trailing.clear();
        }
        match item {
            PageElement::Line(depth) => self.line(index, depth),
            PageElement::Heading(heading, lines) => self.heading(index, heading, lines),
            PageElement::Footnote(note) => self.note(index, note),
            PageElement::Illustration(picture) => self.figure(index, picture),
            PageElement::Table(table) => self.table(index, table),
        }
    }
}

impl PageCursor {
    pub(in crate::region) fn place_illustration(
        &mut self,
        item: Illustration,
        placement: IllustrationPosition,
        bottom: BlockExtent,
    ) -> Option<PagePosition> {
        let grid = self.grid;
        let cell = block_extent(grid.em);
        let depth = item.size().block();
        let count = depth.covering_cells(cell, grid.line_gap)?;
        let end = self.slot.checked_add(count)?;
        if end > grid.lines {
            return None;
        }
        let origin = cell.grid_origin(self.slot, grid.lines, grid.line_gap)?;
        let before = BlockOffset::zero().extent_to(origin);
        let spare = bottom.checked_sub(before)?;
        if spare < depth {
            return None;
        }
        let available = cell.grid_span(count, grid.line_gap)?.min(spare);
        let extra = available.checked_sub(depth)?;
        let start = match placement {
            IllustrationPosition::ColumnFoot => {
                BlockOffset::zero().advanced_by(bottom.checked_sub(depth)?)
            },
            IllustrationPosition::NextColumn => origin,
            IllustrationPosition::AfterReference => {
                origin.advanced_by(extra.checked_sub(extra.half_rounded_up())?)
            },
        };
        let mut position = self.on_line(start, depth)?;
        let side = grid.line_extent.checked_sub(item.size().inline())?;
        let inline = grid.column_origin(position.column(), position.is_left())?
            .advanced_by(side.checked_sub(side.half_rounded_up())?);
        position.origin = match self.mode {
            WritingMode::HorizontalTb => PagePoint::horizontal(inline, start),
            WritingMode::VerticalRl => {
                let far = BlockOffset::zero().advanced_by(grid.size.block());
                let across = start.extent_to(far).checked_sub(depth)?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(across), inline)
            },
        };
        self.slot = end;
        Some(position)
    }
}
";

const TABLE_FLOW: &str = r"
impl<'a> DividableTable<'a> {
    #[must_use]
    pub const fn new(inline: InlineExtent, rows: &'a [BlockExtent]) -> Self {
        Self {
            inline,
            caption: &[],
            header: &[],
            rows,
            gap: None,
            repeat: false,
            both: false,
        }
    }

    #[must_use]
    pub const fn with_caption(mut self, lines: &'a [BlockExtent]) -> Self {
        self.caption = lines;
        self
    }

    #[must_use]
    pub const fn with_header(mut self, rows: &'a [BlockExtent]) -> Self {
        self.header = rows;
        self
    }

    #[must_use]
    pub const fn with_gap(mut self, gap: BlockExtent) -> Self {
        self.gap = Some(gap);
        self
    }

    #[must_use]
    pub const fn repeat_every_header(mut self) -> Self {
        self.repeat = true;
        self
    }

    #[must_use]
    pub const fn show_both_rules(mut self) -> Self {
        self.both = true;
        self
    }

    fn includes_header(self, first: bool, mode: WritingMode, page: usize) -> bool {
        !self.header.is_empty()
            && (first || self.repeat || mode == WritingMode::HorizontalTb || page % 2 == 0)
    }

    pub(super) const fn row_count(self) -> usize {
        self.rows.len()
    }

    pub(in crate::region) fn valid(self, limit: InlineExtent) -> bool {
        self.inline.is_positive()
            && self.inline <= limit
            && !self.rows.is_empty()
            && self.gap.is_none_or(|gap| !gap.is_negative())
            && self
                .rows
                .iter()
                .chain(self.caption)
                .chain(self.header)
                .all(|row| row.is_positive())
    }

    pub(in crate::region) fn fragment(
        self,
        cursor: PageCursor,
        start: usize,
        bottom: BlockExtent,
    ) -> Option<(TableFragment, PageCursor)> {
        let grid = cursor.grid;
        let initial = grid.position(cursor.mode, cursor.ordinal, cursor.slot)?;
        let caption = start == 0 && !self.caption.is_empty();
        let header = self.includes_header(start == 0, cursor.mode, initial.page());
        let gap = self.gap.unwrap_or(grid.line_gap);
        let room = cursor.table_room(gap, bottom)?;
        let mut free = room;
        if caption {
            free = reserve(free, self.caption)?;
        }
        if header {
            free = reserve(free, self.header)?;
        }
        let (count, rest) = data_rows(free, self.rows.get(start..)?)?;
        let end = start.checked_add(count)?;
        let depth = room.checked_sub(rest)?;
        let used = bottom.checked_sub(rest)?;
        let edge = bottom.checked_sub(room)?;
        let position = cursor.on_line(BlockOffset::zero().advanced_by(edge), depth)?;
        let slot = used.covering_cells(block_extent(grid.em), grid.line_gap)?;
        let trailing = self.both || end == self.rows.len();
        Some((
            TableFragment {
                position,
                rows: start..end,
                caption,
                header,
                depth,
                rules: (true, trailing),
            },
            PageCursor { slot, ..cursor },
        ))
    }
}

fn reserve(mut free: BlockExtent, lines: &[BlockExtent]) -> Option<BlockExtent> {
    for &line in lines {
        if line > free {
            return None;
        }
        free = free.checked_sub(line)?;
    }
    Some(free)
}

fn data_rows(mut free: BlockExtent, rows: &[BlockExtent]) -> Option<(usize, BlockExtent)> {
    let mut count = 0_usize;
    for &row in rows {
        if row > free {
            break;
        }
        free = free.checked_sub(row)?;
        count = count.checked_add(1)?;
    }
    (count != 0).then_some((count, free))
}

impl PageCursor {
    fn table_room(self, gap: BlockExtent, total: BlockExtent) -> Option<BlockExtent> {
        let grid = self.grid;
        if self.slot == 0_i32 {
            return Some(total);
        }
        let prior = block_extent(grid.em).grid_span(self.slot, grid.line_gap)?;
        total.checked_sub(prior)?.checked_sub(gap)
    }

    pub fn table(&mut self, table: DividableTable<'_>) -> Option<Vec<TableFragment>> {
        if !table.valid(self.grid.line_extent) {
            return None;
        }
        let mut cursor = self.available()?;
        let mut start = 0;
        let mut result = Vec::new();
        for _ in table.rows {
            let step = table.fragment(cursor, start, self.grid.size.block());
            let (part, after) = if step.is_none() && cursor.slot != 0_i32 {
                table.fragment(cursor.next_column()?, start, self.grid.size.block())?
            } else {
                step?
            };
            start = part.rows.end;
            result.push(part);
            if start == table.rows.len() {
                *self = after;
                return Some(result);
            }
            cursor = after.next_column()?;
        }
        None
    }
}
";

const ILLUSTRATION: &str = r#"
impl Illustration {
    #[must_use]
    pub const fn new(size: Size) -> Self {
        Self {
            size,
            inside: 2,
            outside: 1,
        }
    }

    pub const fn with_weight(mut self, inside: i32, outside: i32) -> Result<Self, InputError> {
        if inside <= 0_i32 || outside <= 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "illustration weights must be positive",
            ));
        }
        self.inside = inside;
        self.outside = outside;
        Ok(self)
    }

    #[must_use]
    pub const fn size(self) -> Size {
        self.size
    }

    #[must_use]
    pub fn wrap_measure(self, grid: PageGrid) -> Option<(InlineExtent, InlineExtent)> {
        self.wrap_with(grid, inline_extent(grid.em), 9)
    }

    #[must_use]
    pub fn wrap_with(
        self,
        grid: PageGrid,
        gap: InlineExtent,
        least: i32,
    ) -> Option<(InlineExtent, InlineExtent)> {
        if gap.is_negative() {
            return None;
        }
        let cell = inline_extent(grid.em);
        let lower = cell.grid_span(least, InlineExtent::zero())?;
        let room = grid.line_extent.checked_sub(self.size.inline())?;
        let (measure, _) = room.checked_sub(gap)?.whole_cells(cell)?;
        if measure < lower || measure.weighted(4)? <= grid.line_extent.weighted(1)? {
            return None;
        }
        Some((measure, room.checked_sub(measure)?))
    }

    #[must_use]
    pub fn position(self, grid: PageGrid, remaining: BlockExtent) -> Option<IllustrationPosition> {
        let depth = self.size.block();
        let capacity = grid.size.block();
        if remaining.is_negative()
            || remaining > capacity
            || depth > capacity
            || self.size.inline() > grid.line_extent
        {
            return None;
        }
        if depth <= remaining {
            return Some(IllustrationPosition::AfterReference);
        }
        let overflow = depth.checked_sub(remaining)?;
        if remaining.weighted(self.outside)? >= overflow.weighted(self.inside)? {
            Some(IllustrationPosition::ColumnFoot)
        } else {
            Some(IllustrationPosition::NextColumn)
        }
    }
}

impl Band {
    fn reserve(grid: PageGrid, item: Illustration, anchor: usize, lower: usize) -> Option<Self> {
        let Ok(count) = usize::try_from(grid.lines) else {
            return None;
        };
        let step = block_extent(grid.em);
        let occupied = item.size.block().covering_cells(step, grid.line_gap)?;
        let Ok(slots) = usize::try_from(occupied) else {
            return None;
        };
        let after = anchor.checked_add(1)?.max(lower);
        let last = after.checked_sub(1)?;
        let next = last
            .checked_div(count)?
            .checked_add(1)?
            .checked_mul(count)?;
        let Ok(free) = i32::try_from(next.checked_sub(after)?) else {
            return None;
        };
        let available = if free == 0_i32 {
            BlockExtent::zero()
        } else {
            step.grid_span(free, grid.line_gap)?
        };
        let mut placement = item.position(grid, available)?;
        let first = match placement {
            IllustrationPosition::AfterReference => after,
            IllustrationPosition::ColumnFoot if next.checked_sub(slots)? >= lower => {
                next.checked_sub(slots)?
            },
            IllustrationPosition::ColumnFoot | IllustrationPosition::NextColumn => {
                placement = IllustrationPosition::NextColumn;
                next
            },
        };
        Some(Self {
            first,
            end: first.checked_add(slots)?,
            placement,
        })
    }
    fn offset(&self, grid: PageGrid, size: Size) -> Option<BlockExtent> {
        let depth = size.block();
        match self.placement {
            IllustrationPosition::ColumnFoot => grid.size.block().checked_sub(depth),
            IllustrationPosition::NextColumn => Some(BlockExtent::zero()),
            IllustrationPosition::AfterReference => {
                let cell = block_extent(grid.em);
                let Ok(n) = i32::try_from(self.end.checked_sub(self.first)?) else {
                    return None;
                };
                let extra = cell.grid_span(n, grid.line_gap)?.checked_sub(depth)?;
                let (_, slot) = grid.slot_address(self.first)?;
                let start = cell.grid_origin(slot, grid.lines, grid.line_gap)?;
                let centered = start.advanced_by(extra.checked_sub(extra.half_rounded_up())?);
                Some(BlockOffset::zero().extent_to(centered))
            },
        }
    }

    fn position(&self, grid: PageGrid, mode: WritingMode, size: Size) -> Option<PagePosition> {
        let mut position = grid.slot_position(mode, self.first)?;
        let inset = grid.line_extent.checked_sub(size.inline())?;
        let half = inset.checked_sub(inset.half_rounded_up())?;
        let inline = grid
            .column_origin(position.column, position.left)?
            .advanced_by(half);
        let block = self.offset(grid, size)?;
        position.origin = match mode {
            WritingMode::HorizontalTb => {
                PagePoint::horizontal(inline, BlockOffset::zero().advanced_by(block))
            },
            WritingMode::VerticalRl => {
                let reverse = grid
                    .size
                    .block()
                    .checked_sub(block)?
                    .checked_sub(size.block())?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(reverse), inline)
            },
        };
        Some(position)
    }
}

impl Placement {
    fn text(&mut self, grid: PageGrid, mode: WritingMode, until: usize) -> Option<()> {
        for line in self.line..until {
            let position = grid.slot_position(mode, self.slot)?;
            self.rows.push(IllustratedRow::Text { line, position });
            self.line = line.checked_add(1)?;
            self.slot = self.slot.checked_add(1)?;
        }
        Some(())
    }
}

impl PageGrid {
    fn insert_illustrations(
        self,
        mode: WritingMode,
        count: usize,
        figures: &[(usize, Illustration)],
    ) -> Option<Vec<IllustratedRow>> {
        let mut placed = Placement {
            rows: Vec::new(),
            line: 0,
            slot: 0,
        };
        for (index, &(anchor, item)) in figures.iter().enumerate() {
            let reserved = placed.slot.checked_sub(placed.line)?;
            let reference = anchor.checked_add(reserved)?;
            let band = Band::reserve(self, item, reference, placed.slot)?;
            let before = band.first.checked_sub(reserved)?.min(count);
            placed.text(self, mode, before)?;
            let position = band.position(self, mode, item.size)?;
            placed.rows.push(IllustratedRow::Figure {
                index,
                position,
                placement: band.placement,
            });
            placed.slot = band.end;
        }
        placed.text(self, mode, count)?;
        Some(placed.rows)
    }
}
"#;

const PAGE_UNITS: &str = r"
impl<A: Axis> Extent<A> {
    #[must_use]
    pub const fn is_positive(self) -> bool {
        self.units > 0
    }

    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.units < 0
    }

    pub(crate) fn covering_cells(self, cell: Self, gap: Self) -> Option<i32> {
        if !self.is_positive() || !cell.is_positive() || gap.is_negative() {
            return None;
        }
        let spacing = i64::from(gap.units);
        let last = i64::from(self.units).checked_add(spacing)?.checked_sub(1)?;
        let step = i64::from(cell.units).checked_add(spacing)?;
        let Ok(cells) = i32::try_from(last.checked_div(step)?.checked_add(1)?) else {
            return None;
        };
        Some(cells)
    }

    #[must_use]
    pub const fn checked_sub(self, other: Self) -> Option<Self> {
        match self.units.checked_sub(other.units) {
            Some(units) => Some(Self::from_units(units)),
            None => None,
        }
    }

    #[must_use]
    pub const fn half_rounded_up(self) -> Self {
        const HALVES_PER_WHOLE: i32 = 2;
        let half = match self.units.checked_div(HALVES_PER_WHOLE) {
            Some(value) => value,
            None => 0_i32,
        };
        let remainder = match self.units.checked_rem(HALVES_PER_WHOLE) {
            Some(value) => value,
            None => 0_i32,
        };
        Self::from_units(half.saturating_add(remainder))
    }
}
";

const NOTE_SIZE: &str = r#"
impl Size {
    pub const fn new(inline: InlineExtent, block: BlockExtent) -> Result<Self, InputError> {
        if !inline.is_positive() || !block.is_positive() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "sizes must be positive i32 values",
            ));
        }
        Ok(Self { inline, block })
    }

    pub const fn square(size: i32) -> Result<Self, InputError> {
        Self::new(
            InlineExtent::from_units(size),
            BlockExtent::from_units(size),
        )
    }

    #[must_use]
    pub const fn inline(self) -> InlineExtent {
        self.inline
    }

    #[must_use]
    pub const fn block(self) -> BlockExtent {
        self.block
    }
}
"#;

const NOTES: &str = r"
impl PageGrid {
    pub(in crate::region) fn left_notes(
        self,
        ordinal: usize,
        lines: &[FootnoteLine],
        shift: BlockExtent,
    ) -> Option<Vec<FootnotePlacement>> {
        let mut position = self.position(WritingMode::VerticalRl, ordinal, 0)?;
        let inline =
            self.column_origin(position.column, position.left)?;
        let mut rows = Vec::with_capacity(lines.len());
        let mut left = BlockOffset::zero().advanced_by(shift);
        for (index, note) in lines.iter().enumerate().rev() {
            let (_, inset) = self.footnote_measure(note.cell)?;
            position.origin = PagePoint::vertical(left, inline.advanced_by(inset));
            position.line_depth = note.depth;
            left = left
                .advanced_by(note.depth)
                .advanced_by(note.depth.half_rounded_up());
            let rule = (index == 0)
                .then(|| PagePoint::vertical(left.advanced_by(block_extent(1)), inline));
            rows.push(FootnotePlacement::Note {
                index,
                position,
                rule,
            });
        }
        rows.reverse();
        Some(rows)
    }
    pub(in crate::region) fn bottom_notes(
        self,
        ordinal: usize,
        notes: &[FootnoteLine],
    ) -> Option<Vec<FootnotePlacement>> {
        let mut rows = Vec::with_capacity(notes.len());
        let position = self.position(WritingMode::HorizontalTb, ordinal, 0)?;
        let inline = self.column_origin(position.column, position.left)?;
        let text = Text {
            grid: self,
            body: &[],
            notes,
        };
        text.set_notes((position, inline), 0..notes.len(), &mut rows)?;
        Some(rows)
    }
    pub fn place_footnotes(
        self,
        body: &[FlowLine],
        notes: &[FootnoteLine],
    ) -> Result<Vec<FootnotePlacement>, InputError> {
        if !notes.is_sorted_by_key(|note| note.anchor)
            || notes.last().is_some_and(|note| note.anchor >= body.len())
        {
            return Err(invalid());
        }
        let text = Text {
            grid: self,
            body,
            notes,
        };
        let mut rows = Vec::new();
        let mut progress = Progress::default();
        let mut ordinal = 0_usize;
        while progress != text.end() {
            progress = text
                .column(ordinal, progress, &mut rows)
                .filter(|next| *next != progress)
                .ok_or_else(invalid)?;
            ordinal = ordinal.checked_add(1).ok_or_else(invalid)?;
        }
        Ok(rows)
    }
}
impl FootnoteLine {
    pub const fn new(
        anchor: usize,
        cell: InlineExtent,
        depth: BlockExtent,
    ) -> Result<Self, InputError> {
        if !cell.is_positive() || !depth.is_positive() {
            return Err(invalid());
        }
        Ok(Self {
            anchor,
            cell,
            depth,
        })
    }

    #[must_use]
    pub fn fits_column(self, grid: PageGrid) -> bool {
        self.cell <= grid.line_extent && self.take(grid.size.block(), true).is_some()
    }

    pub(in crate::region) fn take(self, free: BlockExtent, first: bool) -> Option<BlockExtent> {
        let available = free.checked_sub(self.depth)?;
        let mut remaining = available.checked_sub(self.depth.half_rounded_up())?;
        if first {
            remaining = remaining.checked_sub(block_extent(2))?;
        }
        (!remaining.is_negative()).then_some(remaining)
    }
}

impl Text<'_> {
    const fn end(&self) -> Progress {
        Progress {
            body: self.body.len(),
            notes: self.notes.len(),
        }
    }

    const fn body_size(&self, line: &FlowLine) -> BlockExtent {
        line.block_extent().max(block_extent(self.grid.em))
    }

    fn fill(&self, start: Progress) -> Option<Progress> {
        let mut at = start;
        let mut free = self.grid.size.block();
        let bodies = self.body.len().checked_sub(start.body)?;
        let notes = self.notes.len().checked_sub(start.notes)?;
        for _ in 0..bodies.checked_add(notes)? {
            let first = start.notes == at.notes;
            if let Some(note) = self
                .notes
                .get(at.notes)
                .filter(|note| note.anchor < at.body)
            {
                let space = if first && at.body != start.body {
                    free.checked_sub(self.grid.line_gap)?
                } else {
                    free
                };
                let Some(left) = note.take(space, first) else {
                    break;
                };
                free = left;
                at.notes = at.notes.checked_add(1)?;
            } else {
                let line = self.body.get(at.body)?;
                if at.body != start.body && line.starts_region() {
                    break;
                }
                let space = if at == start {
                    free
                } else {
                    free.checked_sub(self.grid.line_gap)?
                };
                let Some(left) = space.checked_sub(self.body_size(line)) else {
                    break;
                };
                if left.is_negative() {
                    break;
                }
                free = left;
                at.body = at.body.checked_add(1)?;
            }
        }
        (at != start).then_some(at)
    }
    fn column(
        &self,
        ordinal: usize,
        start: Progress,
        rows: &mut Vec<FootnotePlacement>,
    ) -> Option<Progress> {
        let end = self.fill(start)?;
        let grid = self.grid;
        let mut position = grid.position(WritingMode::HorizontalTb, ordinal, 0)?;
        let inline = grid.column_origin(position.column, position.left)?;
        let mut top = BlockOffset::zero();
        for index in start.body..end.body {
            if index != start.body {
                top = top.advanced_by(grid.line_gap);
            }
            position.origin = PagePoint::horizontal(inline, top);
            rows.push(FootnotePlacement::Body { index, position });
            top = top.advanced_by(self.body_size(self.body.get(index)?));
        }
        self.set_notes((position, inline), start.notes..end.notes, rows)?;
        Some(end)
    }

    fn set_notes(
        &self,
        (mut position, inline): (PagePosition, InlineOffset),
        indices: core::ops::Range<usize>,
        rows: &mut Vec<FootnotePlacement>,
    ) -> Option<()> {
        let first = indices.start;
        let mut bottom = BlockOffset::zero().advanced_by(self.grid.size.block());
        let from = rows.len();
        for index in indices.rev() {
            let note = self.notes.get(index)?;
            let (_, inset) = self.grid.footnote_measure(note.cell)?;
            bottom = bottom.retreated_by(note.depth);
            position.origin = PagePoint::horizontal(inline.advanced_by(inset), bottom);
            bottom = bottom.retreated_by(note.depth.half_rounded_up());
            let rule = (index == first)
                .then(|| PagePoint::horizontal(inline, bottom.retreated_by(block_extent(2))));
            rows.push(FootnotePlacement::Note {
                index,
                position,
                rule,
            });
        }
        rows.get_mut(from..)?.reverse();
        Some(())
    }
}
";

const TABLE_PLAN: &str = r"
impl Table {
    fn measured(&self) -> DividableTable<'_> {
        DividableTable {
            inline: self.inline,
            caption: &self.caption,
            header: &self.header,
            rows: &self.rows,
            gap: self.gap,
            repeat: self.repeat,
            both: self.both,
        }
    }
}

pub(crate) struct PlacedTables {
    pub(crate) after: PageSlot,
    pub(crate) remaining: Option<BlockExtent>,
    pub(crate) parts: Vec<(usize, TableFragment)>,
    pub(crate) closed: Vec<PageSlot>,
    pub(crate) slack: u128,
    pub(crate) rows: usize,
}

impl PlacedTables {
    fn advance(&mut self, plan: &PagePlan, spans: &SpanColumns) -> Option<()> {
        if self.after.used == 0_i32 && self.remaining.is_none() {
            return None;
        }
        let (next, cost) = spans.carry(plan, self.after, self.remaining)?;
        self.slack = self.slack.checked_add(cost)?;
        if plan.has_sidenotes() {
            self.closed.push(self.after);
        }
        self.after = next;
        self.remaining = None;
        Some(())
    }

    fn step(
        &self,
        grid: PageGrid,
        mode: WritingMode,
        table: (DividableTable<'_>, usize),
    ) -> Option<(TableFragment, PageSlot)> {
        let cursor = PageCursor::resume(grid, mode, self.after);
        let bottom = match self.remaining {
            Some(space) => space.checked_sub(grid.line_gap())?,
            None => grid.size().block(),
        };
        let (part, after) = table.0.fragment(cursor, table.1, bottom)?;
        Some((part, after.slot()))
    }

    fn insert(
        &mut self,
        plan: &PagePlan,
        (mode, spans): (WritingMode, &SpanColumns),
        source: &Table,
    ) -> Option<()> {
        let table = source.measured();
        let mut row = 0;
        self.rows = self.rows.checked_add(source.rows.len())?;
        let mut attempts = 0..spans.placement_attempts(source.rows.len())?;
        while row < source.rows.len() {
            attempts.next()?;
            let Some((part, after)) = self.step(plan.grid, mode, (table, row)) else {
                self.advance(plan, spans)?;
                continue;
            };
            row = part.rows().end;
            self.after = after;
            self.parts.push((source.id, part));
            if row < source.rows.len() {
                self.advance(plan, spans)?;
            }
        }
        Some(())
    }
}

impl PagePlan {
    #[must_use]
    pub fn with_table(mut self, paragraph: usize, byte: usize, table: DividableTable<'_>) -> Self {
        let mark = (paragraph, byte);
        let record = Table {
            mark,
            id: self.tables.len(),
            inline: table.inline,
            rows: table.rows.to_vec(),
            caption: table.caption.to_vec(),
            header: table.header.to_vec(),
            gap: table.gap,
            repeat: table.repeat,
            both: table.both,
        };
        let index = self.tables.partition_point(|t| t.mark <= mark);
        self.tables.insert(index, record);
        self
    }

    pub(crate) fn check_tables<'a>(
        &self,
        source: impl Fn(usize) -> Option<(&'a ShapedText, WritingMode)>,
    ) -> Result<(), (usize, PageError)> {
        self.tables
            .iter()
            .filter_map(|table| match self.check_table(table, &source) {
                Ok(()) => None,
                Err(error) => Some((table.id, error)),
            })
            .min_by_key(|(id, _)| *id)
            .map_or(Ok(()), Err)
    }

    fn check_table<'a>(
        &self,
        table: &Table,
        source: impl Fn(usize) -> Option<(&'a ShapedText, WritingMode)>,
    ) -> Result<(), PageError> {
        let (block, byte) = table.mark;
        let Some((text, mode)) = source(block) else {
            return Err(PageError::InvalidTableAnchor);
        };
        if self.heading(block).is_some()
            || text
                .clusters()
                .binary_search_by_key(&byte, |c| c.range().start)
                .is_err()
        {
            return Err(PageError::InvalidTableAnchor);
        }
        let measured = table.measured();
        let limit = self.grid.size().block();
        if !measured.valid(self.grid.line_extent())
            || table.rows.iter().any(|&row| row > limit)
            || measured
                .fragment(PageCursor::new(self.grid, mode), 0, limit)
                .is_none()
        {
            return Err(PageError::TableDoesNotFit);
        }
        Ok(())
    }

    pub(crate) fn has_table(&self, range: &Range<(usize, usize)>) -> bool {
        self.tables
            .get(
                self.tables
                    .partition_point(|table| table.mark < range.start),
            )
            .is_some_and(|table| table.mark < range.end)
    }

    pub(crate) fn place_tables(
        &self,
        from: (PageSlot, Option<BlockExtent>),
        geometry: (WritingMode, &SpanColumns),
        range: Range<(usize, usize)>,
    ) -> Result<PlacedTables, (usize, usize)> {
        let mut placed = PlacedTables {
            after: from.0,
            remaining: from.1,
            parts: Vec::new(),
            closed: Vec::new(),
            slack: 0,
            rows: 0,
        };
        let start = self.tables.partition_point(|t| t.mark < range.start);
        for table in self
            .tables
            .iter()
            .skip(start)
            .take_while(|t| t.mark < range.end)
        {
            placed
                .insert(self, geometry, table)
                .ok_or((table.mark.1, table.id))?;
        }
        Ok(placed)
    }
}
";

const RESERVE_NOTES: &str = r#"
impl PagePlan {
    pub fn with_footnote(
        self,
        paragraph: usize,
        byte: usize,
        lines: &[(InlineExtent, BlockExtent)],
    ) -> Result<Self, InputError> {
        self.with_note((paragraph, byte), lines, false)
    }

    pub fn with_sidenote(
        self,
        paragraph: usize,
        byte: usize,
        lines: &[(InlineExtent, BlockExtent)],
    ) -> Result<Self, InputError> {
        self.with_note((paragraph, byte), lines, true)
    }

    fn with_note(
        mut self,
        mark: (usize, usize),
        lines: &[(InlineExtent, BlockExtent)],
        side: bool,
    ) -> Result<Self, InputError> {
        if lines.is_empty() {
            return Err(InputError::new(
                InputErrorCode::EmptyConstruct,
                None,
                "a note requires at least one line",
            ));
        }
        let id = self.notes.len();
        let lines = lines
            .iter()
            .map(|&(cell, depth)| FootnoteLine::new(id, cell, depth))
            .collect::<Result<_, _>>()?;
        let index = self.notes.partition_point(|n| n.mark <= mark);
        self.notes.insert(
            index,
            Note {
                mark,
                id,
                side,
                lines,
            },
        );
        Ok(self)
    }

    pub(crate) fn check_notes<'a>(
        &self,
        source: impl Fn(usize) -> Option<(&'a ShapedText, WritingMode)>,
    ) -> Result<(), PageError> {
        for note in &self.notes {
            let (block, byte) = note.mark;
            let Some((text, mode)) = source(block) else {
                return Err(PageError::InvalidFootnoteAnchor);
            };
            if self.heading(block).is_some()
                || text
                    .clusters()
                    .binary_search_by_key(&byte, |c| c.range().start)
                    .is_err()
            {
                return Err(PageError::InvalidFootnoteAnchor);
            }
            if (mode != WritingMode::HorizontalTb) != note.side
                || !note.lines.iter().all(|line| line.fits_column(self.grid))
            {
                return Err(PageError::NoPlacement);
            }
        }
        Ok(())
    }

    pub(super) fn occupied(&self, at: PageSlot) -> Option<BlockExtent> {
        if at.used == 0_i32 {
            return Some(BlockExtent::zero());
        }
        block_extent(self.grid.em()).grid_span(at.used, self.grid.line_gap())
    }

    pub(super) const fn available(
        &self,
        at: PageSlot,
        remaining: Option<BlockExtent>,
    ) -> Option<BlockExtent> {
        match remaining {
            None => Some(self.grid.size().block()),
            Some(space) if at.used == 0_i32 => Some(space),
            Some(space) => space.checked_sub(self.grid.line_gap()),
        }
    }

    pub(crate) fn above_notes(
        &self,
        at: PageSlot,
        remaining: Option<BlockExtent>,
        heading: bool,
    ) -> bool {
        let Some(edge) = self.available(at, remaining) else {
            return false;
        };
        let Some(occupied) = self.occupied(at) else {
            return false;
        };
        occupied < edge || (occupied == edge && (!heading || remaining.is_none()))
    }

    fn insert_note_line(
        &self,
        out: &mut ReleasedNotes,
        (position, line): (NoteRow, FootnoteLine),
        spans: &SpanColumns,
    ) -> Option<()> {
        let full = self.grid.size().block();
        for _ in 0..spans.placement_attempts(1)? {
            let before = out.remaining.unwrap_or(full);
            if let Some(left) = line
                .take(before, out.remaining.is_none())
                .filter(|&left| self.above_notes(out.at, Some(left), false))
            {
                out.remaining = Some(left);
                out.placed.push(NoteRow {
                    ordinal: out.at.ordinal,
                    ..position
                });
                return Some(());
            }
            if out.at.used == 0_i32 && out.remaining.is_none() {
                return None;
            }
            let (next, cost) = spans.carry(self, out.at, out.remaining)?;
            out.slack = out.slack.checked_add(cost)?;
            out.at = next;
            out.remaining = None;
        }
        None
    }

    pub(crate) fn reserve_notes(
        &self,
        (at, remaining): (PageSlot, Option<BlockExtent>),
        spans: &SpanColumns,
        range: Range<(usize, usize)>,
    ) -> Option<ReleasedNotes> {
        let mut out = ReleasedNotes {
            at,
            remaining,
            placed: Vec::new(),
            slack: 0,
        };
        let start = self.notes.partition_point(|n| n.mark < range.start);
        for (note, item) in self
            .notes
            .iter()
            .enumerate()
            .skip(start)
            .take_while(|(_, n)| n.mark < range.end)
        {
            for (row, &line) in item.lines.iter().enumerate() {
                let position = NoteRow {
                    ordinal: out.at.ordinal,
                    note,
                    row,
                };
                self.insert_note_line(&mut out, (position, line), spans)?;
            }
        }
        Some(out)
    }

    pub(crate) fn has_sidenotes(&self) -> bool {
        self.notes.first().is_some_and(|n| n.side)
    }

    fn next_side(&self, row: NoteRow) -> Option<NoteRow> {
        let next = row.row.checked_add(1)?;
        if next < self.notes.get(row.note)?.lines.len() {
            Some(NoteRow { row: next, ..row })
        } else {
            Some(NoteRow {
                note: row.note.checked_add(1)?,
                row: 0,
                ..row
            })
        }
    }

    fn side_prefix(
        &self,
        rows: &mut Vec<NoteRow>,
        (mut first, stop): (NoteRow, usize),
        (at, remaining): (PageSlot, &mut Option<BlockExtent>),
    ) -> Option<NoteRow> {
        while first.note < stop {
            let line = self.notes.get(first.note)?.lines.get(first.row)?;
            let free = remaining.unwrap_or(self.grid.size().block());
            let Some(left) = line.take(free, remaining.is_none()) else {
                return Some(first);
            };
            if !self.above_notes(at, Some(left), false) {
                return Some(first);
            }
            *remaining = Some(left);
            rows.push(first);
            first = self.next_side(first)?;
        }
        Some(first)
    }

    pub(crate) fn release_sidenotes(
        &self,
        rows: &mut Vec<NoteRow>,
        (at, remaining, closed): (PageSlot, &mut Option<BlockExtent>, &[PageSlot]),
        (range, carry): (Range<(usize, usize)>, &mut Option<NoteRow>),
    ) -> Option<()> {
        let stop = self.notes.partition_point(|n| n.mark < range.end);
        let mut first = if let Some(waiting) = carry.take() {
            waiting
        } else {
            let note = self.notes.partition_point(|n| n.mark < range.start);
            if note == stop {
                return Some(());
            }
            NoteRow {
                ordinal: self.grid.sidenote_column(at.ordinal)?,
                note,
                row: 0,
            }
        };
        while first.ordinal <= at.ordinal {
            let next = if first.ordinal == at.ordinal {
                self.side_prefix(rows, (first, stop), (at, remaining))?
            } else {
                let index = closed.partition_point(|slot| slot.ordinal < first.ordinal);
                let used = closed
                    .get(index)
                    .filter(|slot| slot.ordinal == first.ordinal)
                    .map_or(0_i32, |slot| slot.used);
                let prior = PageSlot {
                    ordinal: first.ordinal,
                    used,
                };
                self.side_prefix(rows, (first, stop), (prior, &mut None))?
            };
            if next.note == stop {
                return Some(());
            }
            first = NoteRow {
                ordinal: self
                    .grid
                    .sidenote_column(first.ordinal.checked_add(1)?)
                    .filter(|ordinal| *ordinal > first.ordinal)?,
                ..next
            };
        }
        *carry = Some(first);
        Some(())
    }

    pub(crate) fn finish_sidenotes(
        &self,
        mut first: NoteRow,
        rows: &mut Vec<NoteRow>,
    ) -> Option<()> {
        let full = self.grid.size().block();
        let mut remaining = None;
        while first.note < self.notes.len() {
            let line = self.notes.get(first.note)?.lines.get(first.row)?;
            let left =
                if let Some(value) = line.take(remaining.unwrap_or(full), remaining.is_none()) {
                    value
                } else {
                    first.ordinal = self.grid.sidenote_column(first.ordinal.checked_add(1)?)?;
                    line.take(full, true)?
                };
            remaining = Some(left);
            rows.push(first);
            first = self.next_side(first)?;
        }
        Some(())
    }

    fn side_space(&self, at: PageSlot, remaining: BlockExtent) -> Option<BlockExtent> {
        let free = self.available(at, Some(remaining))?;
        let shift = free.checked_sub(self.occupied(at)?)?;
        (!shift.is_negative()).then_some(shift)
    }

    fn side_overflow(&self, at: usize) -> Option<usize> {
        let Ok(columns) = usize::try_from(self.grid.columns()) else {
            return None;
        };
        at.checked_div(columns)?
            .checked_add(1)?
            .checked_mul(columns)
    }

    pub(crate) fn end_sidenotes(
        &self,
        (mut at, room): (PageSlot, &mut Option<BlockExtent>),
        (mut pending, block): (Option<NoteRow>, usize),
        (rows, offsets): (&mut Vec<NoteRow>, &mut Vec<(usize, BlockExtent)>),
    ) -> Option<(PageSlot, u128)> {
        let stop = self.notes.partition_point(|n| n.mark.0 <= block);
        let initial = at;
        let mut remaining = *room;
        let mut cost = 0_u128;
        loop {
            if let Some(mut first) = pending {
                if first.note >= stop {
                    return None;
                }
                first.ordinal = at.ordinal;
                let next = self.side_prefix(rows, (first, stop), (at, &mut remaining))?;
                if at != initial && next == first {
                    return None;
                }
                pending = (next.note < stop).then_some(next);
            }
            if let Some(free) = remaining {
                offsets.push((at.ordinal, self.side_space(at, free)?));
            }
            if at == initial && pending.is_none() {
                *room = remaining;
                return Some((at, 0));
            }
            cost = cost.checked_add(self.break_cost(at, 0, remaining)?)?;
            let Some(_) = pending else {
                at.used = self.grid.lines_per_column();
                return Some((at, cost));
            };
            let ordinal = if at == initial {
                self.side_overflow(at.ordinal)?
            } else {
                at.ordinal.checked_add(1)?
            };
            at = PageSlot { ordinal, used: 0 };
            remaining = None;
        }
    }

    pub(crate) fn place_notes(
        &self,
        placed: &[NoteRow],
        offsets: &[(usize, BlockExtent)],
        pages: &mut [PageLayout],
    ) -> Option<()> {
        for group in placed.chunk_by(|a, b| a.ordinal == b.ordinal) {
            let lines = group
                .iter()
                .map(|n| self.notes.get(n.note)?.lines.get(n.row).copied())
                .collect::<Option<Vec<_>>>()?;
            let at = group.first()?.ordinal;
            let rows = if self.has_sidenotes() {
                let shift = match offsets.binary_search_by_key(&at, |&(n, _)| n) {
                    Ok(i) => offsets.get(i)?.1,
                    Err(_) => BlockExtent::zero(),
                };
                self.grid.left_notes(at, &lines, shift)?
            } else {
                self.grid.bottom_notes(at, &lines)?
            };
            if group.len() != rows.len() {
                return None;
            }
            for (address, part) in group.iter().zip(rows) {
                let FootnotePlacement::Note { position, rule, .. } = part else {
                    return None;
                };
                let source = self.notes.get(address.note)?;
                let page = pages.get_mut(source.mark.0)?;
                let notes = if source.side {
                    &mut page.sidenotes
                } else {
                    &mut page.footnotes
                };
                notes.push(Registered {
                    index: source.id,
                    item: FootnotePlacement::Note {
                        index: address.row,
                        position,
                        rule,
                    },
                });
            }
        }
        Some(())
    }
}
"#;

const BLANK_LINES: &str = r"
impl PagePlan {
    #[must_use]
    pub const fn new(grid: PageGrid) -> Self {
        Self {
            grid,
            bands: Vec::new(),
            notes: Vec::new(),
            relative: Vec::new(),
            tables: Vec::new(),
            endnotes: BTreeMap::new(),
            headings: BTreeMap::new(),
            spans: BTreeMap::new(),
            inline_headings: BTreeMap::new(),
            illustrations: Vec::new(),
            orphan: 1,
            widow: 1,
            keep_blanks: false,
        }
    }

    #[must_use]
    pub const fn with_blank_lines(mut self) -> Self {
        self.keep_blanks = true;
        self
    }

    pub(crate) const fn ends_paragraph(&self, start: usize, last: usize, empty: bool) -> bool {
        start == last || (empty && !self.keep_blanks)
    }
}
";

const CLOSING: &str = r"
impl PagePlan {
    pub(crate) fn close_columns(&self, blocks: &mut [PageLayout]) -> Option<()> {
        if self.grid.columns() == 1_i32
            || (self.orphan, self.widow) != (1, 1)
            || !self.bands.is_empty()
            || !self.inline_headings.is_empty()
            || !self.endnotes.is_empty()
            || !self.illustrations.is_empty()
            || !self.relative.is_empty()
            || !self.notes.is_empty()
            || !self.tables.is_empty()
        {
            return Some(());
        }
        let mut start = 0;
        let mut protected = 0;
        for (&index, heading) in &self.headings {
            let spanning = self.spanning(index);
            let full = spanning.is_some_and(|s| s.columns() == self.grid.columns())
                && blocks
                    .get(index)?
                    .first
                    .is_some_and(|(_, slot)| slot.used == 0_i32);
            if full
                || matches!(
                    heading.start(),
                    super::HeadingStart::Page
                        | super::HeadingStart::Recto
                        | super::HeadingStart::Verso
                )
            {
                self.close_run(blocks.get_mut(start..index)?, protected)?;
            }
            if spanning.is_some() {
                protected = blocks.get(index)?.positions.first()?.page();
            }
            start = index.checked_add(1)?;
        }
        self.close_run(blocks.get_mut(start..)?, protected)
    }

    fn close_run(&self, blocks: &mut [PageLayout], protected: usize) -> Option<()> {
        let Some((mode, mut start)) = blocks.iter().find_map(|block| block.first) else {
            return Some(());
        };
        if blocks.iter().any(|block| {
            block.first.is_some_and(|(writing, _)| writing != mode)
                || block.max_reserved > block_extent(self.grid.em())
        }) {
            return Some(());
        }
        let Ok(columns) = usize::try_from(self.grid.columns()) else {
            return None;
        };
        let first = protected.checked_mul(columns)?;
        if start.ordinal < first {
            start = PageSlot {
                ordinal: first,
                used: 0,
            };
        }
        let count = blocks
            .iter()
            .flat_map(|block| &block.positions)
            .filter(|p| p.page() > protected)
            .try_fold(0_usize, |n, _| n.checked_add(1))?;
        let cursor = PageCursor::resume(self.grid, mode, start);
        for (index, position) in blocks
            .iter_mut()
            .flat_map(|block| &mut block.positions)
            .filter(|p| p.page() > protected)
            .enumerate()
        {
            *position = cursor
                .closing_line(index, count)?
                .with_interlinear(position.interlinear_before());
        }
        Some(())
    }
}
";

const REGION_BREAKS: &str = r"
/// Charge for a short paragraph fragment on either side of an optional region break.
/// A requested break or a change of paragraph costs nothing.
fn break_penalty(lines: &[FlowLine], orphan: u16, widow: u16, at: usize) -> u128 {
    let (Some(before), Some(after)) = (lines.get(..at), lines.get(at)) else {
        return 0;
    };
    let Some(previous) = before.last() else {
        return 0;
    };
    if after.starts_region || previous.paragraph != after.paragraph {
        return 0;
    }
    let head_lines = before
        .iter()
        .rev()
        .take_while(|line| line.paragraph == previous.paragraph)
        .count();
    let orphan = if head_lines < usize::from(orphan) {
        BREAK_PENALTY
    } else {
        0
    };
    let tail = lines
        .iter()
        .skip(at)
        .take_while(|line| line.paragraph == after.paragraph)
        .count();
    let widow = if tail < usize::from(widow) {
        BREAK_PENALTY
    } else {
        0
    };
    crate::axis::clamped_demerits(orphan, widow)
}

fn lowest_start(lines: &[FlowLine], end: usize) -> usize {
    lines
        .iter()
        .take(end)
        .rposition(FlowLine::starts_region)
        .unwrap_or_default()
}
";

const LINE_PLAN: &str = r"
struct ColumnMeasure<B> {
    grid: PageGrid,
    bands: B,
}

impl<'a, B: IntoIterator<Item = &'a Band> + Copy> ColumnMeasure<B> {
    fn fit(&self, at: PageSlot, depth: BlockExtent) -> Option<(PageSlot, InlineExtent)> {
        let count = depth.covering_cells(block_extent(self.grid.em()), self.grid.line_gap())?;
        let used = at.used.checked_add(count)?;
        if used > self.grid.lines_per_column() {
            return None;
        }
        let mut measure = self.grid.line_extent();
        for band in self.bands {
            if band.ordinal == at.ordinal && band.slots.start < used && at.used < band.slots.end {
                measure = measure.min(band.measure);
            }
        }
        Some((PageSlot { used, ..at }, measure))
    }
}

impl PagePlan {
    pub(crate) fn position(
        &self,
        slot: PageSlot,
        mode: WritingMode,
        inset: InlineExtent,
    ) -> Option<PagePosition> {
        self.grid
            .locate(mode, slot, (inset, block_extent(self.grid.em())))
    }

    fn column_measure(&self) -> ColumnMeasure<&[Band]> {
        ColumnMeasure {
            grid: self.grid,
            bands: &self.bands,
        }
    }

    pub(crate) fn fit(&self, at: PageSlot, depth: BlockExtent) -> Option<(PageSlot, InlineExtent)> {
        self.column_measure().fit(at, depth)
    }
}
";

const TABLE_ROW: &str = r#"
fn fragment_row(
    table: &TableInput<'_>,
    part: &jlreq_core::TableFragment,
    previous: Option<[usize; 2]>,
    next: Option<[usize; 2]>,
) -> Value {
    let mark = &table.mark;
    let range = part.rows();
    json!({"block_id":mark.id,"table":{
        "anchor":{"block_id":mark.target,"offset":mark.byte},
        "size":{"inline":table.inline,"block":part.depth().units()},
        "rows":[range.start,range.end],
        "caption":part.has_caption(),"header":part.has_header(),
        "leading_rule":part.leading_rule(),"trailing_rule":part.trailing_rule(),
        "previous":previous,"next":next
    }})
}
"#;

const NOTE_ROWS: &str = r#"
struct Fragment<'a> {
    note: &'a NoteInput<'a>,
    anchor: usize,
    model: FootnoteLine,
    size: (InlineExtent, BlockExtent),
    line: Value,
    leading: bool,
    trailing: bool,
}

struct ParallelPart<'a> {
    note: &'a NoteInput<'a>,
    anchor: usize,
    depth: BlockExtent,
    line: Value,
    leading: bool,
}

#[derive(Default)]
struct Contents<'a> {
    notes: Vec<Fragment<'a>>,
    parallel: Vec<ParallelPart<'a>>,
    reports: Vec<Value>,
}

fn refusal(id: &str, code: &str, range: std::ops::Range<usize>) -> Value {
    json!({"refusal":{"block_id":id,"code":code,"range":[range.start,range.end]}})
}

impl<'a> Contents<'a> {
    fn collect_at(
        &mut self,
        input: &'a LayoutDocument<'a>,
        indexes: &BTreeMap<&str, usize>,
    ) -> Result<Option<Value>, RunError> {
        for mark in &input.notes {
            let id = mark.id;
            let text = &mark.paragraph;
            let layout = match compose_block(text) {
                Ok(value) => value,
                Err(Unanswered::Refused { code, range }) => {
                    return Ok(Some(refusal(id, code, range)));
                },
                Err(Unanswered::Invalid(error)) => return Err(error.into()),
            };
            let mut response = layout_json(&layout);
            let reports = response
                .get("diagnostics")
                .and_then(Value::as_array)
                .ok_or("missing diagnostics")?;
            self.reports.extend(
                reports
                    .iter()
                    .map(|report| json!({"block_id":id,"diagnostic":report})),
            );
            let lines = response
                .get_mut("lines")
                .and_then(Value::as_array_mut)
                .ok_or("missing rows")?;
            if lines.len() != layout.lines().len() {
                return Err("incomplete layout".into());
            }
            for (row, line) in layout.lines().iter().zip(lines.iter_mut()) {
                let value = line.take();
                let anchor = *indexes
                    .get(mark.target)
                    .ok_or("missing footnote reference")?;
                if mark.parallel {
                    self.parallel.push(ParallelPart {
                        note: mark,
                        anchor,
                        depth: row.block_extent(),
                        line: value,
                        leading: row.range().start == 0,
                    });
                } else {
                    self.append((mark, anchor), row, value)?;
                }
            }
        }
        self.notes.sort_by_key(|f| (f.anchor, f.note.byte));
        self.parallel.sort_by_key(|f| (f.anchor, f.note.byte));
        Ok(None)
    }

    fn reserve_notes(
        &self,
        mut plan: jlreq_core::PagePlan,
    ) -> Result<jlreq_core::PagePlan, RunError> {
        for group in self.notes.chunk_by(|a, b| a.note.id == b.note.id) {
            let first = group.first().ok_or("empty footnote")?;
            let sizes = group.iter().map(|part| part.size).collect::<Vec<_>>();
            plan = if first.note.side {
                plan.with_sidenote(first.anchor, first.note.byte, &sizes)
            } else {
                plan.with_footnote(first.anchor, first.note.byte, &sizes)
            }
            .map_err(|e| e.code().as_str())?;
        }
        Ok(plan)
    }

    fn output_notes(
        &self,
        grid: PageGrid,
        results: &[jlreq_core::PageLayout],
        out: &mut PageRows,
    ) -> Result<(), RunError> {
        let mut parts = Vec::new();
        let mut offsets = Vec::new();
        for (i, part) in self.notes.iter().enumerate() {
            if part.leading {
                offsets.push(i);
            }
        }
        for note in results
            .iter()
            .flat_map(|layout| layout.footnotes().iter().chain(layout.sidenotes()))
        {
            let FootnotePlacement::Note {
                index,
                position,
                rule,
            } = note.item
            else {
                return Err("missing placed note".into());
            };
            let global = offsets
                .get(note.index)
                .and_then(|i| i.checked_add(index))
                .ok_or("invalid footnote index")?;
            if global != parts.len() {
                return Err("changed footnote order".into());
            }
            parts.push((position, rule));
        }
        if parts.len() != self.notes.len() {
            return Err("unplaced footnote".into());
        }
        out.rows.extend(place(self, &parts, grid));
        out.positions
            .extend(parts.into_iter().map(|(position, _)| position));
        parallel_rows(grid, results, &self.parallel, out)?;
        if out.positions.len() != out.rows.len() {
            return Err("incomplete positions".into());
        }
        let mut ordered = out
            .positions
            .drain(..)
            .zip(out.rows.drain(..))
            .collect::<Vec<_>>();
        ordered.sort_by_key(|(at, _)| (at.page(), at.column()));
        (out.positions, out.rows) = ordered.into_iter().unzip();
        Ok(())
    }

    fn overflow(&self, grid: PageGrid) -> Option<Value> {
        if let Some(part) = self
            .parallel
            .iter()
            .find(|part| part.depth > grid.size().block())
        {
            return Some(json!({"refusal":{
                "block_id":part.note.id,"code":"layout.line-does-not-fit","range":part.line.get("range")?
            }}));
        }
        let note = self
            .notes
            .iter()
            .find(|part| !part.model.fits_column(grid))?;
        let (id, line) = (note.note.id, &note.line);
        let code = if note.note.side {
            "layout.sidenote-does-not-fit"
        } else {
            "layout.footnote-does-not-fit"
        };
        Some(json!({"refusal":{"block_id":id,"code":code,"range":line.get("range")?}}))
    }

    fn append(
        &mut self,
        (note, anchor): (&'a NoteInput<'a>, usize),
        row: &jlreq_core::Line,
        line: Value,
    ) -> Result<(), RunError> {
        let em = note
            .paragraph
            .pointer("/size/inline")
            .and_then(Value::as_i64)
            .ok_or("missing note size")?;
        let cell = InlineExtent::from_units(i32::try_from(em).map_err(|e| e.to_string())?);
        let model =
            FootnoteLine::new(anchor, cell, row.block_extent()).map_err(|e| e.to_string())?;
        let end = note
            .paragraph
            .get("source")
            .and_then(Value::as_str)
            .ok_or("missing note source")?
            .len();
        self.notes.push(Fragment {
            note,
            model,
            size: (cell, row.block_extent()),
            anchor,
            line,
            leading: row.range().start == 0,
            trailing: row.range().end == end,
        });
        Ok(())
    }
}

fn address(at: Option<&PagePosition>, current: PagePosition) -> Option<[usize; 2]> {
    let at = at?;
    if at.column() == current.column() && at.page() == current.page() {
        return None;
    }
    let Ok(column) = usize::try_from(at.column()) else {
        return None;
    };
    Some([at.page(), column])
}

fn reference_position(
    results: &[jlreq_core::PageLayout],
    part: &ParallelPart<'_>,
) -> Option<PagePosition> {
    let block = results.get(part.anchor)?;
    let body = block.layout().lines();
    let byte = part.note.byte;
    let index = body.partition_point(|row| row.range().end <= byte);
    if !body.get(index)?.range().contains(&byte) {
        return None;
    }
    block.positions().get(index).copied()
}

fn parallel_line(
    grid: PageGrid,
    reference: PagePosition,
    depth: BlockExtent,
    leading: bool,
) -> Result<jlreq_core::ParallelNoteLine, RunError> {
    let area = grid.parallel_area().ok_or("missing parallel area")?;
    let (target, gap) = if leading {
        let offset = grid.parallel_target(reference);
        (
            Some(offset.ok_or("missing parallel target")?),
            area.note_gap(),
        )
    } else {
        (None, area.line_gap())
    };
    jlreq_core::ParallelNoteLine::new(reference.page(), target, depth, gap)
        .map_err(|e| e.code().as_str().into())
}

fn parallel_lines(
    grid: PageGrid,
    results: &[jlreq_core::PageLayout],
    parts: &[ParallelPart<'_>],
) -> Result<Vec<PagePosition>, RunError> {
    let area = grid.parallel_area().ok_or("missing parallel area")?;
    let mut lines = Vec::with_capacity(parts.len());
    for part in parts {
        let reference = reference_position(results, part).ok_or("missing parallel reference")?;
        let line = parallel_line(grid, reference, part.depth, part.leading)?;
        lines.push(line);
    }
    let placed = if area.uses_spread() {
        grid.place_vertical_parallel_notes_by_spread(&lines)
    } else {
        grid.place_parallel_notes(&lines)
    }
    .map_err(|e| e.to_string())?;
    if placed.len() != parts.len() {
        return Err("unplaced parallel note".into());
    }
    let mut positions = Vec::with_capacity(placed.len());
    for (part, (page, start)) in parts.iter().zip(placed) {
        let position = grid
            .parallel_position(page, start, part.depth)
            .ok_or("invalid parallel position")?;
        positions.push(position);
    }
    Ok(positions)
}

fn parallel_rows(
    grid: PageGrid,
    results: &[jlreq_core::PageLayout],
    parts: &[ParallelPart<'_>],
    out: &mut PageRows,
) -> Result<(), RunError> {
    if parts.is_empty() {
        return Ok(());
    }
    let positions = parallel_lines(grid, results, parts)?;
    let measure = grid
        .parallel_area()
        .ok_or("missing parallel area")?
        .line_extent()
        .units();
    for (index, (part, &position)) in parts.iter().zip(&positions).enumerate() {
        let mark = part.note;
        let previous = if part.leading {
            None
        } else {
            address(
                index.checked_sub(1).and_then(|i| positions.get(i)),
                position,
            )
        };
        let next = index
            .checked_add(1)
            .filter(|&i| parts.get(i).is_some_and(|p| p.note.id == mark.id));
        let following = address(next.and_then(|i| positions.get(i)), position);
        out.rows.push(json!({
            "block_id":mark.id,"line":part.line,"measure":measure,"parallel_note":{
                "anchor":{"block_id":mark.target,"offset":mark.byte},
                "previous":previous,"next":following,
            }
        }));
        out.positions.push(position);
    }
    Ok(())
}

fn separator(point: PagePoint, grid: PageGrid) -> Value {
    let (x, y) = point.coordinates();
    let length = grid.line_extent().units().div_euclid(3).max(1);
    json!({"x":x,"y":y,"length":length,"thickness":1})
}

fn place(
    contents: &Contents<'_>,
    output: &[(PagePosition, Option<PagePoint>)],
    grid: PageGrid,
) -> Vec<Value> {
    let mut rows = Vec::with_capacity(output.len());
    let at = |index| output.get(index).map(|(position, _)| position);
    for (index, (part, &(position, rule))) in contents.notes.iter().zip(output).enumerate() {
        let mark = part.note;
        let previous = if part.leading {
            None
        } else {
            address(index.checked_sub(1).and_then(at), position)
        };
        let next = if part.trailing {
            None
        } else {
            address(index.checked_add(1).and_then(at), position)
        };
        let data = json!({
            "previous":previous,"next":next,
            "rule":rule.map(|point|separator(point,grid)),
            "anchor":{"block_id":mark.target,"offset":mark.byte},
        });
        let kind = if mark.side { "sidenote" } else { "footnote" };
        rows.push(json!({"block_id":mark.id,"line":part.line,(kind):data}));
    }
    rows
}
"#;

const PAGE_DISPATCH: &str = r#"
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
    let (head, mut labels) = if number % 2 == EVEN_PAGE {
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
"#;

const PAGE_RESPONSE: &str = r#"
type MeasuredFigure<'a> = (
    super::validation::AnchorInput<'a>,
    jlreq_core::Illustration,
    Option<crate::protocol::Wrap>,
);

fn measured_figure<'a>(
    (anchor, spec, wrap): &FigureInput<'a>,
) -> Result<MeasuredFigure<'a>, jlreq_core::InputError> {
    let size = jlreq_core::Size::new(
        InlineExtent::from_units(spec.size.inline),
        BlockExtent::from_units(spec.size.block),
    )?;
    let mut item = jlreq_core::Illustration::new(size);
    if let Some([inside, outside]) = spec.weight {
        item = item.with_weight(inside, outside)?;
    }
    Ok((*anchor, item, *wrap))
}

fn measured_figures<'a>(
    figures: &[FigureInput<'a>],
) -> Result<Vec<MeasuredFigure<'a>>, jlreq_core::InputError> {
    figures.iter().map(measured_figure).collect()
}

fn first_oversize_illustration<'a>(
    grid: PageGrid,
    figures: &[MeasuredFigure<'a>],
) -> Option<&'a str> {
    figures.iter().find_map(|(anchor, item, _)| {
        item.position(grid, grid.size().block())
            .is_none()
            .then_some(anchor.id)
    })
}

fn heading_note_refusal(input: &LayoutDocument<'_>, notes: &Contents<'_>) -> Option<Value> {
    let part = notes.notes.iter().find(|f| {
        input
            .blocks
            .get(f.anchor)
            .is_some_and(|b| b.heading.is_some())
    })?;
    let code = if part.note.side {
        "layout.sidenote-does-not-fit"
    } else {
        "layout.footnote-does-not-fit"
    };
    Some(json!({"refusal":{"block_id":part.note.id,"code":code,"range":part.line.get("range")}}))
}

pub(super) fn paginate(input: &LayoutDocument<'_>, geometry: &Value) -> Result<Value, RunError> {
    let (grid, _, (orphan, widow)) = input.grid.ok_or("missing page grid")?;
    let figures = &measured_figures(&input.figures)?;
    if let Some(id) = first_oversize_illustration(grid, figures) {
        return Ok(refusal(id, "layout.illustration-does-not-fit", 0..0));
    }
    let base = jlreq_core::PagePlan::new(grid);
    let mut plan = base.with_orphan(orphan).with_widow(widow);
    let mut paragraphs = Vec::new();
    let mut indexes = BTreeMap::new();
    for (index, block) in input.blocks.iter().enumerate() {
        let parts = match super::parse_request(&block.paragraph) {
            Ok(parts) => parts,
            Err(Unanswered::Refused { code, range }) => return Ok(refusal(block.id, code, range)),
            Err(Unanswered::Invalid(error)) => return Err(error.into()),
        };
        let measured = block.heading.map(heading).transpose()?;
        if let Some(heading) = measured {
            let source = parts.0.text().source();
            let outside = matches!(heading, MeasuredHeading::Spanning(h) if h.measure(grid).is_none());
            if source.is_empty() || outside {
                let code = "layout.heading-does-not-fit";
                return Ok(refusal(block.id, code, 0..source.len()));
            }
        }
        plan = reserve_block(plan, index, block, measured).map_err(|e| e.code().as_str())?;
        indexes.insert(block.id, index);
        paragraphs.push(parts);
    }
    for (anchor, item, wrap) in figures {
        let index = indexes
            .get(anchor.target)
            .ok_or("missing illustration source")?;
        let Some(wrap) = wrap else {
            plan = plan.with_relative_illustration(*index, anchor.byte, *item);
            continue;
        };
        if input
            .blocks
            .get(*index)
            .is_some_and(|block| block.heading.is_some())
        {
            return Ok(refusal(anchor.id, "layout.illustration-does-not-fit", 0..0));
        }
        let side = match wrap.side {
            crate::protocol::Side::InlineStart => jlreq_core::IllustrationSide::InlineStart,
            crate::protocol::Side::InlineEnd => jlreq_core::IllustrationSide::InlineEnd,
        };
        let gap = InlineExtent::from_units(wrap.gap.unwrap_or_else(|| grid.em()));
        let placed = jlreq_core::WrappedIllustration::new(*item, side)
            .with_clearance(gap, wrap.minimum_cells)
            .map_err(|e| e.to_string())?;
        plan = plan.with_block_illustration(*index, anchor.byte, placed);
    }
    let mut notes = Contents::default();
    if let Some(error) = notes
        .collect_at(input, &indexes)?
        .or_else(|| notes.overflow(grid))
        .or_else(|| heading_note_refusal(input, &notes))
    {
        return Ok(error);
    }
    plan = notes.reserve_notes(plan)?;
    let tables = input.tables.iter().map(PageTable::from).collect::<Vec<_>>();
    for table in &tables {
        let index = *indexes
            .get(table.mark.target)
            .ok_or("missing table source")?;
        plan = plan.with_table(index, table.mark.byte, table.into());
    }
    let source = paragraphs.iter().map(|(p, s)| (p, s)).collect::<Vec<_>>();
    let mut composer = jlreq_core::Composer::new();
    let results = match composer.compose_page_sequence(&source, &plan) {
        Ok(results) => results,
        Err(error) => return page_failure(input, &composer, &error),
    };
    page_result(input, geometry, &results, notes)
}

fn endnote(
    fields: crate::protocol::Endnote,
) -> Result<jlreq_core::Endnote, jlreq_core::InputError> {
    let mut note = jlreq_core::Endnote::new();
    if let Some(cells) = fields.first_line {
        note = note.with_first_line_characters(cells)?;
    }
    if fields.indent == Some(crate::protocol::Indent::One) {
        note = note.with_single_cell_indent();
    }
    if let Some(gap) = fields.line_gap {
        note = note.with_line_gap(BlockExtent::from_units(gap))?;
    }
    Ok(note)
}

fn block_heading(
    fields: crate::protocol::BlockHeading,
) -> Result<jlreq_core::BlockHeading, jlreq_core::InputError> {
    use crate::protocol::{BreakBefore, EvenPageEnd};
    let mut heading = jlreq_core::BlockHeading::new(fields.lines)?;
    if let Some(boundary) = fields.start {
        heading = heading.with_start(match boundary {
            BreakBefore::Auto => jlreq_core::HeadingStart::Auto,
            BreakBefore::Column => jlreq_core::HeadingStart::Column,
            BreakBefore::Page => jlreq_core::HeadingStart::Page,
            BreakBefore::Recto => jlreq_core::HeadingStart::Recto,
            BreakBefore::Verso => jlreq_core::HeadingStart::Verso,
        });
    }
    if fields.even_end == Some(EvenPageEnd::Move) {
        heading = heading.move_from_even_page();
    }
    Ok(heading)
}

fn inline_heading(
    fields: crate::protocol::InlineHeading,
) -> Result<jlreq_core::InlineHeading, jlreq_core::InputError> {
    let mut title = if fields.cut_in.is_some() {
        jlreq_core::InlineHeading::cut_in()
    } else {
        jlreq_core::InlineHeading::run_in()
    };
    if let Some(gap) = fields.gap {
        title = title.with_gap(InlineExtent::from_units(gap))?;
    }
    if let Some(cut) = fields.cut_in {
        if let Some((indent, gap)) = cut.spacing {
            let indent = InlineExtent::from_units(indent);
            title = title.with_cut_in_spacing(indent, BlockExtent::from_units(gap))?;
        }
        if cut.foot == Some(crate::protocol::CutInFoot::Compact) {
            title = title.with_compact_foot()?;
        }
    }
    Ok(title)
}

impl From<jlreq_core::InputError> for RunError {
    fn from(error: jlreq_core::InputError) -> Self {
        Self::Message(error.to_string())
    }
}

#[derive(Clone, Copy)]
enum MeasuredHeading {
    Block(jlreq_core::BlockHeading),
    Spanning(jlreq_core::SpanningHeading),
    Inline(jlreq_core::InlineHeading),
}

fn heading(fields: super::validation::Heading) -> Result<MeasuredHeading, jlreq_core::InputError> {
    use super::validation::Heading;
    Ok(match fields {
        Heading::Block(title) => MeasuredHeading::Block(block_heading(title)?),
        Heading::Spanning(fields) => {
            let title = block_heading(fields.title)?;
            let mut heading = jlreq_core::SpanningHeading::new(title, fields.columns)?;
            if let Some(first) = fields.first_column {
                heading = heading.with_first_column(first)?;
            }
            MeasuredHeading::Spanning(heading)
        },
        Heading::Inline(title) => MeasuredHeading::Inline(inline_heading(title)?),
    })
}

fn reserve_block(
    plan: jlreq_core::PagePlan,
    index: usize,
    block: &super::validation::DocumentBlock<'_>,
    heading: Option<MeasuredHeading>,
) -> Result<jlreq_core::PagePlan, jlreq_core::InputError> {
    if let Some((_, fields)) = block.endnote {
        let note = endnote(fields)?;
        return plan.with_endnote(index, note);
    }
    match heading {
        Some(MeasuredHeading::Block(title)) => plan.with_heading(index, title),
        Some(MeasuredHeading::Spanning(title)) => plan.with_spanning_heading(index, title),
        Some(MeasuredHeading::Inline(title)) => plan.with_inline_heading(index, title),
        None => Ok(plan),
    }
}

fn page_failure(
    input: &LayoutDocument<'_>,
    composer: &jlreq_core::Composer,
    error: &jlreq_core::PageError,
) -> Result<Value, RunError> {
    let index = composer.unplaced_paragraph().unwrap_or(0);
    if let Some(registration) = composer.unplaced_table() {
        let table = input
            .tables
            .get(registration)
            .ok_or("missing failed table")?;
        return Ok(refusal(table.mark.id, "layout.table-does-not-fit", 0..0));
    }
    let block = input.blocks.get(index).ok_or("missing paragraph")?;
    let text = block
        .paragraph
        .get("source")
        .and_then(Value::as_str)
        .ok_or("missing text")?;
    Ok(refusal(
        block.id,
        if block.heading.is_some() && *error == jlreq_core::PageError::NoPlacement {
            "layout.heading-does-not-fit"
        } else {
            error.code()
        },
        0..text.len(),
    ))
}

fn page_result(
    input: &LayoutDocument<'_>,
    geometry: &Value,
    results: &[jlreq_core::PageLayout],
    notes: Contents<'_>,
) -> Result<Value, RunError> {
    let (grid, _, _) = input.grid.ok_or("missing grid")?;
    let (wrapped, relative) = (0..input.figures.len())
        .partition(|i| input.figures.get(*i).is_some_and(|f| f.2.is_some()));
    let mut out = PageRows {
        shared: input
            .blocks
            .iter()
            .any(|block| matches!(block.heading, Some(super::validation::Heading::Inline(_)))),
        wrapped,
        relative,
        ..PageRows::default()
    };
    for (block, result) in input.blocks.iter().zip(results) {
        out.push(input, block, result)?;
    }
    if out.count != input.figures.len() || results.len() != input.blocks.len() {
        return Err("unplaced illustration or paragraph".into());
    }
    notes.output_notes(grid, results, &mut out)?;
    out.diagnostics.extend(notes.reports);
    position_rows(&mut out.rows, &out.positions)?;
    let spreads = spreads_json(&out.positions)?;
    Ok(json!({"grid":geometry,"lines":out.rows,"spreads":spreads,"diagnostics":out.diagnostics}))
}

#[derive(Default)]
struct PageRows {
    shared: bool,
    wrapped: Vec<usize>,
    relative: Vec<usize>,
    rows: Vec<Value>,
    diagnostics: Vec<Value>,
    positions: Vec<PagePosition>,
    count: usize,
}

fn take_row<T: Copy, R>(
    pending: &mut std::iter::Peekable<impl Iterator<Item = T>>,
    select: impl FnOnce(T) -> Result<Option<R>, RunError>,
) -> Result<Option<R>, RunError> {
    let Some(&item) = pending.peek() else {
        return Ok(None);
    };
    let Some(row) = select(item)? else {
        return Ok(None);
    };
    Ok(pending.next().map(|_| row))
}

impl PageRows {
    fn record_figure(&mut self, row: Value, at: PagePosition) -> Result<(), RunError> {
        self.count = self.count.checked_add(1).ok_or("too many illustrations")?;
        self.rows.push(row);
        self.positions.push(at);
        Ok(())
    }

    fn table(
        &mut self,
        table: &TableInput<'_>,
        group: &[jlreq_core::Registered<jlreq_core::TableFragment>],
    ) {
        let mut previous = None;
        let mut parts = group.iter().peekable();
        while let Some(entry) = parts.next() {
            let part = &entry.item;
            let current = part.position();
            let next = parts.peek().map(|later| later.item.position());
            self.rows.push(fragment_row(
                table,
                part,
                address(previous.as_ref(), current),
                address(next.as_ref(), current),
            ));
            self.positions.push(current);
            previous = Some(current);
        }
    }

    fn text_row(
        &self,
        block: &super::validation::DocumentBlock<'_>,
        result: &jlreq_core::PageLayout,
        data: (usize, &Value, InlineExtent),
    ) -> Result<Value, RunError> {
        let (index, line, measure) = data;
        let mut row = json!({"block_id":block.id,"line":line});
        if let Some(((target, offset), _)) = block.endnote {
            let positions = result.positions();
            let current = *positions.get(index).ok_or("missing endnote line")?;
            let previous = address(index.checked_sub(1).and_then(|i| positions.get(i)), current);
            let next = address(index.checked_add(1).and_then(|i| positions.get(i)), current);
            let fields = row.as_object_mut().ok_or("missing endnote row")?;
            fields.insert(
                "endnote".into(),
                json!({
                    "anchor":{"block_id":target,"offset":offset},"previous":previous,"next":next,
                }),
            );
        }
        if block.endnote.is_some()
            || (self.shared || !self.wrapped.is_empty()) && block.heading.is_none()
            || matches!(block.heading, Some(super::validation::Heading::Spanning(_)))
        {
            let fields = row.as_object_mut().ok_or("missing document row")?;
            fields.insert("measure".into(), Value::from(measure.units()));
        }
        Ok(row)
    }

    fn record_diagnostics(&mut self, id: &str, layout: &Value) -> Result<(), RunError> {
        self.diagnostics.extend(
            layout
                .get("diagnostics")
                .and_then(Value::as_array)
                .ok_or("missing diagnostics")?
                .iter()
                .map(|diagnostic| json!({"block_id":id,"diagnostic":diagnostic})),
        );
        Ok(())
    }

    fn push(
        &mut self,
        input: &LayoutDocument<'_>,
        block: &super::validation::DocumentBlock<'_>,
        result: &jlreq_core::PageLayout,
    ) -> Result<(), RunError> {
        let id = block.id;
        let layout = layout_json(result.layout());
        self.record_diagnostics(id, &layout)?;
        let lines = layout
            .get("lines")
            .and_then(Value::as_array)
            .ok_or("missing line")?;
        let mut figures = result.illustrations().iter().peekable();
        let mut plates = result.relative_illustrations().iter().peekable();
        let mut tables = result
            .tables()
            .chunk_by(|a, b| a.index == b.index)
            .peekable();
        for (n, ((line, body), (position, measure))) in lines
            .iter()
            .zip(result.layout().lines())
            .zip(result.positions().iter().zip(result.measures()))
            .enumerate()
        {
            while let Some((row, at)) = take_row(&mut figures, |image| {
                let (anchor, item, wrap) = self
                    .wrapped
                    .get(image.index)
                    .and_then(|i| input.figures.get(*i))
                    .ok_or("missing illustration")?;
                if anchor.target != id || !body.range().contains(&anchor.byte) {
                    return Ok(None);
                }
                let side = match wrap.as_ref().ok_or("missing side")?.side {
                    crate::protocol::Side::InlineStart => "inline-start",
                    crate::protocol::Side::InlineEnd => "inline-end",
                };
                Ok(Some((illustration(anchor, item.size, side), image.item)))
            })? {
                self.record_figure(row, at)?;
            }
            self.rows
                .push(self.text_row(block, result, (n, line, *measure))?);
            self.positions.push(*position);
            if block.heading.is_some() && n.checked_add(1) != Some(lines.len()) {
                continue;
            }
            while let Some((row, at)) = take_row(&mut plates, |image| {
                let pic = self
                    .relative
                    .get(image.index)
                    .and_then(|i| input.figures.get(*i))
                    .ok_or("missing picture")?;
                if pic.0.target != id || pic.0.byte >= body.range().end {
                    return Ok(None);
                }
                Ok(Some((
                    figure_row(pic, image.item.rule)?,
                    image.item.position,
                )))
            })? {
                self.record_figure(row, at)?;
            }
            while let Some((table, parts)) = take_row(&mut tables, |group| {
                let index = group.first().ok_or("missing table part")?.index;
                let table = input.tables.get(index).ok_or("missing table")?;
                if table.mark.target != id || !body.range().contains(&table.mark.byte) {
                    return Ok(None);
                }
                Ok(Some((table, group)))
            })? {
                self.table(table, parts);
            }
        }
        if tables.next().is_some() {
            return Err("unplaced table".into());
        }
        if figures.next().is_some() || plates.next().is_some() {
            return Err("unplaced illustration".into());
        }
        Ok(())
    }
}

fn figure_row(
    (figure, item, _): &FigureInput<'_>,
    kind: jlreq_core::IllustrationPosition,
) -> Result<Value, RunError> {
    let placement = match kind {
        jlreq_core::IllustrationPosition::AfterReference => "after-reference",
        jlreq_core::IllustrationPosition::ColumnFoot => "column-foot",
        jlreq_core::IllustrationPosition::NextColumn => "next-column",
        _ => return Err("unknown illustration position".into()),
    };
    Ok(illustration(figure, item.size, placement))
}

fn illustration(
    figure: &super::validation::AnchorInput<'_>,
    size: crate::protocol::Size,
    placement: &str,
) -> Value {
    json!({"block_id":figure.id,"illustration":{
        "anchor":{"block_id":figure.target,"offset":figure.byte},
        "size":{"inline":size.inline,"block":size.block},
        "placement":placement,
    }})
}
"#;

const HEADING_PLAN: &str = r#"
impl PagePlan {
    pub fn with_heading(mut self, index: usize, heading: BlockHeading) -> Result<Self, InputError> {
        if self.endnotes.contains_key(&index)
            || self.inline_headings.contains_key(&index)
            || self.headings.insert(index, heading).is_some()
        {
            return Err(InputError::new(
                InputErrorCode::CrossingConstructs,
                None,
                "a paragraph already has a heading reservation",
            ));
        }
        Ok(self)
    }

    pub(crate) fn heading(&self, index: usize) -> Option<BlockHeading> {
        self.headings.get(&index).copied()
    }

    pub(crate) fn valid_headings(&self, nonempty: impl Fn(usize) -> bool) -> bool {
        self.headings
            .keys()
            .chain(self.endnotes.keys())
            .all(|index| nonempty(*index))
            && self
                .illustrations
                .iter()
                .all(|((block, _), _, _)| !self.headings.contains_key(block))
    }

    pub(crate) fn heading_space(
        &self,
        head: (BlockHeading, WritingMode),
        start: PageSlot,
        depths: &[BlockExtent],
    ) -> Option<(LineSpace, Vec<PagePosition>)> {
        let (heading, mode) = head;
        let mut cursor = PageCursor::resume(self.grid, mode, start);
        let positions = cursor.heading(heading, depths)?;
        let after = cursor.slot();
        let at = PageSlot {
            used: after.used.checked_sub(heading.line_span())?,
            ..after
        };
        let reservation: BlockExtent =
            block_extent(self.grid.em()).grid_span(heading.line_span(), self.grid.line_gap())?;
        let (_, measure) = self.fit(at, reservation)?;
        Some((
            LineSpace {
                at,
                after,
                measure,
                inset: InlineExtent::zero(),
                active: Vec::new(),
                released: Vec::new(),
            },
            positions,
        ))
    }

    pub(crate) const fn has_room(&self, at: PageSlot) -> bool {
        at.used < self.grid.lines_per_column()
    }

    #[must_use]
    pub const fn with_orphan(mut self, lines: u16) -> Self {
        self.orphan = lines;
        self
    }

    #[must_use]
    pub const fn with_widow(mut self, lines: u16) -> Self {
        self.widow = lines;
        self
    }

    #[must_use]
    pub const fn orphan(&self) -> u16 {
        self.orphan
    }

    #[must_use]
    pub const fn widow(&self) -> u16 {
        self.widow
    }

    pub(crate) fn break_cost(
        &self,
        at: PageSlot,
        lines: usize,
        remaining: Option<BlockExtent>,
    ) -> Option<u128> {
        let occupied = self.occupied(at)?;
        let slack = slack_demerits(
            ExactBlockExtent::from_extent(self.available(at, remaining)?),
            ExactBlockExtent::from_extent(occupied),
            false,
        );
        slack.checked_add(self.orphan_cost(lines))
    }

    pub(crate) fn orphan_cost(&self, lines: usize) -> u128 {
        if lines != 0 && lines < usize::from(self.orphan) {
            BREAK_PENALTY
        } else {
            0
        }
    }

    pub(crate) fn widow_cost(count: usize) -> Option<u128> {
        let Ok(n) = u128::try_from(count) else {
            return None;
        };
        n.checked_mul(BREAK_PENALTY)
    }
}
"#;

const HEADING: &str = r"
impl PageCursor {
    #[must_use]
    pub const fn new(grid: PageGrid, mode: WritingMode) -> Self {
        Self {
            grid,
            mode,
            ordinal: 0,
            slot: 0,
        }
    }

    pub(crate) const fn resume(grid: PageGrid, mode: WritingMode, at: PageSlot) -> Self {
        Self {
            grid,
            mode,
            ordinal: at.ordinal,
            slot: at.used,
        }
    }

    pub(crate) const fn slot(self) -> PageSlot {
        PageSlot {
            ordinal: self.ordinal,
            used: self.slot,
        }
    }

    fn next_column(self) -> Option<Self> {
        Some(Self {
            ordinal: self.ordinal.checked_add(1)?,
            slot: 0,
            ..self
        })
    }

    fn available(self) -> Option<Self> {
        if self.slot == self.grid.lines {
            self.next_column()
        } else {
            Some(self)
        }
    }

    pub(in crate::region) fn heading_start(self, boundary: HeadingStart) -> Option<Self> {
        let cursor = self.available()?;
        if boundary == HeadingStart::Auto {
            return Some(cursor);
        }
        let aligned = if cursor.slot == 0_i32 {
            cursor
        } else {
            cursor.next_column()?
        };
        if boundary == HeadingStart::Column {
            return Some(aligned);
        }
        let Ok(columns) = usize::try_from(self.grid.columns) else {
            return None;
        };
        let page = aligned.ordinal.div_ceil(columns);
        let skip = (boundary == HeadingStart::Recto && page % 2 == 1)
            || (boundary == HeadingStart::Verso && page % 2 == 0);
        let ordinal = page.checked_add(usize::from(skip))?.checked_mul(columns)?;
        Some(Self { ordinal, ..aligned })
    }

    #[must_use]
    pub fn closing_line(self, index: usize, count: usize) -> Option<PagePosition> {
        if index >= count {
            return None;
        }
        let start = self.available()?;
        let Ok(capacity) = usize::try_from(start.grid.lines) else {
            return None;
        };
        let Ok(columns) = usize::try_from(start.grid.columns) else {
            return None;
        };
        let Ok(prefix) = usize::try_from(start.slot) else {
            return None;
        };
        let row = prefix.checked_add(index)?;
        let total = prefix.checked_add(count)?;
        let last = start
            .ordinal
            .checked_add(total.checked_sub(1)?.checked_div(capacity)?)?;
        let base = last
            .checked_sub(last.checked_rem(columns)?)?
            .max(start.ordinal);
        let prior = base.checked_sub(start.ordinal)?.checked_mul(capacity)?;
        if row < prior || start.mode == WritingMode::VerticalRl {
            return start.row_position(row, capacity);
        }
        let reserved = if prior == 0 { prefix } else { 0 };
        let left = columns.checked_sub(base.checked_rem(columns)?)?;
        let rows = Self::closing_height(total.checked_sub(prior)?, left, reserved)?;
        Self {
            ordinal: base,
            ..start
        }
        .row_position(row.checked_sub(prior)?, rows)
    }

    fn closing_height(total: usize, columns: usize, reserved: usize) -> Option<usize> {
        if columns == 0 || reserved >= total {
            return None;
        }
        Some(total.div_ceil(columns).max(reserved.checked_add(1)?))
    }

    fn row_position(self, row: usize, rows: usize) -> Option<PagePosition> {
        let ordinal = self.ordinal.checked_add(row.checked_div(rows)?)?;
        let Ok(line) = i32::try_from(row.checked_rem(rows)?) else {
            return None;
        };
        self.grid.position(self.mode, ordinal, line)
    }

    pub(in crate::region) fn inline_positions(
        self,
        room: BlockExtent,
        spacing: (InlineExtent, BlockExtent),
        rows: &[(InlineExtent, BlockExtent)],
    ) -> Option<Vec<PagePosition>> {
        let (indent, gap) = spacing;
        let em = block_extent(self.grid.em);
        let mut space = room;
        for (row, &(_, depth)) in rows.iter().enumerate() {
            if row > 0 {
                space = space.checked_sub(gap)?;
            }
            space = space.checked_sub(depth)?;
            if space.is_negative() {
                return None;
            }
        }
        let leading = space.checked_sub(space.half_rounded_up())?;
        let origin = em.grid_origin(self.slot, self.grid.lines, self.grid.line_gap)?;
        let mut at = origin.advanced_by(leading);
        let mut positions = Vec::with_capacity(rows.len());
        for &(_, depth) in rows {
            positions.push(self.inset_line(at, depth, indent)?);
            at = at.advanced_by(depth).advanced_by(gap);
        }
        Some(positions)
    }

    fn on_line(self, first: BlockOffset, size: BlockExtent) -> Option<PagePosition> {
        self.inset_line(first, size, InlineExtent::zero())
    }

    pub(in crate::region) fn inset_line(
        self,
        first: BlockOffset,
        size: BlockExtent,
        indent: InlineExtent,
    ) -> Option<PagePosition> {
        let mut position = self.grid.position(self.mode, self.ordinal, self.slot)?;
        let inline = self
            .grid.column_origin(position.column, position.left)?
            .advanced_by(indent);
        position.line_depth = size;
        position.origin = match self.mode {
            WritingMode::HorizontalTb => PagePoint::horizontal(inline, first),
            WritingMode::VerticalRl => {
                let far = BlockOffset::zero().advanced_by(self.grid.size.block());
                let rest = first.extent_to(far).checked_sub(size)?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(rest), inline)
            },
        };
        Some(position)
    }

    pub fn heading(
        &mut self,
        heading: BlockHeading,
        lines: &[BlockExtent],
    ) -> Option<Vec<PagePosition>> {
        let mut cursor = self.heading_start(heading.start)?;
        if heading.start == HeadingStart::Auto && !heading.fits(cursor) {
            cursor = cursor.next_column()?;
        }
        if !heading.fits(cursor) {
            return None;
        }
        let leading = heading.leading(cursor.grid, lines)?;
        let mut start = block_extent(cursor.grid.em)
            .grid_origin(cursor.slot, cursor.grid.lines, cursor.grid.line_gap)?
            .advanced_by(leading);
        let mut placed = Vec::with_capacity(lines.len());
        for (index, &size) in lines.iter().enumerate() {
            if index != 0 {
                start = start.advanced_by(cursor.grid.line_gap);
            }
            placed.push(cursor.on_line(start, size)?);
            start = start.advanced_by(size);
        }
        cursor.slot = cursor.slot.checked_add(heading.span)?;
        *self = cursor;
        Some(placed)
    }
}

impl BlockHeading {
    fn fits(self, cursor: PageCursor) -> bool {
        let Some(remaining) = cursor.grid.lines.checked_sub(cursor.slot) else {
            return false;
        };
        if self.span != remaining {
            return self.span < remaining;
        }
        !self.move_even
            && cursor.grid.columns == 1
            && cursor.mode == WritingMode::VerticalRl
            && cursor.ordinal % 2 == 1
    }

    fn leading(self, grid: PageGrid, lines: &[BlockExtent]) -> Option<BlockExtent> {
        let mut free = block_extent(grid.em).grid_span(self.span, grid.line_gap)?;
        let (first, mut rest) = lines.split_first()?;
        if !first.is_positive() {
            return None;
        }
        free = free.checked_sub(*first)?;
        while let Some((line, tail)) = rest.split_first() {
            rest = tail;
            if !line.is_positive() || free.is_negative() {
                return None;
            }
            free = free.checked_sub(grid.line_gap)?.checked_sub(*line)?;
        }
        if free.is_negative() {
            return None;
        }
        free.checked_sub(free.half_rounded_up())
    }
}
";

const PRINT_LABELS: &str = r#"
fn label_options(
    body: &LayoutOptions,
    format: PageFormat,
    labels: &PageLabels,
    position: crate::LabelPosition,
) -> Result<LayoutOptions, LayoutError> {
    let (width, height) = format.grid.dimensions(body.writing_mode);
    let vertical = position == crate::LabelPosition::ForeEdge;
    let measure =
        Positive26_6::from_raw(if vertical { FORE_LENGTH } else { FLAT_LENGTH }).ok_or_else(label_error)?;
    let mut options = LayoutOptions::new(LineExtent(measure), FontSize(labels.size));
    options.writing_mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    options.alignment = Alignment::Start;
    options.language.clone_from(&body.language);
    options.features.clone_from(&body.features);
    options.variations.clone_from(&body.variations);
    options.style = body.style;
    options.limits = body.limits;
    Ok(options)
}

const fn size(label: &PageLabel) -> Result<jlreq_core::Size, LayoutError> {
    let Ok(size) = jlreq_core::Size::new(label.line.inline_extent, label.line.block_extent) else {
        return Err(label_error());
    };
    Ok(size)
}

fn position(
    mut label: PageLabel,
    origin: Option<jlreq_core::PagePoint>,
) -> Result<Box<PageLabel>, LayoutError> {
    let depth = raw_block_extent(label.line.block_extent);
    label.line.at_page_point(
        origin.ok_or_else(label_error)?,
        depth,
        jlreq_core::BlockExtent::zero(),
    )?;
    Ok(Box::new(label))
}

type MarginBox = ((i32, i32), jlreq_core::Size);
type PageObjects = std::collections::BTreeMap<usize, Vec<MarginBox>>;

pub(super) fn measured_object(
    mode: WritingMode,
    bounds: crate::Rect,
) -> Result<MarginBox, jlreq_core::InputError> {
    let (inline, block) = match mode {
        WritingMode::HorizontalTb => (bounds.width_26_6(), bounds.height_26_6()),
        WritingMode::VerticalRl => (bounds.height_26_6(), bounds.width_26_6()),
    };
    let extent = jlreq_core::Size::new(
        crate::units::inline_extent(inline),
        crate::units::block_extent(block),
    )?;
    Ok(((bounds.x_26_6(), bounds.y_26_6()), extent))
}

fn page_objects(state: &LayoutState<'_>) -> Result<PageObjects, LayoutError> {
    let pictures = state
        .illustrations
        .iter()
        .map(|image| (image.page(), image.bounds()));
    let tables = state.tables.iter().map(|part| (part.page(), part.bounds()));
    let mut objects = PageObjects::new();
    for (page, bounds) in pictures.chain(tables) {
        let area = measured_object(state.options.writing_mode, bounds)?;
        objects.entry(page).or_default().push(area);
    }
    Ok(objects)
}

impl LayoutEngine {
    pub(super) fn finish_pages(
        &mut self,
        state: &mut LayoutState<'_>,
    ) -> Result<Vec<crate::Page>, LayoutError> {
        let mut pages = core::mem::take(&mut state.pages)
            .into_iter()
            .map(crate::Page::from_body)
            .collect::<Vec<_>>();
        let Some(labels) = state.document.page_labels() else {
            return Ok(pages);
        };
        let format = state
            .options
            .page_format
            .ok_or_else(super::incomplete_page)?;
        let options = label_options(state.options, format, labels, labels.positions.0)?;
        let objects = page_objects(state)?;
        for page in &mut pages {
            if page.columns().is_empty() {
                continue;
            }
            let number = page.number();
            let head = labels
                .running_head(number)
                .map(|text| self.shape_label(state, &options, text))
                .transpose()?;
            let number_edge = labels.number_position(number);
            let numerals = label_options(state.options, format, labels, number_edge)?;
            let folio = labels
                .prints_number(number)
                .then(|| self.shape_label(state, &numerals, &number.to_string()))
                .transpose()?;
            let sizes = labels.measured(
                number_edge,
                head.as_ref().map(size).transpose()?,
                folio.as_ref().map(size).transpose()?,
            );
            let adjacent: &[_] = objects.get(&number).map_or(&[], Vec::as_slice);
            let origins = format
                .grid
                .place_labels_around((state.options.writing_mode, number), sizes, adjacent)
                .map_err(|error| {
                    LayoutError::invalid_document(
                        error.code(),
                        None,
                        "a page label must fit within the margin",
                    )
                })?;
            page.head = head
                .map(|title| position(title, origins.running_head()))
                .transpose()?;
            page.folio = folio
                .zip(origins.page_number())
                .map(|(item, point)| position(item, Some(point)))
                .transpose()?;
        }
        Ok(pages)
    }

    fn shape_label(
        &mut self,
        state: &mut LayoutState<'_>,
        options: &LayoutOptions,
        text: &str,
    ) -> Result<PageLabel, LayoutError> {
        let document = DocumentBuilder::new(text).build()?;
        let segments = paragraph_segments(text);
        let [segment] = segments.as_slice() else {
            return Err(label_error());
        };
        let plan = plan_paragraph(&document, options, ParagraphSite { index: 0, segment })?;
        let mut local = LayoutState {
            shaping_boundaries: super::base_shaping_boundaries(&document),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            pages: Vec::new(),
            illustrations: Vec::new(),
            document: &document,
            fonts: state.fonts,
            options,
            call: core::mem::replace(&mut state.call, CallState::new(options)),
            lines: Vec::new(),
            block_offset: block_offset(0),
            next_construct: 0,
        };
        let prior = local.call.diagnostics.len();
        self.layout_paragraph(&mut local, plan, &mut DocumentTrace::off())?;
        let diagnostics = local.call.diagnostics.split_off(prior);
        state.call = local.call;
        if local.lines.len() != 1 {
            return Err(label_error());
        }
        assign_line_metadata(&mut local.lines, &[]);
        let line = local.lines.pop().ok_or_else(label_error)?;
        Ok(PageLabel {
            text: document.text,
            line,
            diagnostics,
        })
    }
}
"#;

const SAVED_LABELS: &str = r#"
fn write_labels(out: &mut String, labels: &crate::PageLabels) {
    out.push_str(RecordKind::Labels.name());
    field_i32(out, LabelField::Size, labels.size.raw());
    if let Some(odd) = labels.odd.as_deref() {
        field_quoted(out, LabelField::Odd, odd);
    }
    if let Some(even) = labels.even.as_deref() {
        field_quoted(out, LabelField::Even, even);
    }
    for (field, pages) in [
        (LabelField::OmitHeadsOn, &labels.hidden_heads),
        (LabelField::OmitNumbersOn, &labels.hidden_numbers),
        (LabelField::BottomCenterNumbersOn, &labels.centered_numbers),
    ] {
        if !pages.is_empty() {
            field_start(out, field);
            for (i, n) in pages.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                out.push_str(&n.to_string());
            }
        }
    }
    if labels.positions.0 != crate::LabelPosition::TopOuter {
        field_name(out, LabelField::HeadPosition, labels.positions.0.name());
    }
    if labels.positions.1 != crate::LabelPosition::BottomOuter {
        field_name(out, LabelField::NumberPosition, labels.positions.1.name());
    }
    if !labels.show_numbers {
        field_name(out, LabelField::Numbers, "hide");
    }
    if labels.allow_adjacent {
        field_name(out, LabelField::NumberClearance, "overlap");
    }
    if labels.narrow {
        field_name(out, LabelField::PairSpacing, "one-and-half");
    }
    match labels.inset {
        crate::pages::LabelInset::Automatic => {},
        crate::pages::LabelInset::OneEm => field_name(out, LabelField::Inset, "one-em"),
        crate::pages::LabelInset::Flush => field_name(out, LabelField::Inset, "flush"),
    }
    if let Some(gap) = labels.gap {
        field_i32(out, LabelField::Gap, crate::units::raw_block_extent(gap));
    }
    out.push('\n');
}

fn read_label_edge(value: &str) -> Result<crate::LabelPosition, LayoutError> {
    use crate::LabelPosition::{BottomCenter, BottomOuter, ForeEdge, TopCenter, TopOuter};
    [TopOuter, BottomOuter, TopCenter, BottomCenter, ForeEdge]
        .into_iter()
        .find(|p| p.name() == value)
        .ok_or_else(unknown_field)
}

fn read_labels(rest: &str) -> Result<crate::PageLabels, LayoutError> {
    let fields = fields_of::<LabelField>(rest)?;
    let size = fields
        .get(LabelField::Size)
        .ok_or_else(|| malformed("page labels need a font size"))?;
    let labels = crate::PageLabels::new(FontSize(positive_units(size, OptionKind::FontSize)?));
    let mut labels = match (fields.get(LabelField::Odd), fields.get(LabelField::Even)) {
        (Some(odd), other) => labels.with_running_heads(odd, other)?,
        (None, None) => labels,
        (None, Some(_)) => return Err(malformed("a double running head needs both titles")),
    };
    let pages = |list: &str| {
        list.split(',')
            .map(number::<usize>)
            .collect::<Result<Vec<_>, _>>()
    };
    if let Some(field) = fields.get(LabelField::OmitHeadsOn) {
        labels = labels.omit_running_heads_on(&pages(field)?)?;
    }
    if let Some(field) = fields.get(LabelField::OmitNumbersOn) {
        labels = labels.omit_page_numbers_on(&pages(field)?)?;
    }
    if let Some(field) = fields.get(LabelField::BottomCenterNumbersOn) {
        labels = labels.with_bottom_center_numbers_on(&pages(field)?)?;
    }
    if let Some(head) = fields.get(LabelField::HeadPosition) {
        labels.positions.0 = read_label_edge(head)?;
    }
    if let Some(number) = fields.get(LabelField::NumberPosition) {
        labels.positions.1 = read_label_edge(number)?;
    }
    labels.show_numbers = match fields.get(LabelField::Numbers) {
        None | Some("show") => true,
        Some("hide") => false,
        _ => return Err(unknown_field()),
    };
    labels.allow_adjacent = match fields.get(LabelField::NumberClearance) {
        None | Some("adjacent") => false,
        Some("overlap") => true,
        _ => return Err(unknown_field()),
    };
    labels.narrow = match fields.get(LabelField::PairSpacing) {
        None | Some("double") => false,
        Some("one-and-half") => true,
        _ => return Err(unknown_field()),
    };
    labels.inset = match fields.get(LabelField::Inset) {
        None => crate::pages::LabelInset::Automatic,
        Some("one-em") => crate::pages::LabelInset::OneEm,
        Some("flush") => crate::pages::LabelInset::Flush,
        _ => return Err(unknown_field()),
    };
    labels.gap = fields
        .get(LabelField::Gap)
        .map(|v| non_negative_units(v, OptionKind::LabelGap).map(crate::units::block_extent))
        .transpose()?;
    Ok(labels)
}
"#;

const LABEL_LIMIT: &str = r#"
pub(super) fn validate_call(
    document: &Document,
    fonts: &FontLibrary,
    options: &LayoutOptions,
) -> Result<(), LayoutError> {
    if fonts.is_empty() {
        return Err(LayoutError::NoFonts);
    }
    options.check_parallel_area()?;
    let input_limit = options.limits.input_bytes;
    let mut bytes = document.text.len();
    if let Some(copy) = document.page_labels() {
        for title in [copy.odd.as_deref(), copy.even.as_deref()]
            .into_iter()
            .flatten()
        {
            bytes = bytes.checked_add(title.len()).ok_or_else(|| {
                LayoutError::resource(Resource::InputBytes, input_limit, usize::MAX)
            })?;
        }
    }
    check_limit(Resource::InputBytes, input_limit, bytes)?;
    check_limit(Resource::Fonts, options.limits.fonts, fonts.len())?;
    let font_bytes = fonts
        .fonts()
        .iter()
        .try_fold(0_usize, |sum, font| sum.checked_add(font.bytes().len()))
        .ok_or_else(|| {
            LayoutError::resource(Resource::FontBytes, options.limits.font_bytes, usize::MAX)
        })?;
    check_limit(Resource::FontBytes, options.limits.font_bytes, font_bytes)?;
    let notes = document
        .blocks
        .iter()
        .filter_map(crate::DocumentBlock::note_anchor)
        .count();
    if options.page_format.is_none()
        && (notes != 0
            || !document.images.is_empty()
            || !document.tables.is_empty()
            || document.page_labels().is_some())
    {
        return Err(LayoutError::invalid_document(
            "document.requires-pages",
            None,
            "anchored objects and labels require a page grid",
        ));
    }
    let limit = options.limits.constructs;
    let count = document
        .constructs
        .len()
        .checked_add(document.images.len())
        .and_then(|n| n.checked_add(notes))
        .and_then(|n| n.checked_add(document.tables.len()))
        .ok_or_else(|| LayoutError::resource(Resource::Constructs, limit, usize::MAX))?;
    check_limit(Resource::Constructs, limit, count)
}
"#;

const LABEL_CONFIG: &str = r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LabelInset {
    Automatic,
    OneEm,
    Flush,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLabels {
    pub(crate) hidden_heads: Vec<usize>,
    pub(crate) hidden_numbers: Vec<usize>,
    pub(crate) centered_numbers: Vec<usize>,
    pub(crate) positions: (crate::LabelPosition, crate::LabelPosition),
    pub(crate) gap: Option<jlreq_core::BlockExtent>,
    pub(crate) inset: LabelInset,
    pub(crate) show_numbers: bool,
    pub(crate) narrow: bool,
    pub(crate) allow_adjacent: bool,
    pub(crate) size: Positive26_6,
    pub(crate) odd: Option<String>,
    pub(crate) even: Option<String>,
}

impl PageLabels {
    #[must_use]
    pub const fn new(font_size: FontSize) -> Self {
        Self {
            size: font_size.0,
            odd: None,
            even: None,
            positions: (
                crate::LabelPosition::TopOuter,
                crate::LabelPosition::BottomOuter,
            ),
            gap: None,
            inset: LabelInset::Automatic,
            show_numbers: true,
            hidden_heads: Vec::new(),
            hidden_numbers: Vec::new(),
            centered_numbers: Vec::new(),
            narrow: false,
            allow_adjacent: false,
        }
    }

    fn selected_pages(pages: &[usize]) -> Result<Vec<usize>, LayoutError> {
        let mut leaves = pages.to_vec();
        leaves.sort_unstable();
        if leaves.first() == Some(&0) || !leaves.is_sorted_by(|a, b| a < b) {
            return Err(LayoutError::invalid_document(
                "document.invalid-page-labels",
                None,
                "use each positive page number once per list",
            ));
        }
        Ok(leaves)
    }

    pub fn omit_running_heads_on(mut self, pages: &[usize]) -> Result<Self, LayoutError> {
        self.hidden_heads = Self::selected_pages(pages)?;
        Ok(self)
    }

    pub fn omit_page_numbers_on(mut self, pages: &[usize]) -> Result<Self, LayoutError> {
        self.hidden_numbers = Self::selected_pages(pages)?;
        Ok(self)
    }

    pub fn with_bottom_center_numbers_on(mut self, pages: &[usize]) -> Result<Self, LayoutError> {
        self.centered_numbers = Self::selected_pages(pages)?;
        Ok(self)
    }

    pub(crate) fn number_position(&self, page: usize) -> crate::LabelPosition {
        if self.centered_numbers.binary_search(&page).is_ok() {
            crate::LabelPosition::BottomCenter
        } else {
            self.positions.1
        }
    }

    pub(crate) fn prints_number(&self, page: usize) -> bool {
        self.show_numbers && self.hidden_numbers.binary_search(&page).is_err()
    }

    #[must_use]
    pub const fn allow_adjacent_numbers(mut self) -> Self {
        self.allow_adjacent = true;
        self
    }

    #[must_use]
    pub const fn with_positions(
        mut self,
        head: crate::LabelPosition,
        number: crate::LabelPosition,
    ) -> Self {
        self.positions = (head, number);
        self
    }

    #[must_use]
    pub const fn with_narrow_pair(mut self) -> Self {
        self.narrow = true;
        self
    }

    #[must_use]
    pub const fn with_inset(mut self, inset: bool) -> Self {
        self.inset = if inset {
            LabelInset::OneEm
        } else {
            LabelInset::Flush
        };
        self
    }

    pub fn with_gap(mut self, gap: f32) -> Result<Self, LayoutError> {
        self.gap = Some(block_extent(non_negative(gap, OptionKind::LabelGap)?));
        Ok(self)
    }

    #[must_use]
    pub const fn with_page_numbers(mut self, show: bool) -> Self {
        self.show_numbers = show;
        self
    }

    pub(crate) const fn measured(
        &self,
        position: crate::LabelPosition,
        head: Option<jlreq_core::Size>,
        number: Option<jlreq_core::Size>,
    ) -> jlreq_core::PageLabels {
        let mut labels =
            jlreq_core::PageLabels::new(head, number).with_positions(self.positions.0, position);
        labels = match self.inset {
            LabelInset::Automatic => labels,
            LabelInset::Flush => labels.with_inset(false),
            LabelInset::OneEm => labels.with_inset(true),
        };
        if let Some(gap) = self.gap {
            labels = labels.with_gap(gap);
        }
        if self.narrow {
            labels = labels.with_narrow_pair();
        }
        if self.allow_adjacent {
            labels = labels.allow_adjacent_numbers();
        }
        labels
    }

    pub fn with_running_heads(
        mut self,
        odd: &str,
        even: Option<&str>,
    ) -> Result<Self, LayoutError> {
        for text in [Some(odd), even].into_iter().flatten() {
            if text.is_empty() || crate::document::paragraph_ranges(text).nth(1).is_some() {
                return Err(label_error());
            }
        }
        self.odd = Some(odd.to_owned());
        self.even = even.map(str::to_owned);
        Ok(self)
    }

    #[must_use]
    pub fn running_head(&self, page: usize) -> Option<&str> {
        if self.hidden_heads.binary_search(&page).is_ok() {
            None
        } else if page.is_multiple_of(2) {
            self.even.as_deref()
        } else {
            self.odd.as_deref()
        }
    }

    #[must_use]
    pub const fn font_size(&self) -> FontSize {
        FontSize(self.size)
    }
}
"#;

const LABEL_ENTRY: &str = r"
impl LayoutEngine {
    fn layout_document_inner(
        &mut self,
        document: &Document,
        context: LayoutContext<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<TextLayout, LayoutError> {
        let LayoutContext { fonts, options } = context;
        let options = &options;
        validate_call(document, fonts, options)?;
        validate_mandatory_graphemes(document)?;
        if document.text.is_empty() {
            return Ok(TextLayout {
                blocks: Vec::new(),
                pages: Vec::new(),
                footnotes: Vec::new(),
                sidenotes: Vec::new(),
                parallel_notes: Vec::new(),
                endnotes: Vec::new(),
                tables: Vec::new(),
                source_order: Vec::new(),
                illustrations: Vec::new(),
                source: String::new(),
                lines: Vec::new(),
                fonts: Vec::new(),
                diagnostics: Vec::new(),
                writing_mode: options.writing_mode,
                options: options.clone(),
            });
        }

        let segments = paragraph_segments(&document.text);
        check_limit(
            Resource::Paragraphs,
            options.limits.paragraphs,
            segments.len(),
        )?;
        validate_construct_paragraphs(document, &segments)?;
        trace.record(
            Site::document(0..document.text.len()),
            Fact::TextSegmented {
                paragraphs: segments.len(),
                bytes: document.text.len(),
                writing_mode: options.writing_mode,
                base_direction: options.base_direction,
                line_extent: crate::units::inline_extent(options.line_extent.raw()),
                font_size: crate::units::inline_extent(options.font_size.raw()),
            },
        );
        let mut state = LayoutState {
            shaping_boundaries: base_shaping_boundaries(document),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            pages: Vec::new(),
            illustrations: Vec::new(),
            document,
            fonts,
            options,
            call: CallState::new(options),
            lines: Vec::new(),
            block_offset: crate::units::block_offset(0_i32),
            next_construct: 0_usize,
        };
        if options.page_format.is_some() {
            self.layout_pages(&mut state, &segments, trace)?;
            let pages = self.finish_pages(&mut state)?;
            return Ok(state.finish(pages));
        }
        for (index, segment) in segments.iter().enumerate() {
            let plan = plan_paragraph(document, options, ParagraphSite { index, segment })?;
            plan.record(trace);
            self.layout_paragraph(&mut state, plan, trace)?;
        }
        Ok(state.finish(Vec::new()))
    }
}
";

const LABELS: &str = r#"
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Inset {
    Automatic,
    Flush,
    OneEm,
}

/// The page margin and alignment of a measured label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LabelPosition {
    /// Align to the outer edge in the top margin.
    TopOuter,
    /// Center in the top margin.
    TopCenter,
    /// Align to the outer edge in the bottom margin.
    BottomOuter,
    /// Center in the bottom margin.
    BottomCenter,
    /// Set the label vertically on the outer side of a vertical page.
    ForeEdge,
}

impl LabelPosition {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TopOuter => "top-outer",
            Self::TopCenter => "top-center",
            Self::BottomOuter => "bottom-outer",
            Self::BottomCenter => "bottom-center",
            Self::ForeEdge => "fore-edge",
        }
    }

    const fn top(self) -> bool {
        matches!(self, Self::TopOuter | Self::TopCenter)
    }

    const fn centered(self) -> bool {
        matches!(self, Self::TopCenter | Self::BottomCenter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageLabels {
    head: Option<Size>,
    number: Option<Size>,
    head_position: LabelPosition,
    number_position: LabelPosition,
    narrow: bool,
    allow_adjacent: bool,
    inset: Inset,
    gap: Option<BlockExtent>,
}

impl PageLabels {
    #[must_use]
    pub const fn new(head: Option<Size>, number: Option<Size>) -> Self {
        Self {
            head,
            number,
            head_position: LabelPosition::TopOuter,
            number_position: LabelPosition::BottomOuter,
            narrow: false,
            allow_adjacent: false,
            inset: Inset::Automatic,
            gap: None,
        }
    }

    #[must_use]
    pub const fn without_running_head(mut self) -> Self {
        self.head = None;
        self
    }

    #[must_use]
    pub const fn without_page_number(mut self) -> Self {
        self.number = None;
        self
    }

    #[must_use]
    pub const fn allow_adjacent_numbers(mut self) -> Self {
        self.allow_adjacent = true;
        self
    }

    #[must_use]
    pub const fn with_positions(mut self, head: LabelPosition, number: LabelPosition) -> Self {
        self.head_position = head;
        self.number_position = number;
        self
    }

    #[must_use]
    pub const fn with_narrow_pair(mut self) -> Self {
        self.narrow = true;
        self
    }

    fn pair_gap(self, head: Size) -> Option<InlineExtent> {
        let em = head.block().turned();
        em.checked_add(if self.narrow {
            em.half_rounded_up()
        } else {
            em
        })
    }

    fn uses_fore_edge(self) -> bool {
        self.head.is_some() && self.head_position == LabelPosition::ForeEdge
            || self.number.is_some() && self.number_position == LabelPosition::ForeEdge
    }

    #[must_use]
    pub const fn with_inset(mut self, enabled: bool) -> Self {
        self.inset = if enabled { Inset::OneEm } else { Inset::Flush };
        self
    }

    #[must_use]
    pub const fn with_gap(mut self, gap: BlockExtent) -> Self {
        self.gap = Some(gap);
        self
    }

    fn clearance(self, vertical: bool, em: BlockExtent) -> Option<BlockExtent> {
        match self.gap {
            Some(gap) => (gap GAP_TEST em || (vertical && gap == em)).then_some(gap),
            None if vertical => Some(em),
            None => em.checked_add(em.half_rounded_up()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageLabelPositions {
    head: Option<PagePoint>,
    number: Option<PagePoint>,
}

impl PageLabelPositions {
    #[must_use]
    pub const fn running_head(self) -> Option<PagePoint> {
        self.head
    }

    #[must_use]
    pub const fn page_number(self) -> Option<PagePoint> {
        self.number
    }
}

struct NumberEdge {
    start: WideOffset<Inline>,
    end: WideOffset<Inline>,
    limit: WideOffset<Block>,
    fore: bool,
    leading: bool,
}

impl NumberEdge {
    fn overlaps(
        &self,
        origin: (i32, i32),
        size: (i32, i32),
        band: (WideOffset<Block>, WideOffset<Block>),
    ) -> bool {
        let (along, across) = PagePoint::margin_offsets(origin, self.fore);
        let (span, depth) = PagePoint::margin_extents(size, self.fore);
        across < band.1
            && band.0 < across.advanced_by(depth)
            && along < self.end
            && self.start < along.advanced_by(span)
    }

    fn adjacent(&self, origin: (i32, i32), size: (i32, i32)) -> bool {
        let (along, across) = PagePoint::margin_offsets(origin, self.fore);
        let (span, depth) = PagePoint::margin_extents(size, self.fore);
        let last = across.advanced_by(depth);
        let reaches = if self.leading {
            across <= WideOffset::zero() && last > WideOffset::zero()
        } else {
            across < self.limit && last >= self.limit
        };
        reaches && along < self.end && self.start < along.advanced_by(span)
    }
}

struct Margins {
    inline: InlineExtent,
    block: BlockExtent,
    inset: InlineExtent,
    gap: BlockExtent,
    left: bool,
}

impl Margins {
    fn aligned(&self, position: LabelPosition, size: Size) -> Option<InlineExtent> {
        if !position.centered() {
            return Some(self.inset);
        }
        let free = self.inline.checked_sub(size.inline())?;
        if free.is_negative() {
            return None;
        }
        free.checked_sub(free.half_rounded_up())
    }

    fn separate(&self, labels: PageLabels, head: Size, number: Size) -> Option<InlineExtent> {
        let head_edge = self.aligned(labels.head_position, head)?;
        if labels.head_position.top() != labels.number_position.top() {
            return Some(head_edge);
        }
        let number_edge = self.aligned(labels.number_position, number)?;
        if labels.head_position.centered() {
            if labels.number_position.centered()
                || number_edge.checked_add(number.inline())? > head_edge
            {
                return None;
            }
            Some(head_edge)
        } else if labels.number_position.centered() {
            (head_edge.checked_add(head.inline())? <= number_edge).then_some(head_edge)
        } else {
            number_edge
                .checked_add(number.inline())?
                .checked_add(labels.pair_gap(head)?)
        }
    }

    fn place(mut self, labels: PageLabels) -> Option<PageLabelPositions> {
        let mut result = PageLabelPositions {
            head: None,
            number: None,
        };
        if let Some(head) = labels.head {
            let inset = match labels.number {
                Some(number) => self.separate(labels, head, number)?,
                None => self.aligned(labels.head_position, head)?,
            };
            let margins = Self { inset, ..self };
            result.head = Some(margins.horizontal(head, labels.head_position.top())?);
        }
        if let Some(number) = labels.number {
            self.inset = self.aligned(labels.number_position, number)?;
            result.number = Some(self.horizontal(number, labels.number_position.top())?);
        }
        Some(result)
    }

    fn horizontal(&self, size: Size, top: bool) -> Option<PagePoint> {
        let (inline, block) = self.offsets(size, top)?;
        Some(PagePoint::horizontal(inline, block))
    }

    fn offsets(&self, size: Size, top: bool) -> Option<(InlineOffset, BlockOffset)> {
        let opposite = self
            .inline
            .checked_sub(self.inset)?
            .checked_sub(size.inline())?;
        if opposite.is_negative() {
            return None;
        }
        let across = if self.left { self.inset } else { opposite };
        let down = if top {
            BlockExtent::zero()
                .checked_sub(self.gap)?
                .checked_sub(size.block())?
        } else {
            let edge = self.block.checked_add(self.gap)?;
            edge.checked_add(size.block())?;
            edge
        };
        Some((
            InlineOffset::zero().advanced_by(across),
            BlockOffset::zero().advanced_by(down),
        ))
    }
}

impl PageGrid {
    pub fn place_labels(
        self,
        mode: WritingMode,
        page: usize,
        labels: PageLabels,
    ) -> Result<PageLabelPositions, PageError> {
        self.label_positions(mode, page, labels)
            .ok_or(PageError::LabelDoesNotFit)
    }

    pub fn place_labels_around(
        self,
        (mode, page): (WritingMode, usize),
        mut labels: PageLabels,
        objects: &[((i32, i32), Size)],
    ) -> Result<PageLabelPositions, PageError> {
        if let Some(number) = labels.number.filter(|_| !objects.is_empty()) {
            let only = labels.without_running_head();
            let point = self
                .place_labels(mode, page, only)?
                .page_number()
                .ok_or(PageError::LabelDoesNotFit)?;
            let fore = labels.number_position == LabelPosition::ForeEdge;
            let (start, across) = PagePoint::margin_offsets(point.coordinates(), fore);
            let (_, limit) = PagePoint::margin_offsets(self.dimensions(mode), fore);
            let edge = NumberEdge {
                start,
                end: start.advanced_by(WideExtent::from_extent(number.inline())),
                fore,
                leading: across < WideOffset::zero(),
                limit,
            };
            let band = (
                across,
                across.advanced_by(WideExtent::from_extent(number.block())),
            );
            if objects.iter().any(|&(origin, size)| {
                let physical = Self::physical_size(mode, size);
                edge.overlaps(origin, physical, band)
                    || (!labels.allow_adjacent && edge.adjacent(origin, physical))
            }) {
                labels = labels.without_page_number();
            }
        }
        self.place_labels(mode, page, labels)
    }

    fn label_positions(
        self,
        mode: WritingMode,
        page: usize,
        labels: PageLabels,
    ) -> Option<PageLabelPositions> {
        let Ok(columns) = usize::try_from(self.columns()) else {
            return None;
        };
        let ordinal = page.checked_sub(1)?.checked_mul(columns)?;
        let left = self.position(mode, ordinal, 0)?.is_left();
        if labels.head.is_none() && labels.number.is_none() {
            return Some(PageLabelPositions {
                head: None,
                number: None,
            });
        }
        let vertical = mode == WritingMode::VerticalRl;
        if labels.uses_fore_edge() {
            return if vertical {
                self.fore_edge(labels, left)
            } else {
                None
            };
        }
        let physical = self.dimensions(mode);
        let margins = Margins {
            inline: inline_extent(physical.0),
            block: block_extent(physical.1),
            inset: match labels.inset {
                Inset::Automatic if !vertical => InlineExtent::zero(),
                Inset::Flush => InlineExtent::zero(),
                Inset::Automatic | Inset::OneEm => inline_extent(self.em()),
            },
            gap: labels.clearance(vertical, block_extent(self.em()))?,
            left,
        };
        margins.place(labels)
    }

    fn fore_edge(self, labels: PageLabels, left: bool) -> Option<PageLabelPositions> {
        let gap = labels.gap.unwrap_or_else(|| self.line_gap());
        if gap < self.line_gap() {
            return None;
        }
        let mut result = PageLabelPositions {
            head: None,
            number: None,
        };
        let mut end = InlineExtent::zero();
        let mut margin = Margins {
            inline: self.size().inline(),
            block: self.size().block(),
            inset: InlineExtent::zero(),
            gap,
            left: true,
        };
        let em = inline_extent(self.em());
        if let Some(head) = labels.head {
            if labels.head_position != LabelPosition::ForeEdge {
                return None;
            }
            margin.inset = em.grid_span(4, InlineExtent::zero())?;
            let (down, across) = margin.offsets(head, left)?;
            end = margin.inset.checked_add(head.inline())?;
            result.head = Some(PagePoint::vertical(across, down));
        }
        if let Some(number) = labels.number {
            if labels.number_position != LabelPosition::ForeEdge {
                return None;
            }
            margin.left = false;
            margin.inset = em.grid_span(5, InlineExtent::zero())?;
            let (down, across) = margin.offsets(number, left)?;
            if InlineOffset::zero().advanced_by(end) > down {
                return None;
            }
            result.number = Some(PagePoint::vertical(across, down));
        }
        Some(result)
    }
}
"#;

const EXTENT: &str = r"
impl<A: Axis> Extent<A> {
    pub(crate) fn weighted(self, factor: i32) -> Option<WideExtent<A>> {
        i64::from(self.units)
            .checked_mul(i64::from(factor))
            .map(WideExtent::from_wide)
    }
    pub(crate) fn whole_cells(self, cell: Self) -> Option<(Self, Self)> {
        if !cell.is_positive() || cell > self {
            return None;
        }
        let spare = Self::from_units(self.units.checked_rem(cell.units)?);
        Some((self.checked_sub(spare)?, spare))
    }
    pub(crate) fn grid_span(self, count: i32, gap: Self) -> Option<Self> {
        if !self.is_positive() || !count.is_positive() || gap.is_negative() {
            return None;
        }
        let cells = self.units.checked_mul(count)?;
        let intervals = count.checked_sub(SUBTRACT)?;
        let spaces = gap.units.checked_mul(intervals)?;
        cells.checked_add(spaces).map(Self::from_units)
    }
    pub(crate) fn grid_origin(self, index: i32, count: i32, gap: Self) -> Option<Offset<A>> {
        if !(0_i32..count).contains(&index) {
            return None;
        }
        let end = self.grid_span(index.checked_add(1)?, gap)?;
        end.units.checked_sub(self.units).map(Offset::from_units)
    }
    pub(crate) fn checked_add(self, other: Self) -> Option<Self> {
        self.units.checked_add(other.units).map(Self::from_units)
    }
}

impl PagePoint {
    pub(crate) const fn horizontal(inline: InlineOffset, block: BlockOffset) -> Self {
        Self {
            coordinates: (inline.units(), block.units()),
        }
    }

    pub(crate) const fn vertical(block: BlockOffset, inline: InlineOffset) -> Self {
        Self {
            coordinates: (block.units(), inline.units()),
        }
    }

    pub(crate) fn margin_offsets(
        (horizontal, vertical): (i32, i32),
        fore: bool,
    ) -> (WideOffset<Inline>, WideOffset<Block>) {
        let (along, across) = if fore {
            (vertical, horizontal)
        } else {
            (horizontal, vertical)
        };
        (
            WideOffset::from_wide(i64::from(along)),
            WideOffset::from_wide(i64::from(across)),
        )
    }

    pub(crate) fn margin_extents(
        dimensions: (i32, i32),
        fore: bool,
    ) -> (WideExtent<Inline>, WideExtent<Block>) {
        let (along, across) = Self::margin_offsets(dimensions, fore);
        (
            WideOffset::zero().extent_to(along),
            WideOffset::zero().extent_to(across),
        )
    }

    #[must_use]
    pub const fn coordinates(self) -> (i32, i32) {
        self.coordinates
    }
}
";

const GEOMETRY: &str = r"
impl PagePosition {
    #[must_use]
    pub const fn page(self) -> usize {
        self.page
    }

    #[must_use]
    pub const fn spread(self) -> usize {
        self.page.div_euclid(2)
    }

    #[must_use]
    pub const fn column(self) -> i32 {
        self.column
    }

    #[must_use]
    pub const fn is_left(self) -> bool {
        self.left
    }

    #[must_use]
    pub const fn interlinear_before(self) -> BlockExtent {
        self.interlinear
    }

    pub(crate) const fn with_interlinear(mut self, before: BlockExtent) -> Self {
        self.interlinear = before;
        self
    }

    #[must_use]
    pub const fn line_depth(self) -> BlockExtent {
        self.line_depth
    }

    #[must_use]
    pub const fn origin(self) -> PagePoint {
        self.origin
    }
}

impl PageGrid {
    pub(super) fn locate(
        self,
        mode: WritingMode,
        at: super::PageSlot,
        bounds: (InlineExtent, BlockExtent),
    ) -> Option<PagePosition> {
        let (inset, depth) = bounds;
        let mut position = self.position(mode, at.ordinal, at.used)?;
        let inline = self
            .column_origin(position.column, position.left)?
            .advanced_by(inset);
        let start = block_extent(self.em).grid_origin(at.used, self.lines, self.line_gap)?;
        position.line_depth = depth;
        position.origin = match mode {
            WritingMode::HorizontalTb => PagePoint::horizontal(inline, start),
            WritingMode::VerticalRl => {
                let far = BlockOffset::zero().advanced_by(self.size.block());
                let remaining = start.extent_to(far).checked_sub(depth)?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(remaining), inline)
            },
        };
        Some(position)
    }

    #[must_use]
    pub fn position(self, mode: WritingMode, ordinal: usize, line: i32) -> Option<PagePosition> {
        let Ok(count) = usize::try_from(self.columns) else {
            return None;
        };
        let page = ordinal.checked_div(count)?.checked_add(1)?;
        let Ok(column) = i32::try_from(ordinal.checked_rem(count)?) else {
            return None;
        };
        let left = Self::left_page(mode, page);
        let origin = self.body_origin(mode, (column, left), line)?;
        Some(PagePosition {
            page,
            column,
            left,
            origin,
            interlinear: BlockExtent::zero(),
            line_depth: block_extent(self.em),
        })
    }

    #[must_use]
    pub fn sidenote_column(self, ordinal: usize) -> Option<usize> {
        let Ok(count) = usize::try_from(self.columns) else {
            return None;
        };
        let index = ordinal.checked_div(count)?;
        let odd = index.checked_add(index % 2)?;
        odd.checked_mul(count)?.checked_add(count.checked_sub(1)?)
    }

    #[must_use]
    pub fn footnote_measure(self, cell: InlineExtent) -> Option<(InlineExtent, InlineExtent)> {
        self.line_extent.whole_cells(cell)
    }

    pub fn new(em: i32, counts: GridCounts) -> Result<Self, InputError> {
        let GridCounts {
            characters_per_line: characters,
            lines_per_column: lines,
            columns,
        } = counts;
        let cell = Size::square(em)?;
        let line_extent = cell
            .inline()
            .grid_span(characters, InlineExtent::zero())
            .ok_or_else(invalid_grid)?;
        let inline = line_extent
            .grid_span(columns, InlineExtent::zero())
            .ok_or_else(invalid_grid)?;
        let block = cell
            .block()
            .grid_span(lines, BlockExtent::zero())
            .ok_or_else(invalid_grid)?;
        Ok(Self {
            em,
            characters,
            lines,
            columns,
            line_gap: BlockExtent::zero(),
            column_gap: InlineExtent::zero(),
            line_extent,
            size: Size::new(inline, block)?,
            parallel: None,
        })
    }

    pub fn with_gaps(
        self,
        line_gap: BlockExtent,
        column_gap: InlineExtent,
    ) -> Result<Self, InputError> {
        let inline = self
            .line_extent
            .grid_span(self.columns, column_gap)
            .ok_or_else(invalid_grid)?;
        let block = Size::square(self.em)?
            .block()
            .grid_span(self.lines, line_gap)
            .ok_or_else(invalid_grid)?;
        let size = Size::new(self.combined(inline).ok_or_else(invalid_grid)?, block)?;
        Ok(Self {
            line_gap,
            column_gap,
            size,
            ..self
        })
    }

    fn combined(self, body: InlineExtent) -> Option<InlineExtent> {
        match self.parallel {
            None => Some(body),
            Some(area) => body.checked_add(area.reservation(self.em)?),
        }
    }

    pub fn with_parallel_area(mut self, area: ParallelNoteArea) -> Result<Self, InputError> {
        self.parallel = Some(area);
        self.with_gaps(self.line_gap, self.column_gap)
    }

    #[must_use]
    pub const fn parallel_area(self) -> Option<ParallelNoteArea> {
        self.parallel
    }

    #[must_use]
    pub const fn em(self) -> i32 {
        self.em
    }

    #[must_use]
    pub const fn characters_per_line(self) -> i32 {
        self.characters
    }

    #[must_use]
    pub const fn lines_per_column(self) -> i32 {
        self.lines
    }

    #[must_use]
    pub const fn columns(self) -> i32 {
        self.columns
    }

    #[must_use]
    pub const fn line_gap(self) -> BlockExtent {
        self.line_gap
    }

    #[must_use]
    pub const fn column_gap(self) -> InlineExtent {
        self.column_gap
    }

    #[must_use]
    pub const fn line_extent(self) -> InlineExtent {
        self.line_extent
    }

    #[must_use]
    pub const fn size(self) -> Size {
        self.size
    }

    #[must_use]
    pub fn line_origin(self, mode: WritingMode, column: i32, line: i32) -> Option<PagePoint> {
        self.body_origin(mode, (column, Self::left_page(mode, 1)), line)
    }

    const fn left_page(mode: WritingMode, page: usize) -> bool {
        match mode {
            WritingMode::HorizontalTb => page % 2 == 0,
            WritingMode::VerticalRl => page % 2 == 1,
        }
    }

    fn column_origin(self, column: i32, left: bool) -> Option<InlineOffset> {
        let start = self
            .line_extent
            .grid_origin(column, self.columns, self.column_gap)?;
        match self.parallel {
            Some(area) if area.leading(left) => Some(start.advanced_by(area.reservation(self.em)?)),
            _ => Some(start),
        }
    }

    fn body_origin(self, mode: WritingMode, address: (i32, bool), line: i32) -> Option<PagePoint> {
        if self
            .parallel
            .is_some_and(|area| area.writing_mode() != mode)
        {
            return None;
        }
        let (column, left) = address;
        let inline = self.column_origin(column, left)?;
        let cell = block_extent(self.em);
        match mode {
            WritingMode::HorizontalTb => {
                let down = cell.grid_origin(line, self.lines, self.line_gap)?;
                Some(PagePoint::horizontal(inline, down))
            },
            WritingMode::VerticalRl => {
                let reversed = self.lines.checked_sub(1)?.checked_sub(line)?;
                let across = cell.grid_origin(reversed, self.lines, self.line_gap)?;
                Some(PagePoint::vertical(across, inline))
            },
        }
    }

    #[must_use]
    pub const fn dimensions(self, mode: WritingMode) -> (i32, i32) {
        Self::physical_size(mode, self.size)
    }

    const fn physical_size(mode: WritingMode, size: Size) -> (i32, i32) {
        let inline = size.inline().units();
        let block = size.block().units();
        match mode {
            WritingMode::HorizontalTb => (inline, block),
            WritingMode::VerticalRl => (block, inline),
        }
    }
}
";
