// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Connect measured lines to footnote marks and physical continuations.

use super::validation::{DocumentInput, FigureInput, NoteInput};
use super::{RunError, Unanswered, compose_block, layout_json, position_rows, spreads_json};
use jlreq_core::{
    FlowLine, FootnoteLine, FootnotePlacement, InlineExtent, PageGrid, PagePoint, PagePosition,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

struct Fragment<'a> {
    note: &'a NoteInput<'a>,
    anchor: usize,
    model: FootnoteLine,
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
        let body = input.blocks.iter().map(|b| (b.id, &b.paragraph, None));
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
                    self.append(mark, row, value)?;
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
        note: &'a NoteInput<'a>,
        row: &jlreq_core::Line,
        line: Value,
    ) -> Result<(), RunError> {
        let anchor = self.target(note.target, note.byte)?;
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

fn fragment_row(
    table: &super::validation::TableInput<'_>,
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
    let (grid, mode) = input.grid.ok_or("missing table grid")?;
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
    (figure, item): &FigureInput<'_>,
    kind: jlreq_core::IllustrationPosition,
) -> Result<Value, RunError> {
    let size = item.size();
    let placement = match kind {
        jlreq_core::IllustrationPosition::AfterReference => "after-reference",
        jlreq_core::IllustrationPosition::ColumnFoot => "column-foot",
        jlreq_core::IllustrationPosition::NextColumn => "next-column",
        _ => return Err("unknown illustration position".into()),
    };
    Ok(json!({"block_id":figure.id,"illustration":{
        "anchor":{"block_id":figure.target,"offset":figure.byte},
        "size":{"inline":size.inline().units(),"block":size.block().units()},
        "placement":placement,
    }}))
}

pub(super) fn illustrated(input: &DocumentInput<'_>, geometry: &Value) -> Result<Value, RunError> {
    let (grid, mode) = input.grid.ok_or("missing grid for an illustration")?;
    let mut contents = Contents::default();
    if let Some(answer) = contents.collect(input)? {
        return Ok(answer);
    }
    let mut items = Vec::new();
    for figure in &input.figures {
        let anchor = contents.target(figure.0.target, figure.0.byte)?;
        items.push((anchor, figure));
    }
    items.sort_by_key(|(anchor, (figure, _))| (*anchor, figure.byte));
    let mut marks = Vec::new();
    for &(anchor, (figure, item)) in &items {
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
