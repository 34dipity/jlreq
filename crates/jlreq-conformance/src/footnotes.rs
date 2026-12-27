// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Connect measured lines to footnote marks and physical continuations.

mod tables;

use super::validation::{FigureInput, NoteInput, TableInput};
use super::{
    LayoutDocument, RunError, Unanswered, compose_block, layout_json, position_rows, spreads_json,
};
use jlreq_core::{
    BlockExtent, FootnoteLine, FootnotePlacement, InlineExtent, PageGrid, PagePoint, PagePosition,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tables::PageTable;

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
            let outside =
                matches!(heading, MeasuredHeading::Spanning(h) if h.measure(grid).is_none());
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
