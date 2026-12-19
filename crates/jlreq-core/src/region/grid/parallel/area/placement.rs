// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Resolve the edges of the body and the note band on the same physical page.
//!
//! [JLReq §4.2.7](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_headnote_footnote_and_sidenote) aligns the top or right edges of the two lines.

use super::{ParallelNoteArea, ParallelNoteEdge};
use crate::axis::{BlockExtent, BlockOffset, InlineOffset, PagePoint};
use crate::region::grid::{PageGrid, PagePosition};

impl ParallelNoteArea {
    pub(in crate::region::grid) const fn leading(self, left: bool) -> bool {
        match self.edge {
            ParallelNoteEdge::Head => true,
            ParallelNoteEdge::Foot | ParallelNoteEdge::Right => false,
            ParallelNoteEdge::ForeEdge => left,
        }
    }
}

impl PageGrid {
    fn parallel_edge(
        self,
        vertical: bool,
        start: BlockOffset,
        depth: BlockExtent,
    ) -> Option<BlockOffset> {
        let far = BlockOffset::zero().advanced_by(self.size.block());
        if start < BlockOffset::zero() || start >= far || !depth.is_positive() {
            return None;
        }
        let rest = start.extent_to(far).checked_sub(depth)?;
        if rest.is_negative() {
            return None;
        }
        Some(if vertical {
            BlockOffset::zero().advanced_by(rest)
        } else {
            start
        })
    }

    /// Distance from the top or right of the grid to a reference on a line.
    ///
    /// Pass a line placed on the same grid.
    /// Returns `None` without a parallel note area or for a line outside the block extent.
    #[must_use]
    pub fn parallel_target(self, position: PagePosition) -> Option<BlockOffset> {
        let area = self.parallel?;
        let (_, across) = PagePoint::margin_offsets(position.origin.coordinates(), area.vertical());
        self.parallel_edge(area.vertical(), across.narrow(), position.line_depth)
    }

    /// Locate a parallel note line at a distance from the top or right of the grid.
    ///
    /// The note belongs to the last column for logical page order.
    /// Returns `None` without a parallel note area, on page zero or outside the band.
    #[must_use]
    pub fn parallel_position(
        self,
        page: usize,
        offset: BlockOffset,
        depth: BlockExtent,
    ) -> Option<PagePosition> {
        if page == 0 {
            return None;
        }
        let area = self.parallel?;
        let left = Self::left_page(area.writing_mode(), page);
        let inline = if area.leading(left) {
            InlineOffset::zero()
        } else {
            let before = self.size.inline().checked_sub(area.line_extent())?;
            InlineOffset::zero().advanced_by(before)
        };
        let block = self.parallel_edge(area.vertical(), offset, depth)?;
        let origin = if area.vertical() {
            PagePoint::vertical(block, inline)
        } else {
            PagePoint::horizontal(inline, block)
        };
        Some(PagePosition {
            page,
            column: self.columns.checked_sub(1)?,
            left,
            origin,
            interlinear: BlockExtent::zero(),
            line_depth: depth,
        })
    }
}
