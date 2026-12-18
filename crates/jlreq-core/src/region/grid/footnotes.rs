// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reserve a horizontal footnote band before accepting the next body line.
//!
//! [JLReq §4.2.5](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_footnotes_in_horizontal_writing_mode) orders carried lines ahead of new references.

use super::super::FlowLine;
use super::{PageGrid, PagePosition};
use crate::axis::{BlockExtent, BlockOffset, InlineExtent, InlineOffset, PagePoint, block_extent};
use crate::model::{InputError, InputErrorCode, WritingMode};
use alloc::vec::Vec;

#[cfg(kani)]
mod kani_laws;

const fn invalid() -> InputError {
    InputError::new(
        InputErrorCode::InvalidLineExtent,
        None,
        "a footnote needs an ordered reference and space for each line",
    )
}

/// One measured line of a footnote in reference order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FootnoteLine {
    anchor: usize,
    cell: InlineExtent,
    depth: BlockExtent,
}

impl FootnoteLine {
    /// Attach a measured line to the zero-based index of its reference line.
    ///
    /// # Errors
    ///
    /// Returns an input error for a nonpositive cell or line extent.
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

    /// Whether an empty column has room for a cell, the line and its separator.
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

/// A line in physical column order, with its index in the respective input slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FootnotePlacement {
    /// One line above the footnote area.
    Body {
        /// Index in the body.
        index: usize,
        /// Origin relative to the grid.
        position: PagePosition,
    },
    /// A footnote line that may continue from the preceding column.
    Note {
        /// Index in the ordered note lines.
        index: usize,
        /// Origin after the left inset.
        position: PagePosition,
        /// Start of the separator above the first note in the column.
        rule: Option<PagePoint>,
    },
}

impl FootnotePlacement {
    /// Return the page, column, and origin for either kind of line.
    #[must_use]
    pub const fn position(self) -> PagePosition {
        match self {
            Self::Body { position, .. } | Self::Note { position, .. } => position,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Progress {
    body: usize,
    notes: usize,
}

struct Text<'a> {
    grid: PageGrid,
    body: &'a [FlowLine],
    notes: &'a [FootnoteLine],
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

    /// The two indices only advance after the line and its separator fit.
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

impl PageGrid {
    pub(in crate::region) fn left_notes(
        self,
        ordinal: usize,
        lines: &[FootnoteLine],
        shift: BlockExtent,
    ) -> Option<Vec<FootnotePlacement>> {
        let mut position = self.position(WritingMode::VerticalRl, ordinal, 0)?;
        let inline = self.column_origin(position.column, position.left)?;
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

    /// Place body lines and their footnotes in horizontal columns in reference order.
    ///
    /// The mark's line releases the corresponding notes.
    /// Each column starts with any pending notes before accepting more body text.
    /// A one-unit rule and a gap one unit larger than a half line separate the notes.
    ///
    /// # Errors
    ///
    /// Returns an input error for unordered or missing marks or an unplaceable line.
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
