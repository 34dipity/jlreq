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
    side: bool,
    lines: Vec<FootnoteLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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
        self,
        paragraph: usize,
        byte: usize,
        lines: &[(InlineExtent, BlockExtent)],
    ) -> Result<Self, InputError> {
        self.with_note((paragraph, byte), lines, false)
    }

    /// Attach measured note lines to an earlier cluster in vertical text.
    /// The reference offset counts bytes within the paragraph.
    /// Each line gives the cell width and the depth.
    ///
    /// # Errors
    ///
    /// Requires a nonempty note with positive measurements.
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
                notes.push((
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

#[cfg(test)]
mod tests {
    use super::{NoteRow, PagePlan, PageSlot, Vec};
    use crate::PageGrid;

    #[test]
    fn ending_a_block_must_account_for_each_pending_sidenote() {
        let plan = PagePlan::new(PageGrid::new(8, 4, 4, 2).expect("grid"));
        let at = PageSlot {
            ordinal: 1,
            used: 2,
        };
        let missing = NoteRow {
            ordinal: 1,
            note: 0,
            row: 0,
        };
        let mut rows = Vec::new();
        let mut offsets = Vec::new();
        for (pending, expected) in [(None, Some((at, 0))), (Some(missing), None)] {
            assert_eq!(
                plan.end_sidenotes((at, &mut None), (pending, 0), (&mut rows, &mut offsets)),
                expected
            );
            assert!(rows.is_empty());
            assert!(offsets.is_empty());
        }
    }
}
