// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Connect measured lines to footnote marks and physical continuations.

use super::validation::{DocumentInput, FigureInput, NoteInput, TableInput};
use super::{RunError, Unanswered, compose_block, layout_json, position_rows, spreads_json};
use jlreq_core::{
    BlockExtent, FlowLine, FootnoteLine, FootnotePlacement, InlineExtent, PageElement,
    PageElementKind, PageGrid, PagePoint, PagePosition, PlacedElement,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

struct Fragment<'a> {
    note: &'a NoteInput<'a>,
    anchor: usize,
    model: FootnoteLine,
    size: (InlineExtent, BlockExtent),
    line: Value,
    leading: bool,
    trailing: bool,
}

#[derive(Default)]
struct Contents<'a> {
    marks: BTreeMap<(&'a str, usize), usize>,
    body: Vec<FlowLine>,
    lines: Vec<Value>,
    notes: Vec<Fragment<'a>>,
    reports: Vec<Value>,
}

fn refusal(id: &str, code: &str, range: std::ops::Range<usize>) -> Value {
    json!({"refusal":{"block_id":id,"code":code,"range":[range.start,range.end]}})
}

impl<'a> Contents<'a> {
    fn target(&self, target: &str, byte: usize) -> Result<usize, RunError> {
        let Some((_, &index)) = self.marks.range((target, 0)..=(target, byte)).next_back() else {
            return Err("missing footnote mark".into());
        };
        let row = self.body.get(index).ok_or("missing footnote line")?;
        if !row.range().contains(&byte) {
            return Err("unplaced footnote mark".into());
        }
        Ok(index)
    }

    fn collect(&mut self, input: &'a DocumentInput<'a>) -> Result<Option<Value>, RunError> {
        self.collect_at(input, None)
    }

