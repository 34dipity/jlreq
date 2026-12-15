// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Carry whole note lines while the page search still has a choice of body breaks.

use super::{PageError, PageLayout, PagePlan, PageSlot, SpanColumns};
use crate::axis::{BlockExtent, InlineExtent, block_extent};
use crate::model::{InputError, InputErrorCode, ShapedText, WritingMode};
use crate::region::{FootnoteLine, FootnotePlacement};
use alloc::vec::Vec;
use core::ops::Range;

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Note {
    mark: (usize, usize),
    id: usize,
    lines: Vec<FootnoteLine>,
}

#[derive(Clone, Copy)]
pub(crate) struct NoteRow {
    ordinal: usize,
    note: usize,
    row: usize,
}

pub(crate) struct ReleasedNotes {
    pub(crate) at: PageSlot,
    pub(crate) remaining: Option<BlockExtent>,
    pub(crate) placed: Vec<NoteRow>,
    pub(crate) slack: u128,
}

impl PagePlan {
    /// Attach one or more measured footnote lines to a body cluster.
    /// Give each line's cell width and depth in reading order.
    ///
    /// # Errors
    ///
    /// Requires a nonempty note with positive measurements.
    pub fn with_footnote(
        mut self,
        paragraph: usize,
        byte: usize,
        lines: &[(InlineExtent, BlockExtent)],
    ) -> Result<Self, InputError> {
        if lines.is_empty() {
            return Err(InputError::new(
                InputErrorCode::EmptyConstruct,
                None,
                "a footnote requires at least one line",
            ));
        }
        let mark = (paragraph, byte);
        let id = self.notes.len();
        let lines = lines
            .iter()
            .map(|&(cell, depth)| FootnoteLine::new(id, cell, depth))
            .collect::<Result<_, _>>()?;
        let index = self.notes.partition_point(|n| n.mark <= mark);
        self.notes.insert(index, Note { mark, id, lines });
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
            if mode != WritingMode::HorizontalTb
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
        loop {
            let before = out.remaining.unwrap_or(full);
            if let Some(left) = line.take(before, out.remaining.is_none())
                && self.above_notes(out.at, Some(left), false)
            {
                out.remaining = Some(left);
                break;
            }
            if out.at.used == 0_i32 && out.remaining.is_none() {
                return None;
            }
            let (next, cost) = spans.carry(self, out.at, out.remaining)?;
            out.slack = out.slack.checked_add(cost)?;
            out.at = next;
            out.remaining = None;
        }
        out.placed.push(NoteRow {
            ordinal: out.at.ordinal,
            ..position
        });
        Some(())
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

    pub(crate) fn place_notes(&self, placed: &[NoteRow], pages: &mut [PageLayout]) -> Option<()> {
        for group in placed.chunk_by(|a, b| a.ordinal == b.ordinal) {
            let lines = group
                .iter()
                .map(|n| self.notes.get(n.note)?.lines.get(n.row).copied())
                .collect::<Option<Vec<_>>>()?;
            let rows = self.grid.bottom_notes(group.first()?.ordinal, &lines)?;
            if group.len() != rows.len() {
                return None;
            }
            for (address, part) in group.iter().zip(rows) {
                let FootnotePlacement::Note { position, rule, .. } = part else {
                    return None;
                };
                let source = self.notes.get(address.note)?;
                pages.get_mut(source.mark.0)?.footnotes.push((
                    source.id,
                    FootnotePlacement::Note {
                        index: address.row,
                        position,
                        rule,
                    },
                ));
            }
        }
        Some(())
    }
}
