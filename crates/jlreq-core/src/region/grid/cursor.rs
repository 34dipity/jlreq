// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Allocate contiguous grid lines for body text and block headings.

use alloc::vec::Vec;

use super::super::PageSlot;
use super::{PageGrid, PagePosition};
use crate::axis::{BlockExtent, BlockOffset, InlineExtent, PagePoint, block_extent};
use crate::model::{InputError, InputErrorCode, WritingMode};

mod elements;
#[cfg(kani)]
mod kani_laws;
mod table;

pub use elements::{PageElement, PageElementKind, PlacedElement, UnplacedElement};

pub use table::{DividableTable, TableFragment};

/// The boundary that a heading must start on under JLReq §4.1.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HeadingStart {
    /// Follow the preceding body text.
    Auto,
    /// Start at the beginning of a column.
    Column,
    /// Start on a fresh page of either parity.
    Page,
    /// Start on an odd page.
    Recto,
    /// Start on an even page.
    Verso,
}

impl HeadingStart {
    /// Name used by measured documents and replay records.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Column => "column",
            Self::Page => "page",
            Self::Recto => "recto",
            Self::Verso => "verso",
        }
    }
}

/// A centered block heading with a fixed reservation in the body grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockHeading {
    span: i32,
    move_even: bool,
    start: HeadingStart,
}

impl BlockHeading {
    /// Reserve a positive number of body lines for one indivisible heading.
    ///
    /// # Errors
    ///
    /// Returns [`InputErrorCode::InvalidSize`] if the reservation is empty or negative.
    pub const fn new(span: i32) -> Result<Self, InputError> {
        if span < 1_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a heading requires a positive line span",
            ));
        }
        Ok(Self {
            span,
            move_even: false,
            start: HeadingStart::Auto,
        })
    }

    /// Require a column, page, recto, or verso boundary before the heading.
    #[must_use]
    pub const fn with_start(mut self, start: HeadingStart) -> Self {
        self.start = start;
        self
    }

    /// Required boundary before the heading.
    #[must_use]
    pub const fn start(self) -> HeadingStart {
        self.start
    }

    /// Choose the alternative in the note to JLReq §4.1.7.
    #[must_use]
    pub const fn move_from_even_page(mut self) -> Self {
        self.move_even = true;
        self
    }

    /// Whether an exact fit at the foot of a vertical verso requires a move.
    #[must_use]
    pub const fn moves_from_even_page(self) -> bool {
        self.move_even
    }

    /// Body lines reserved by the heading.
    #[must_use]
    pub const fn line_span(self) -> i32 {
        self.span
    }

    fn fits(self, cursor: PageCursor) -> bool {
        let Some(remaining) = cursor.grid.lines.checked_sub(cursor.slot) else {
            return false;
        };
        if self.span != remaining {
            return self.span < remaining;
        }
        !self.move_even
            && cursor.grid.columns == 1
            && cursor.mode == WritingMode::VerticalRl
            && cursor.ordinal % 2 == 1
    }

    /// Subtract each line and interior gap before centering to avoid an oversized intermediate sum.
    fn leading(self, grid: PageGrid, lines: &[BlockExtent]) -> Option<BlockExtent> {
        let mut free = block_extent(grid.em).grid_span(self.span, grid.line_gap)?;
        let (first, mut rest) = lines.split_first()?;
        if !first.is_positive() {
            return None;
        }
        free = free.checked_sub(*first)?;
        while let Some((line, tail)) = rest.split_first() {
            rest = tail;
            if !line.is_positive() || free.is_negative() {
                return None;
            }
            free = free.checked_sub(grid.line_gap)?.checked_sub(*line)?;
        }
        if free.is_negative() {
            return None;
        }
        free.checked_sub(free.half_rounded_up())
    }
}

/// The next available line of a fixed grid, including the parity of the current page.
///
/// Copy the cursor to examine a placement before committing to a break.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageCursor {
    grid: PageGrid,
    mode: WritingMode,
    ordinal: usize,
    slot: i32,
}

