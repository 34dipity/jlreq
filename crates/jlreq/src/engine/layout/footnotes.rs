// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reserve composed note lines and merge the selected placements with body lines.

use super::{
    DocumentTrace, LayoutEngine, LayoutError, LayoutState, MeasuredParagraph, ParagraphPlan,
    TextLine, incomplete_page, pair_placements,
};
use crate::pages::PageBody;
use crate::units::{Positive26_6, raw_inline_extent};
use crate::{Anchor, Document, FootnoteFragment, Rect};
use jlreq_core::{FootnotePlacement, PageGrid, PageLayout, PagePlan, PagePoint, PagePosition};
use std::collections::BTreeMap;

pub(super) fn set_measure(
    paragraph: &mut ParagraphPlan<'_>,
    document: &Document,
    grid: PageGrid,
) -> Result<(), LayoutError> {
    let start = paragraph.segment.content.start;
    let at = document
        .spans
        .partition_point(|(range, _)| range.end <= start);
    if let Some(size) = document
        .spans
        .get(at)
        .filter(|(range, _)| range.contains(&start))
        .and_then(|(_, style)| style.font_size)
    {
        paragraph.cell = size;
    }
    let (measure, _) = grid
        .footnote_measure(paragraph.cell.inline_extent())
        .ok_or_else(|| {
            LayoutError::invalid_document(
                jlreq_core::PageError::NoPlacement.code(),
                Some(paragraph.segment.content.clone()),
                "the column cannot hold a footnote character",
            )
        })?;
    paragraph.line_extent = measure;
    Ok(())
}

pub(super) struct Note<'a> {
    anchor: &'a Anchor,
    cell: Positive26_6,
    lines: Vec<Option<TextLine>>,
    last: Option<usize>,
}

impl LayoutEngine {
    pub(super) fn compose_note<'a>(
        &mut self,
        input: (&'a Anchor, MeasuredParagraph<'_>),
        state: &mut LayoutState<'_>,
        trace: &mut DocumentTrace,
    ) -> Result<Note<'a>, LayoutError> {
        let (anchor, measured) = input;
        let cell = measured.plan.cell;
        let rows = self.compose_fixed(measured, state, trace)?;
        Ok(Note {
            anchor,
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
            .map(|line| (note.cell.inline_extent(), line.block_extent_fixed()))
            .collect::<Vec<_>>();
        plan = plan.with_footnote(index, note.anchor.offset(), &rows)?;
    }
    Ok(plan)
}

struct Row {
    line: TextLine,
    position: PagePosition,
    note: Option<(usize, Option<PagePoint>)>,
}

#[derive(Default)]
pub(super) struct Rows(Vec<Row>);

impl Rows {
    pub(super) fn add(
        &mut self,
        body: Vec<TextLine>,
        layout: &PageLayout,
        notes: &mut [Note<'_>],
    ) -> Result<(), LayoutError> {
        for (line, &position) in pair_placements(body, layout.positions())? {
            self.0.push(Row {
                line,
                position,
                note: None,
            });
        }
        for &(id, placement) in layout.footnotes() {
            let FootnotePlacement::Note {
                index,
                position,
                rule,
            } = placement
            else {
                return Err(incomplete_page());
            };
            let line = notes
                .get_mut(id)
                .and_then(|item| item.lines.get_mut(index))
                .and_then(Option::take)
                .ok_or_else(incomplete_page)?;
            self.0.push(Row {
                line,
                position,
                note: Some((id, rule)),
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
        if !notes.is_empty() {
            self.0
                .sort_by_key(|r| (r.position.page(), r.position.column(), r.note.is_some()));
        }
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
        for Row {
            mut line,
            position,
            note,
        } in self.0
        {
            let index = state.lines.len();
            line.on_page(position, grid.em())?;
            while objects
                .peek()
                .is_some_and(|t| (t.page(), t.column()) < (position.page(), position.column()))
            {
                let at = objects.next().ok_or_else(incomplete_page)?;
                PageBody::include(&mut state.pages, at, index..index)?;
            }
            PageBody::record(&mut state.pages, position, index)?;
            if let Some((id, rule)) = note {
                let source = notes.get_mut(id).ok_or_else(incomplete_page)?;
                let separator = rule.map(|p| {
                    let (x, y) = p.coordinates();
                    Rect::from_fixed(x, y, length, 1)
                });
                FootnoteFragment::record(
                    &mut state.footnotes,
                    &mut source.last,
                    (position, separator),
                    index,
                )?;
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
