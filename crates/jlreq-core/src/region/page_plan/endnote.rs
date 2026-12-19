// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Endnote measures for [JLReq §4.2.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_endnotes_in_vertical_writing_mode_or_horizontal_writing_mode).

use super::{ColumnMeasure, LineSpace, PageCursor, PageGrid, PagePlan, PagePosition, PageSlot};
use crate::axis::{BlockExtent, BlockOffset, InlineExtent, block_extent, inline_extent};
use crate::model::{InputError, InputErrorCode, WritingMode};
use alloc::vec::Vec;

#[cfg(kani)]
mod kani_laws;

/// Line length, hanging indent, and line gap for an endnote.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct Endnote {
    first: Option<i32>,
    single: bool,
    gap: Option<BlockExtent>,
}

impl Endnote {
    /// Use an indent near two body ems and two extra cells on later lines.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            first: None,
            single: false,
            gap: None,
        }
    }

    /// Choose the first line length in endnote cells.
    ///
    /// # Errors
    /// Returns an input error for a nonpositive count.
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

    /// Indent continuations by one additional endnote cell.
    #[must_use]
    pub const fn with_single_cell_indent(mut self) -> Self {
        self.single = true;
        self
    }

    /// Choose the gap between two lines of the note.
    ///
    /// # Errors
    /// Returns an input error for a negative gap.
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

    /// Requested length in endnote cells, or `None` for the closest whole-cell fit.
    #[must_use]
    pub const fn first_line_characters(self) -> Option<i32> {
        self.first
    }

    /// Number of additional note cells at the start of a continuation line.
    #[must_use]
    pub const fn continuation_indent(self) -> i32 {
        if self.single { 1 } else { 2 }
    }

    /// Explicit gap, or `None` to derive the gap from the body grid.
    #[must_use]
    pub const fn requested_line_gap(self) -> Option<BlockExtent> {
        self.gap
    }

    /// Return the chosen gap or half the body line gap rounded up.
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
            if let Some(upper) = lower
                .checked_add(cell)
                .filter(|&size| size <= grid.line_extent())
            {
                return Some(upper);
            }
        }
        Some(lower)
    }

    /// Return the whole-cell measure and the inset from the start of the column.
    /// Return `None` if the first line exceeds the column or the requested line fits no cell.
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
    /// Mark an existing paragraph as an endnote in reading order.
    ///
    /// # Errors
    /// Returns an input error if the paragraph already has a heading or endnote role.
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
