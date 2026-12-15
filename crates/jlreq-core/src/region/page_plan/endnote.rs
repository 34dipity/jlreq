// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Endnote measures for [JLReq §4.2.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_endnotes_in_vertical_writing_mode_or_horizontal_writing_mode).

use super::PageGrid;
use crate::axis::{BlockExtent, InlineExtent, inline_extent};
use crate::model::{InputError, InputErrorCode};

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
        if spare > cell.checked_sub(spare)?
            && let Some(upper) = lower.checked_add(cell)
            && upper <= grid.line_extent()
        {
            return Some(upper);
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