impl PageCursor {
    /// Begin at the first column on the recto.
    #[must_use]
    pub const fn new(grid: PageGrid, mode: WritingMode) -> Self {
        Self {
            grid,
            mode,
            ordinal: 0,
            slot: 0,
        }
    }

    pub(crate) const fn resume(grid: PageGrid, mode: WritingMode, at: PageSlot) -> Self {
        Self {
            grid,
            mode,
            ordinal: at.ordinal,
            slot: at.used,
        }
    }

    pub(crate) const fn slot(self) -> PageSlot {
        PageSlot {
            ordinal: self.ordinal,
            used: self.slot,
        }
    }

    fn next_column(self) -> Option<Self> {
        Some(Self {
            ordinal: self.ordinal.checked_add(1)?,
            slot: 0,
            ..self
        })
    }

    fn available(self) -> Option<Self> {
        if self.slot == self.grid.lines {
            self.next_column()
        } else {
            Some(self)
        }
    }

    pub(in crate::region) fn heading_start(self, boundary: HeadingStart) -> Option<Self> {
        let cursor = self.available()?;
        if boundary == HeadingStart::Auto {
            return Some(cursor);
        }
        let aligned = if cursor.slot == 0_i32 {
            cursor
        } else {
            cursor.next_column()?
        };
        if boundary == HeadingStart::Column {
            return Some(aligned);
        }
        let Ok(columns) = usize::try_from(self.grid.columns) else {
            return None;
        };
        let page = aligned.ordinal.div_ceil(columns);
        let skip = (boundary == HeadingStart::Recto && page % 2 == 1)
            || (boundary == HeadingStart::Verso && page % 2 == 0);
        let ordinal = page.checked_add(usize::from(skip))?.checked_mul(columns)?;
        Some(Self { ordinal, ..aligned })
    }

    /// Place one body line, moving to the next column as needed.
    ///
    /// An unrepresentable page number leaves the cursor unchanged and returns `None`.
    pub fn body_line(&mut self) -> Option<PagePosition> {
        let mut cursor = self.available()?;
        let position = cursor
            .grid
            .position(cursor.mode, cursor.ordinal, cursor.slot)?;
        cursor.slot = cursor.slot.checked_add(1)?;
        *self = cursor;
        Some(position)
    }

    /// Place one of the remaining body lines before a page break or the end of the document.
    ///
    /// JLReq §4.1.5 balances the last horizontal page.
    /// A preceding heading keeps its reservation and at least the next line.
    /// The index starts at zero relative to this cursor.
    /// Returns `None` outside the run or for unrepresentable positions.
    #[must_use]
    pub fn closing_line(self, index: usize, count: usize) -> Option<PagePosition> {
        if index >= count {
            return None;
        }
        let start = self.available()?;
        let Ok(capacity) = usize::try_from(start.grid.lines) else {
            return None;
        };
        let Ok(columns) = usize::try_from(start.grid.columns) else {
            return None;
        };
        let Ok(prefix) = usize::try_from(start.slot) else {
            return None;
        };
        let row = prefix.checked_add(index)?;
        let total = prefix.checked_add(count)?;
        let last = start
            .ordinal
            .checked_add(total.checked_sub(1)?.checked_div(capacity)?)?;
        let base = last
            .checked_sub(last.checked_rem(columns)?)?
            .max(start.ordinal);
        let prior = base.checked_sub(start.ordinal)?.checked_mul(capacity)?;
        if row < prior || start.mode == WritingMode::VerticalRl {
            return start.row_position(row, capacity);
        }
        let reserved = if prior == 0 { prefix } else { 0 };
        let left = columns.checked_sub(base.checked_rem(columns)?)?;
        let rows = Self::closing_height(total.checked_sub(prior)?, left, reserved)?;
        Self {
            ordinal: base,
            ..start
        }
        .row_position(row.checked_sub(prior)?, rows)
    }

