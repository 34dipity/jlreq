// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reserve composed note lines and merge the selected placements with body lines.

pub(super) mod parallel;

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
    grid: PageGrid,
) -> Result<(), LayoutError> {
    let (measure, _) = grid
        .footnote_measure(paragraph.cell.inline_extent())
        .ok_or_else(|| {
            LayoutError::invalid_document(
                jlreq_core::PageError::NoPlacement.code(),
                Some(paragraph.segment.content.clone()),
                "the column cannot hold a note character",
            )
        })?;
    paragraph.line_extent = measure;
    Ok(())
}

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
            .map(|line| (note.cell.inline_extent(), line.block_extent_fixed()))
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
        for &(id, placement) in layout.footnotes().iter().chain(layout.sidenotes()) {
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
                source: Source::Margin(id, rule),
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
                    FootnoteFragment::record(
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
