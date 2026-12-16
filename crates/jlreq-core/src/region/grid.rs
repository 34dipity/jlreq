// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Logical grid and physical dimensions of a kihon-hanmen.
//!
//! [JLReq §2.4.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#procedure_for_defining_the_kihonhanmen) establishes the grid before placing it within the trim.

use crate::axis::{BlockExtent, BlockOffset, InlineExtent, InlineOffset, PagePoint, block_extent};
use crate::model::{InputError, InputErrorCode, Size, WritingMode};

mod cursor;
mod footnotes;
mod illustration;
mod labels;
mod parallel;
mod spanning;

pub use cursor::{
    BlockHeading, DividableTable, HeadingStart, PageCursor, PageElement, PageElementKind,
    PlacedElement, TableFragment, UnplacedElement,
};
pub use footnotes::{FootnoteLine, FootnotePlacement};
pub use illustration::{IllustratedRow, Illustration, IllustrationPosition};
pub use labels::{LabelPosition, PageLabelPositions, PageLabels};
pub use parallel::{ParallelNoteArea, ParallelNoteEdge, ParallelNoteLine};
pub use spanning::SpanningHeading;

#[cfg(kani)]
mod kani_laws;

const fn invalid_grid() -> InputError {
    InputError::new(
        InputErrorCode::InvalidSize,
        None,
        "page counts and dimensions must be positive i32 values and gaps must be nonnegative",
    )
}

/// A fixed character grid for one page, in the units of the measured text.
///
/// The line gap runs along the block axis and the column gap along the inline axis.
/// Only the final conversion to physical width and height depends on writing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageGrid {
    em: i32,
    characters: i32,
    lines: i32,
    columns: i32,
    line_gap: BlockExtent,
    column_gap: InlineExtent,
    line_extent: InlineExtent,
    size: Size,
    parallel: Option<ParallelNoteArea>,
}

/// One line slot in document order, with its physical position on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PagePosition {
    page: usize,
    column: i32,
    left: bool,
    origin: PagePoint,
    interlinear: BlockExtent,
    line_depth: BlockExtent,
}

impl PagePosition {
    /// Physical page number, starting at one on the recto.
    #[must_use]
    pub const fn page(self) -> usize {
        self.page
    }

    /// Zero-based spread containing the page.
    #[must_use]
    pub const fn spread(self) -> usize {
        self.page.div_euclid(2)
    }

    /// Zero-based column on the page, in reading order.
    #[must_use]
    pub const fn column(self) -> i32 {
        self.column
    }

    /// Whether the page is the left leaf of a spread.
    #[must_use]
    pub const fn is_left(self) -> bool {
        self.left
    }

    /// Distance from the annotation edge of the line box to the grid cell.
    ///
    /// Move up in horizontal writing or right in vertical writing by the returned distance to place the outer edge of a paragraph line at the page position.
    #[must_use]
    pub const fn interlinear_before(self) -> BlockExtent {
        self.interlinear
    }

    pub(crate) const fn with_interlinear(mut self, before: BlockExtent) -> Self {
        self.interlinear = before;
        self
    }

    /// Depth from the left edge of a vertical text line to its starting edge.
    ///
    /// Grid lines use one body em.
    /// Headings and endnotes use the reserved depth of the individual line.
    #[must_use]
    pub const fn line_depth(self) -> BlockExtent {
        self.line_depth
    }

    /// Top left of the first cell on the line.
    #[must_use]
    pub const fn origin(self) -> PagePoint {
        self.origin
    }
}