    fn collect_at(
        &mut self,
        input: &'a DocumentInput<'a>,
        indexes: Option<&BTreeMap<&str, usize>>,
    ) -> Result<Option<Value>, RunError> {
        let body = input
            .blocks
            .iter()
            .filter(|_| indexes.is_none())
            .map(|b| (b.id, &b.paragraph, None));
        let notes = input.notes.iter().map(|n| (n.id, &n.paragraph, Some(n)));
        for (ordinal, (id, text, note)) in body.chain(notes).enumerate() {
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
                if let Some(mark) = note {
                    let anchor = if let Some(ids) = indexes {
                        *ids.get(mark.target).ok_or("missing footnote reference")?
                    } else {
                        self.target(mark.target, mark.byte)?
                    };
                    self.append((mark, anchor), row, value)?;
                } else {
                    self.marks.insert((id, row.range().start), self.body.len());
                    let model = FlowLine::new(row.range(), row.block_extent(), ordinal)
                        .map_err(|err| err.to_string())?;
                    self.body.push(model);
                    self.lines.push(json!({"block_id":id,"line":value}));
                }
            }
        }
        self.notes.sort_by_key(|f| (f.anchor, f.note.byte));
        Ok(None)
    }

    fn reserve_notes(
        &self,
        mut plan: jlreq_core::PagePlan,
    ) -> Result<jlreq_core::PagePlan, RunError> {
        for group in self.notes.chunk_by(|a, b| a.note.id == b.note.id) {
            let first = group.first().ok_or("empty footnote")?;
            let sizes = group.iter().map(|part| part.size).collect::<Vec<_>>();
            plan = plan
                .with_footnote(first.anchor, first.note.byte, &sizes)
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
        for &(source, item) in results.iter().flat_map(jlreq_core::PageLayout::footnotes) {
            let FootnotePlacement::Note {
                index,
                position,
                rule,
            } = item
            else {
                return Err("missing placed note".into());
            };
            let global = offsets
                .get(source)
                .and_then(|i| i.checked_add(index))
                .ok_or("invalid footnote index")?;
            if global != parts.len() {
                return Err("changed footnote order".into());
            }
            parts.push(FootnotePlacement::Note {
                index: global,
                position,
                rule,
            });
        }
        if parts.len() != self.notes.len() {
            return Err("unplaced footnote".into());
        }
        out.rows.extend(place(self, &parts, grid)?);
        out.positions
            .extend(parts.into_iter().map(FootnotePlacement::position));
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
        let body = self
            .body
            .iter()
            .position(|line| line.block_extent() > grid.size().block());
        let first_unplaced = self.notes.iter().find(|part| !part.model.fits_column(grid));
        let (id, line) = match (body, first_unplaced) {
            (Some(index), part) if part.is_none_or(|note| note.anchor >= index) => {
                let row = self.lines.get(index)?;
                (row.get("block_id")?.as_str()?, row.get("line")?)
            },
            (_, Some(note)) => (note.note.id, &note.line),
            _ => return None,
        };
        Some(
            json!({"refusal":{"block_id":id,"code":"layout.footnote-does-not-fit","range":line.get("range")?}}),
        )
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

fn separator(point: PagePoint, grid: PageGrid) -> Value {
    let (x, y) = point.coordinates();
    let length = grid.line_extent().units().div_euclid(3).max(1);
    json!({"x":x,"y":y,"length":length,"thickness":1})
}

fn place(
    contents: &Contents<'_>,
    output: &[FootnotePlacement],
    grid: PageGrid,
) -> Result<Vec<Value>, RunError> {
    let mut addresses = Vec::new();
    for row in output {
        if let FootnotePlacement::Note { position, .. } = row {
            addresses.push(*position);
        }
    }
    let mut rows = Vec::with_capacity(output.len());
    for row in output {
        match *row {
            FootnotePlacement::Body { index, .. } => {
                rows.push(contents.lines.get(index).ok_or("missing body row")?.clone());
            },
            FootnotePlacement::Note {
                index,
                position,
                rule,
            } => {
                let part = contents.notes.get(index).ok_or("missing note row")?;
                let mark = part.note;
                let previous = if part.leading {
                    None
                } else {
                    address(
                        index.checked_sub(1).and_then(|i| addresses.get(i)),
                        position,
                    )
                };
                let next = if part.trailing {
                    None
                } else {
                    address(
                        index.checked_add(1).and_then(|i| addresses.get(i)),
                        position,
                    )
                };
                let data = json!({
                    "previous":previous,"next":next,
                    "rule":rule.map(|point|separator(point,grid)),
                    "anchor":{"block_id":mark.target,"offset":mark.byte},
                });
                rows.push(json!({"block_id":mark.id,"line":part.line,"footnote":data}));
            },
            _ => return Err("unrecognized note placement".into()),
        }
    }
    Ok(rows)
}

pub(super) fn respond(
    input: &DocumentInput<'_>,
    grid: PageGrid,
    geometry: &Value,
) -> Result<Value, RunError> {
    let mut contents = Contents::default();
    if let Some(answer) = contents.collect(input)? {
        return Ok(answer);
    }
    if let Some(refused) = contents.overflow(grid) {
        return Ok(refused);
    }
    let notes = contents
        .notes
        .iter()
        .map(|part| part.model)
        .collect::<Vec<_>>();
    let output = grid
        .place_footnotes(&contents.body, &notes)
        .map_err(|error| error.to_string())?;
    let positions = output
        .iter()
        .copied()
        .map(FootnotePlacement::position)
        .collect::<Vec<_>>();
    let mut rows = place(&contents, &output, grid)?;
    position_rows(&mut rows, &positions)?;
    let spreads = spreads_json(&positions)?;
    Ok(json!({"grid":geometry,"lines":rows,"spreads":spreads,"diagnostics":contents.reports}))
}

pub(super) fn paginate(input: &DocumentInput<'_>, geometry: &Value) -> Result<Value, RunError> {
    let (grid, _, minima) = input.grid.ok_or("missing page grid")?;
    let mut plan = jlreq_core::PagePlan::new(grid).with_minima(minima.0, minima.1);
    let mut paragraphs = Vec::new();
    let mut indexes = BTreeMap::new();
    for (index, block) in input.blocks.iter().enumerate() {
        let parts = match super::parse_request(&block.paragraph) {
            Ok(parts) => parts,
            Err(Unanswered::Refused { code, range }) => return Ok(refusal(block.id, code, range)),
            Err(Unanswered::Invalid(error)) => return Err(error.into()),
        };
        if let Some(heading) = block.heading {
            if parts.0.text().source().is_empty() {
                return Ok(refusal(block.id, "layout.heading-does-not-fit", 0..0));
            }
            plan = plan
                .with_heading(index, heading)
                .map_err(|e| e.code().as_str())?;
        }
        indexes.insert(block.id, index);
        paragraphs.push(parts);
    }
    for (anchor, item, wrap) in &input.figures {
        if item.position(grid, grid.size().block()).is_none() {
            return Ok(refusal(anchor.id, "layout.illustration-does-not-fit", 0..0));
        }
        let index = indexes
            .get(anchor.target)
            .ok_or("missing illustration source")?;
        let Some((_, wrapped_item)) = wrap else {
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
        plan = plan.with_block_illustration(*index, anchor.byte, *wrapped_item);
    }
    let mut notes = Contents::default();
    if let Some(error) = notes
        .collect_at(input, Some(&indexes))?
        .or_else(|| notes.overflow(grid))
    {
        return Ok(error);
    }
    if let Some(part) = notes.notes.iter().find(|f| {
        input
            .blocks
            .get(f.anchor)
            .is_some_and(|b| b.heading.is_some())
    }) {
        return Ok(
            json!({"refusal":{"block_id":part.note.id,"code":"layout.footnote-does-not-fit","range":part.line.get("range")}}),
        );
    }
    plan = notes.reserve_notes(plan)?;
    for table in &input.tables {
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

fn page_failure(
    input: &DocumentInput<'_>,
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
    input: &DocumentInput<'_>,
    geometry: &Value,
    results: &[jlreq_core::PageLayout],
    notes: Contents<'_>,
) -> Result<Value, RunError> {
    let (grid, _, _) = input.grid.ok_or("missing grid")?;
    let (wrapped, relative) = (0..input.figures.len())
        .partition(|i| input.figures.get(*i).is_some_and(|f| f.2.is_some()));
    let mut out = PageRows {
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
    wrapped: Vec<usize>,
    relative: Vec<usize>,
    rows: Vec<Value>,
    diagnostics: Vec<Value>,
    positions: Vec<PagePosition>,
    count: usize,
}

impl PageRows {
    fn table(&mut self, table: &TableInput<'_>, group: &[(usize, jlreq_core::TableFragment)]) {
        let mut previous = None;
        let mut parts = group.iter().peekable();
        while let Some((_, part)) = parts.next() {
            let current = part.position();
            let next = parts.peek().map(|(_, later)| later.position());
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

    fn push(
        &mut self,
        input: &DocumentInput<'_>,
        block: &super::validation::DocumentBlock<'_>,
        result: &jlreq_core::PageLayout,
    ) -> Result<(), RunError> {
        let id = block.id;
        let layout = layout_json(result.layout());
        self.diagnostics.extend(
            layout
                .get("diagnostics")
                .and_then(Value::as_array)
                .ok_or("missing diagnostics")?
                .iter()
                .map(|diagnostic| json!({"block_id":id,"diagnostic":diagnostic})),
        );
        let lines = layout
            .get("lines")
            .and_then(Value::as_array)
            .ok_or("missing line")?;
        let mut figures = result.illustrations().iter().peekable();
        let mut plates = result.relative_illustrations().iter().peekable();
        let mut tables = result.tables().chunk_by(|a, b| a.0 == b.0).peekable();
        for (n, ((line, body), (position, measure))) in lines
            .iter()
            .zip(result.layout().lines())
            .zip(result.positions().iter().zip(result.measures()))
            .enumerate()
        {
            while let Some(&&(index, at)) = figures.peek() {
                let (anchor, item, wrap) = self
                    .wrapped
                    .get(index)
                    .and_then(|i| input.figures.get(*i))
                    .ok_or("missing illustration")?;
                if anchor.target != id || !body.range().contains(&anchor.byte) {
                    break;
                }
                let (side, _) = wrap.as_ref().ok_or("missing side")?;
                self.rows.push(illustration(anchor, item.size(), side));
                self.positions.push(at);
                figures.next().ok_or("missing illustration")?;
                self.count = self.count.checked_add(1).ok_or("too many illustrations")?;
            }
            let mut row = json!({"block_id":id,"line":line});
            if !self.wrapped.is_empty() && block.heading.is_none() {
                let fields = row.as_object_mut().ok_or("missing document row")?;
                fields.insert("measure".into(), Value::from(measure.units()));
            }
            self.rows.push(row);
            self.positions.push(*position);
            if block.heading.is_some() && n.checked_add(1) != Some(lines.len()) {
                continue;
            }
            while let Some(&&(index, at, kind)) = plates.peek() {
                let pic = self
                    .relative
                    .get(index)
                    .and_then(|i| input.figures.get(*i))
                    .ok_or("missing picture")?;
                if pic.0.target != id || pic.0.byte >= body.range().end {
                    break;
                }
                self.rows.push(figure_row(pic, kind)?);
                self.positions.push(at);
                plates.next().ok_or("missing picture")?;
                self.count = self.count.checked_add(1).ok_or("too many illustrations")?;
            }
            while let Some(&(index, _)) = tables.peek().and_then(|g| g.first()) {
                let table = input.tables.get(index).ok_or("missing table")?;
                if table.mark.target != id || !body.range().contains(&table.mark.byte) {
                    break;
                }
                self.table(table, tables.next().ok_or("missing table part")?);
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

#[derive(Clone, Copy)]
enum Source<'a> {
    Text(usize),
    Note(usize),
    Picture(&'a FigureInput<'a>),
    Table(&'a TableInput<'a>),
}

type Timeline<'a> = Vec<(Source<'a>, PageElement<'a>)>;

struct Sequence<'a> {
    contents: &'a Contents<'a>,
    input: &'a DocumentInput<'a>,
    depths: Vec<BlockExtent>,
}

impl<'a> Sequence<'a> {
    fn timeline(&'a self) -> Result<Timeline<'a>, RunError> {
        let mut marks = BTreeMap::<usize, Vec<_>>::new();
        for (index, note) in self.contents.notes.iter().enumerate() {
            marks.entry(note.anchor).or_default().push((
                note.note.byte,
                Source::Note(index),
                PageElement::Footnote(note.model),
            ));
        }
        for picture in &self.input.figures {
            let line = self.contents.target(picture.0.target, picture.0.byte)?;
            marks.entry(line).or_default().push((
                picture.0.byte,
                Source::Picture(picture),
                PageElement::Illustration(picture.1),
            ));
        }
        for table in &self.input.tables {
            let line = self.contents.target(table.mark.target, table.mark.byte)?;
            marks.entry(line).or_default().push((
                table.mark.byte,
                Source::Table(table),
                PageElement::Table(table.into()),
            ));
        }
        let mut events = Vec::new();
        let mut first = 0_usize;
        for rows in self
            .contents
            .body
            .chunk_by(|a, b| a.paragraph() == b.paragraph())
        {
            let source = rows.first().ok_or("empty run")?.paragraph();
            let block = self
                .input
                .blocks
                .get(source)
                .ok_or("missing source block")?;
            let end = first.checked_add(rows.len()).ok_or("too many rows")?;
            if let Some(head) = block.heading {
                let sizes = self
                    .depths
                    .get(first..end)
                    .ok_or("missing heading depths")?;
                events.push((Source::Text(first), PageElement::Heading(head, sizes)));
            }
            for i in first..end {
                if block.heading.is_none() {
                    events.push((
                        Source::Text(i),
                        PageElement::Line(*self.depths.get(i).ok_or("missing line depth")?),
                    ));
                }
                if let Some(mut here) = marks.remove(&i) {
                    here.sort_by_key(|(offset, _, _)| *offset);
                    events.extend(here.into_iter().map(|(_, key, element)| (key, element)));
                }
            }
            first = end;
        }
        if !marks.is_empty() {
            return Err("an anchor has no placement".into());
        }
        Ok(events)
    }

    fn refused(&self, event: &(Source<'a>, PageElement<'a>)) -> Result<Value, RunError> {
        Ok(match event.0 {
            Source::Note(i) => {
                let part = self.contents.notes.get(i).ok_or("missing note")?;
                json!({"refusal":{"block_id":part.note.id,"code":"layout.footnote-does-not-fit","range":part.line.get("range")}})
            },
            Source::Table(table) => refusal(table.mark.id, "layout.table-does-not-fit", 0..0),
            Source::Picture((mark, _, _)) => {
                refusal(mark.id, "layout.illustration-does-not-fit", 0..0)
            },
            Source::Text(i) => {
                let row = self.contents.body.get(i).ok_or("missing line")?;
                let block = self
                    .input
                    .blocks
                    .get(row.paragraph())
                    .ok_or("missing block")?;
                let end = block
                    .paragraph
                    .get("source")
                    .and_then(Value::as_str)
                    .ok_or("missing text")?
                    .len();
                if block.heading.is_some() {
                    refusal(block.id, "layout.heading-does-not-fit", 0..end)
                } else {
                    refusal(block.id, "layout.line-does-not-fit", row.range())
                }
            },
        })
    }
}

type Links = (Option<[usize; 2]>, Option<[usize; 2]>);

fn table_links(placed: &[PlacedElement]) -> Vec<Links> {
    let mut links = vec![(None, None); placed.len()];
    let mut last = BTreeMap::<usize, (usize, PagePosition)>::new();
    for (i, row) in placed.iter().enumerate() {
        if matches!(row.kind(), PageElementKind::Table(_)) {
            let at = row.position();
            if let Some((prior, other)) = last.insert(row.index(), (i, at)) {
                if let Some(link) = links.get_mut(prior) {
                    link.1 = address(Some(&at), other);
                }
                if let Some(link) = links.get_mut(i) {
                    link.0 = address(Some(&other), at);
                }
            }
        }
    }
    links
}

fn render_elements(
    contents: &Contents<'_>,
    grid: PageGrid,
    events: &Timeline<'_>,
    placed: &[PlacedElement],
) -> Result<Vec<Value>, RunError> {
    let mut occurrences = Vec::new();
    for row in placed {
        if let PageElementKind::Footnote(rule) = row.kind() {
            let Some((Source::Note(index), _)) = events.get(row.index()) else {
                return Err("missing footnote source".into());
            };
            occurrences.push(FootnotePlacement::Note {
                index: *index,
                position: row.position(),
                rule: *rule,
            });
        }
    }
    let mut notes = place(contents, &occurrences, grid)?.into_iter();
    let mut rows = Vec::new();
    for (item, (previous, next)) in placed.iter().zip(table_links(placed)) {
        let (source, _) = events.get(item.index()).ok_or("unknown source item")?;
        let line = match (source, item.kind()) {
            (Source::Text(i), PageElementKind::Heading(n)) => contents
                .lines
                .get(i.checked_add(*n).ok_or("too many heading lines")?)
                .ok_or("missing heading")?
                .clone(),
            (Source::Text(i), PageElementKind::Line) => {
                contents.lines.get(*i).ok_or("missing body")?.clone()
            },
            (Source::Picture(picture), PageElementKind::Illustration(placement)) => {
                figure_row(picture, *placement)?
            },
            (Source::Note(_), PageElementKind::Footnote(_)) => {
                notes.next().ok_or("missing note")?
            },
            (Source::Table(table), PageElementKind::Table(part)) => {
                fragment_row(table, part, previous, next)
            },
            _ => return Err("changed source identity".into()),
        };
        rows.push(line);
    }
    Ok(rows)
}

pub(super) fn combined(input: &DocumentInput<'_>, geometry: &Value) -> Result<Value, RunError> {
    let (grid, mode, _) = input.grid.ok_or("missing page")?;
    let mut contents = Contents::default();
    if let Some(answer) = contents.collect(input)? {
        return Ok(answer);
    }
    let sequence = Sequence {
        input,
        contents: &contents,
        depths: contents.body.iter().map(FlowLine::block_extent).collect(),
    };
    let events = sequence.timeline()?;
    let elements = events.iter().map(|(_, item)| *item).collect::<Vec<_>>();
    let placed = match grid.place_elements(mode, &elements) {
        Ok(items) => items,
        Err(error) => return sequence.refused(events.get(error.index()).ok_or("unknown refusal")?),
    };
    let mut rows = render_elements(&contents, grid, &events, &placed)?;
    let positions = placed
        .iter()
        .map(PlacedElement::position)
        .collect::<Vec<_>>();
    position_rows(&mut rows, &positions)?;
    let spreads = spreads_json(&positions)?;
    Ok(json!({"grid":geometry,"lines":rows,"spreads":spreads,"diagnostics":contents.reports}))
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
        "size":{"inline":table.inline.units(),"block":part.depth().units()},
        "rows":[range.start,range.end],
        "caption":part.has_caption(),"header":part.has_header(),
        "leading_rule":part.leading_rule(),"trailing_rule":part.trailing_rule(),
        "previous":previous,"next":next
    }})
}

pub(super) fn tabulated(input: &DocumentInput<'_>, geometry: &Value) -> Result<Value, RunError> {
    let (grid, mode, _) = input.grid.ok_or("missing table grid")?;
    let mut cursor = jlreq_core::PageCursor::new(grid, mode);
    let mut contents = Contents::default();
    if let Some(answer) = contents.collect(input)? {
        return Ok(answer);
    }
    let mut by_line = BTreeMap::<usize, Vec<_>>::new();
    for table in &input.tables {
        let index = contents.target(table.mark.target, table.mark.byte)?;
        by_line.entry(index).or_default().push(table);
    }
    let mut rows = Vec::new();
    let mut positions = Vec::new();
    for (i, line) in contents.lines.into_iter().enumerate() {
        rows.push(line);
        positions.push(cursor.body_line().ok_or("too many pages")?);
        let Some(mut group) = by_line.remove(&i) else {
            continue;
        };
        group.sort_by_key(|table| table.mark.byte);
        for table in group {
            let Some(parts) = cursor.table(table.into()) else {
                return Ok(refusal(table.mark.id, "layout.table-does-not-fit", 0..0));
            };
            let mut previous = None;
            let mut iter = parts.iter().peekable();
            while let Some(part) = iter.next() {
                let current = part.position();
                let next = iter.peek().map(|later| later.position());
                rows.push(fragment_row(
                    table,
                    part,
                    address(previous.as_ref(), current),
                    address(next.as_ref(), current),
                ));
                positions.push(current);
                previous = Some(current);
            }
        }
    }
    if !by_line.is_empty() {
        return Err("unplaced table".into());
    }
    position_rows(&mut rows, &positions)?;
    let spreads = spreads_json(&positions)?;
    Ok(json!({"grid":geometry,"lines":rows,"spreads":spreads,"diagnostics":contents.reports}))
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
    Ok(illustration(figure, item.size(), placement))
}

fn illustration(
    figure: &super::validation::AnchorInput<'_>,
    size: jlreq_core::Size,
    placement: &str,
) -> Value {
    json!({"block_id":figure.id,"illustration":{
        "anchor":{"block_id":figure.target,"offset":figure.byte},
        "size":{"inline":size.inline().units(),"block":size.block().units()},
        "placement":placement,
    }})
}

pub(super) fn illustrated(input: &DocumentInput<'_>, geometry: &Value) -> Result<Value, RunError> {
    let (grid, mode, _) = input.grid.ok_or("missing grid for an illustration")?;
    let mut contents = Contents::default();
    if let Some(answer) = contents.collect(input)? {
        return Ok(answer);
    }
    let mut items = Vec::new();
    for figure in &input.figures {
        let anchor = contents.target(figure.0.target, figure.0.byte)?;
        items.push((anchor, figure));
    }
    items.sort_by_key(|(anchor, (figure, _, _))| (*anchor, figure.byte));
    let mut marks = Vec::new();
    for &(anchor, (figure, item, _)) in &items {
        if item.position(grid, grid.size().block()).is_none() {
            return Ok(refusal(figure.id, "layout.illustration-does-not-fit", 0..0));
        }
        marks.push((anchor, *item));
    }
    let result = grid
        .place_illustrations(mode, &contents.body, &marks)
        .map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    let mut positions = Vec::new();
    for row in result {
        let data = match row {
            jlreq_core::IllustratedRow::Text { line, .. } => {
                contents.lines.get(line).ok_or("missing line")?.clone()
            },
            jlreq_core::IllustratedRow::Figure {
                index, placement, ..
            } => {
                let (_, figure) = items.get(index).ok_or("missing illustration")?;
                figure_row(figure, placement)?
            },
            _ => return Err("unknown illustration row".into()),
        };
        rows.push(data);
        positions.push(row.position());
    }
    position_rows(&mut rows, &positions)?;
    let spreads = spreads_json(&positions)?;
    Ok(json!({"grid":geometry,"lines":rows,"spreads":spreads,"diagnostics":contents.reports}))
}
