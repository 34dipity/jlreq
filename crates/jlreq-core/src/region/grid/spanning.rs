// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Column selection for a spanning block heading in JLReq §4.1.11.

use super::{BlockHeading, PageGrid};
use crate::axis::InlineExtent;
use crate::model::{InputError, InputErrorCode};

/// A block heading that uses the combined measure of adjacent columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpanningHeading {
    block: BlockHeading,
    columns: i32,
    requested: Option<i32>,
}

impl SpanningHeading {
    /// Reserve at least two columns for the same block heading.
    ///
    /// # Errors
    ///
    /// Returns [`InputErrorCode::InvalidSize`] for a span below two.
    pub const fn new(block: BlockHeading, columns: i32) -> Result<Self, InputError> {
        if columns < 2_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a spanning heading needs at least two columns",
            ));
        }
        Ok(Self {
            block,
            columns,
            requested: None,
        })
    }

    /// Set the zero-based starting column explicitly.
    ///
    /// # Errors
    ///
    /// Returns [`InputErrorCode::InvalidSize`] for a negative column.
    pub const fn with_first_column(mut self, column: i32) -> Result<Self, InputError> {
        if column < 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a column index must be nonnegative",
            ));
        }
        self.requested = Some(column);
        Ok(self)
    }

    /// Reservation and break policy for the complete block.
    #[must_use]
    pub const fn heading(self) -> BlockHeading {
        self.block
    }

    /// Number of adjacent columns in the reservation.
    #[must_use]
    pub const fn columns(self) -> i32 {
        self.columns
    }

    /// An explicit starting column, if present.
    #[must_use]
    pub const fn requested_column(self) -> Option<i32> {
        self.requested
    }

    fn last_start(self, grid: PageGrid) -> Option<i32> {
        let last = grid.columns().checked_sub(self.columns)?;
        (self.requested.unwrap_or(0) <= last).then_some(last)
    }

    /// Combined line measure including only the internal column gaps.
    /// Returns `None` when the requested span would exceed the grid.
    #[must_use]
    pub fn measure(self, grid: PageGrid) -> Option<InlineExtent> {
        self.last_start(grid)?;
        grid.line_extent()
            .grid_span(self.columns, grid.column_gap())
    }

    /// Initial column before checking space below the heading.
    /// The occurrence uses a zero-based column and line on the page.
    /// Before the midpoint the span starts one column earlier when possible.
    #[must_use]
    pub fn first_column(self, grid: PageGrid, column: i32, line: i32) -> Option<i32> {
        if !(0_i32..grid.columns()).contains(&column)
            || !(0_i32..grid.lines_per_column()).contains(&line)
        {
            return None;
        }
        let last = self.last_start(grid)?;
        let earlier = column > 0_i32 && line < grid.lines_per_column().checked_sub(line)?;
        let start = column.checked_sub(i32::from(earlier))?;
        Some(self.requested.unwrap_or_else(|| start.min(last)))
    }
}