impl PageGrid {
    pub(super) fn locate(
        self,
        mode: WritingMode,
        at: super::PageSlot,
        bounds: (InlineExtent, BlockExtent),
    ) -> Option<PagePosition> {
        let (inset, depth) = bounds;
        let mut position = self.position(mode, at.ordinal, at.used)?;
        let inline = self
            .column_origin(position.column, position.left)?
            .advanced_by(inset);
        let start = block_extent(self.em).grid_origin(at.used, self.lines, self.line_gap)?;
        position.line_depth = depth;
        position.origin = match mode {
            WritingMode::HorizontalTb => PagePoint::horizontal(inline, start),
            WritingMode::VerticalRl => {
                let far = BlockOffset::zero().advanced_by(self.size.block());
                let remaining = start.extent_to(far).checked_sub(depth)?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(remaining), inline)
            },
        };
        Some(position)
    }

    /// Resolve a document-wide column ordinal and a line within that column.
    ///
    /// Both indices start at zero.
    /// The first page begins on the recto as in JLReq §2.3.2.
    /// Returns `None` for an invalid line or an unrepresentable page number.
    #[must_use]
    pub fn position(self, mode: WritingMode, ordinal: usize, line: i32) -> Option<PagePosition> {
        let Ok(count) = usize::try_from(self.columns) else {
            return None;
        };
        let page = ordinal.checked_div(count)?.checked_add(1)?;
        let Ok(column) = i32::try_from(ordinal.checked_rem(count)?) else {
            return None;
        };
        let left = Self::left_page(mode, page);
        let origin = self.body_origin(mode, (column, left), line)?;
        Some(PagePosition {
            page,
            column,
            left,
            origin,
            interlinear: BlockExtent::zero(),
            line_depth: block_extent(self.em),
        })
    }

    /// Find the last column of the odd physical page facing the mark in JLReq §4.2.6.
    ///
    /// Both the input and output count columns from zero across the entire document.
    /// The opening page forms a spread by itself.
    /// Returns `None` if the target ordinal is outside the index range.
    #[must_use]
    pub fn sidenote_column(self, ordinal: usize) -> Option<usize> {
        let Ok(count) = usize::try_from(self.columns) else {
            return None;
        };
        let index = ordinal.checked_div(count)?;
        let odd = index.checked_add(index % 2)?;
        odd.checked_mul(count)?.checked_add(count.checked_sub(1)?)
    }

    /// Return the footnote line extent and its left inset for a horizontal column.
    ///
    /// JLReq §4.2.5 aligns the final whole cell with the right edge.
    /// Returns `None` for a nonpositive cell or a measure that fits no character.
    #[must_use]
    pub fn footnote_measure(self, cell: InlineExtent) -> Option<(InlineExtent, InlineExtent)> {
        self.line_extent.whole_cells(cell)
    }

    /// Build a solid grid from a square character size and the three counts of JLReq §2.4.1.
    ///
    /// # Errors
    ///
    /// Returns [`InputErrorCode::InvalidSize`] for nonpositive inputs or an extent beyond i32.
    pub fn new(em: i32, characters: i32, lines: i32, columns: i32) -> Result<Self, InputError> {
        let cell = Size::square(em)?;
        let line_extent = cell
            .inline()
            .grid_span(characters, InlineExtent::zero())
            .ok_or_else(invalid_grid)?;
        let inline = line_extent
            .grid_span(columns, InlineExtent::zero())
            .ok_or_else(invalid_grid)?;
        let block = cell
            .block()
            .grid_span(lines, BlockExtent::zero())
            .ok_or_else(invalid_grid)?;
        Ok(Self {
            em,
            characters,
            lines,
            columns,
            line_gap: BlockExtent::zero(),
            column_gap: InlineExtent::zero(),
            line_extent,
            size: Size::new(inline, block)?,
            parallel: None,
        })
    }

    /// Replace the gaps on the grid using the formulas in JLReq §2.4.2.
    ///
    /// # Errors
    ///
    /// Returns [`InputErrorCode::InvalidSize`] for negative gaps or an extent beyond i32.
    pub fn with_gaps(
        self,
        line_gap: BlockExtent,
        column_gap: InlineExtent,
    ) -> Result<Self, InputError> {
        let inline = self
            .line_extent
            .grid_span(self.columns, column_gap)
            .ok_or_else(invalid_grid)?;
        let block = Size::square(self.em)?
            .block()
            .grid_span(self.lines, line_gap)
            .ok_or_else(invalid_grid)?;
        let size = Size::new(self.combined(inline).ok_or_else(invalid_grid)?, block)?;
        Ok(Self {
            line_gap,
            column_gap,
            size,
            ..self
        })
    }

    fn combined(self, body: InlineExtent) -> Option<InlineExtent> {
        match self.parallel {
            None => Some(body),
            Some(area) => body.checked_add(area.reservation(self.em)?),
        }
    }

    /// Reserve a parallel note area beside the body or replace a previous area.
    ///
    /// Body columns retain their measure and share their block extent with the notes.
    ///
    /// # Errors
    ///
    /// Returns an input error if the notes are too large or the combined extent overflows.
    pub fn with_parallel_area(mut self, area: ParallelNoteArea) -> Result<Self, InputError> {
        self.parallel = Some(area);
        self.with_gaps(self.line_gap, self.column_gap)
    }

    /// The reserved area, including the note size and the chosen edge.
    #[must_use]
    pub const fn parallel_area(self) -> Option<ParallelNoteArea> {
        self.parallel
    }

    /// Side of a square character cell.
    #[must_use]
    pub const fn em(self) -> i32 {
        self.em
    }

    /// Character count in a full line.
    #[must_use]
    pub const fn characters_per_line(self) -> i32 {
        self.characters
    }

    /// Line count in each column.
    #[must_use]
    pub const fn lines_per_column(self) -> i32 {
        self.lines
    }

    /// Column count on a page.
    #[must_use]
    pub const fn columns(self) -> i32 {
        self.columns
    }

    /// Gap between adjacent lines.
    #[must_use]
    pub const fn line_gap(self) -> BlockExtent {
        self.line_gap
    }

    /// Gap between adjacent columns.
    #[must_use]
    pub const fn column_gap(self) -> InlineExtent {
        self.column_gap
    }

    /// Inline measure of a single column.
    #[must_use]
    pub const fn line_extent(self) -> InlineExtent {
        self.line_extent
    }

    /// Logical extents of all columns and any parallel note area.
    #[must_use]
    pub const fn size(self) -> Size {
        self.size
    }

    /// Top left of the first cell on the opening page, relative to the grid.
    ///
    /// Use [`Self::position`] for either page when notes follow the fore-edge.
    ///
    /// Column and line indices start at zero and follow reading order.
    /// Returns `None` for a position outside the grid.
    #[must_use]
    pub fn line_origin(self, mode: WritingMode, column: i32, line: i32) -> Option<PagePoint> {
        self.body_origin(mode, (column, Self::left_page(mode, 1)), line)
    }

    const fn left_page(mode: WritingMode, page: usize) -> bool {
        match mode {
            WritingMode::HorizontalTb => page % 2 == 0,
            WritingMode::VerticalRl => page % 2 == 1,
        }
    }

    fn column_origin(self, column: i32, left: bool) -> Option<InlineOffset> {
        let start = self
            .line_extent
            .grid_origin(column, self.columns, self.column_gap)?;
        match self.parallel {
            Some(area) if area.leading(left) => Some(start.advanced_by(area.reservation(self.em)?)),
            _ => Some(start),
        }
    }

    fn body_origin(self, mode: WritingMode, address: (i32, bool), line: i32) -> Option<PagePoint> {
        if self
            .parallel
            .is_some_and(|area| area.writing_mode() != mode)
        {
            return None;
        }
        let (column, left) = address;
        let inline = self.column_origin(column, left)?;
        let cell = block_extent(self.em);
        match mode {
            WritingMode::HorizontalTb => {
                let down = cell.grid_origin(line, self.lines, self.line_gap)?;
                Some(PagePoint::horizontal(inline, down))
            },
            WritingMode::VerticalRl => {
                let reversed = self.lines.checked_sub(1)?.checked_sub(line)?;
                let across = cell.grid_origin(reversed, self.lines, self.line_gap)?;
                Some(PagePoint::vertical(across, inline))
            },
        }
    }

    /// Physical width and height of the grid in the given writing mode.
    #[must_use]
    pub const fn dimensions(self, mode: WritingMode) -> (i32, i32) {
        Self::physical_size(mode, self.size)
    }

    const fn physical_size(mode: WritingMode, size: Size) -> (i32, i32) {
        let inline = size.inline().units();
        let block = size.block().units();
        match mode {
            WritingMode::HorizontalTb => (inline, block),
            WritingMode::VerticalRl => (block, inline),
        }
    }
}
