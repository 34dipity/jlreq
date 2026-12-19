// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Align a separate parallel note band after selecting the body breaks.

#[cfg(kani)]
mod kani_laws;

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
        line.block_extent_fixed(),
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
        let positions = if area.uses_spread() {
            grid.place_vertical_parallel_notes_by_spread(&lines)?
        } else {
            grid.place_parallel_notes(&lines)?
        };
        if positions.len() != texts.len() {
            return Err(incomplete_page());
        }
        for ((id, line), (page, start)) in texts.into_iter().zip(positions) {
            let position = grid
                .parallel_position(page, start, line.block_extent_fixed())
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