    fn closing_height(total: usize, columns: usize, reserved: usize) -> Option<usize> {
        if columns == 0 || reserved >= total {
            return None;
        }
        Some(total.div_ceil(columns).max(reserved.checked_add(1)?))
    }

    fn row_position(self, row: usize, rows: usize) -> Option<PagePosition> {
        let ordinal = self.ordinal.checked_add(row.checked_div(rows)?)?;
        let Ok(line) = i32::try_from(row.checked_rem(rows)?) else {
            return None;
        };
        self.grid.position(self.mode, ordinal, line)
    }

    pub(in crate::region) fn inline_positions(
        self,
        room: BlockExtent,
        spacing: (InlineExtent, BlockExtent),
        rows: &[(InlineExtent, BlockExtent)],
    ) -> Option<Vec<PagePosition>> {
        let (indent, gap) = spacing;
        let em = block_extent(self.grid.em);
        let mut space = room;
        for (row, &(_, depth)) in rows.iter().enumerate() {
            if row > 0 {
                space = space.checked_sub(gap)?;
            }
            space = space.checked_sub(depth)?;
            if space.is_negative() {
                return None;
            }
        }
        let leading = space.checked_sub(space.half_rounded_up())?;
        let origin = em.grid_origin(self.slot, self.grid.lines, self.grid.line_gap)?;
        let mut at = origin.advanced_by(leading);
        let mut positions = Vec::with_capacity(rows.len());
        for &(_, depth) in rows {
            positions.push(self.inset_line(at, depth, indent)?);
            at = at.advanced_by(depth).advanced_by(gap);
        }
        Some(positions)
    }

    fn on_line(self, first: BlockOffset, size: BlockExtent) -> Option<PagePosition> {
        self.inset_line(first, size, InlineExtent::zero())
    }

    pub(in crate::region) fn inset_line(
        self,
        first: BlockOffset,
        size: BlockExtent,
        indent: InlineExtent,
    ) -> Option<PagePosition> {
        let mut position = self.grid.position(self.mode, self.ordinal, self.slot)?;
        let inline = self
            .grid
            .line_extent
            .grid_origin(position.column, self.grid.columns, self.grid.column_gap)?
            .advanced_by(indent);
        position.line_depth = size;
        position.origin = match self.mode {
            WritingMode::HorizontalTb => PagePoint::horizontal(inline, first),
            WritingMode::VerticalRl => {
                let far = BlockOffset::zero().advanced_by(self.grid.size.block());
                let rest = first.extent_to(far).checked_sub(size)?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(rest), inline)
            },
        };
        Some(position)
    }

    /// Center the measured lines of a heading inside its reservation.
    ///
    /// Adjacent lines use the grid gap.
    /// A heading that fails to fit returns `None` without consuming any space.
    pub fn heading(
        &mut self,
        heading: BlockHeading,
        lines: &[BlockExtent],
    ) -> Option<Vec<PagePosition>> {
        let mut cursor = self.heading_start(heading.start)?;
        if heading.start == HeadingStart::Auto && !heading.fits(cursor) {
            cursor = cursor.next_column()?;
        }
        if !heading.fits(cursor) {
            return None;
        }
        let leading = heading.leading(cursor.grid, lines)?;
        let mut start = block_extent(cursor.grid.em)
            .grid_origin(cursor.slot, cursor.grid.lines, cursor.grid.line_gap)?
            .advanced_by(leading);
        let mut placed = Vec::with_capacity(lines.len());
        for (index, &size) in lines.iter().enumerate() {
            if index != 0 {
                start = start.advanced_by(cursor.grid.line_gap);
            }
            placed.push(cursor.on_line(start, size)?);
            start = start.advanced_by(size);
        }
        cursor.slot = cursor.slot.checked_add(heading.span)?;
        *self = cursor;
        Some(placed)
    }
}
