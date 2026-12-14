// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Position measured running heads and page numbers relative to the original page grid.
//!
//! [JLReq §2.6.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#positioning_of_running_heads_and_page_numbers) specifies the outer edge and minimum clearances.

use super::PageGrid;
use crate::axis::{
    BlockExtent, BlockOffset, InlineExtent, InlineOffset, PagePoint, block_extent, inline_extent,
};
use crate::model::{Size, WritingMode};

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Inset {
    Automatic,
    Flush,
    OneEm,
}

/// Optional dimensions of a running head and a page number, each measured in its own writing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageLabels {
    head: Option<Size>,
    number: Option<Size>,
    inset: Inset,
    gap: Option<BlockExtent>,
}

impl PageLabels {
    /// Put a horizontal running head in the top margin and a page number in the bottom margin.
    #[must_use]
    pub const fn new(head: Option<Size>, number: Option<Size>) -> Self {
        Self {
            head,
            number,
            inset: Inset::Automatic,
            gap: None,
        }
    }

    /// Inset both outer edges by one body em when enabled.
    ///
    /// Vertical books use the inset by default.
    /// Horizontal books align the labels with the outer grid edge.
    #[must_use]
    pub const fn with_inset(mut self, enabled: bool) -> Self {
        self.inset = if enabled { Inset::OneEm } else { Inset::Flush };
        self
    }

    /// Set the distance from the grid to the nearest edge of each label.
    ///
    /// The default is one body em in vertical books and one and a half in horizontal books.
    #[must_use]
    pub const fn with_gap(mut self, gap: BlockExtent) -> Self {
        self.gap = Some(gap);
        self
    }

    fn clearance(self, vertical: bool, em: BlockExtent) -> Option<BlockExtent> {
        match self.gap {
            Some(gap) => (gap > em || (vertical && gap == em)).then_some(gap),
            None if vertical => Some(em),
            None => em.checked_add(em.half_rounded_up()),
        }
    }
}

/// Upper left origins of the visible labels, relative to the upper left corner of the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageLabelPositions {
    head: Option<PagePoint>,
    number: Option<PagePoint>,
}

impl PageLabelPositions {
    /// Return the running head origin, including a negative ordinate in the top margin.
    #[must_use]
    pub const fn running_head(self) -> Option<PagePoint> {
        self.head
    }

    /// Return the page number origin.
    #[must_use]
    pub const fn page_number(self) -> Option<PagePoint> {
        self.number
    }
}

struct Margins {
    inline: InlineExtent,
    block: BlockExtent,
    inset: InlineExtent,
    gap: BlockExtent,
    left: bool,
}

impl Margins {
    fn horizontal(&self, size: Size, top: bool) -> Option<PagePoint> {
        let opposite = self
            .inline
            .checked_sub(self.inset)?
            .checked_sub(size.inline())?;
        if opposite.is_negative() {
            return None;
        }
        let across = if self.left { self.inset } else { opposite };
        let down = if top {
            BlockExtent::zero()
                .checked_sub(self.gap)?
                .checked_sub(size.block())?
        } else {
            let edge = self.block.checked_add(self.gap)?;
            edge.checked_add(size.block())?;
            edge
        };
        Some(PagePoint::horizontal(
            InlineOffset::zero().advanced_by(across),
            BlockOffset::zero().advanced_by(down),
        ))
    }
}

impl PageGrid {
    /// Position the visible running head and page number for a one-based physical page.
    ///
    /// Use the basic grid even if local text occupies a smaller area.
    /// Return `None` for an invalid page, insufficient clearance, or a box outside the coordinate range.
    #[must_use]
    pub fn place_labels(
        self,
        mode: WritingMode,
        page: usize,
        labels: PageLabels,
    ) -> Option<PageLabelPositions> {
        let Ok(columns) = usize::try_from(self.columns()) else {
            return None;
        };
        let ordinal = page.checked_sub(1)?.checked_mul(columns)?;
        let left = self.position(mode, ordinal, 0)?.is_left();
        let mut result = PageLabelPositions {
            head: None,
            number: None,
        };
        if labels.head.is_none() && labels.number.is_none() {
            return Some(result);
        }
        let vertical = mode == WritingMode::VerticalRl;
        let physical = self.dimensions(mode);
        let margins = Margins {
            inline: inline_extent(physical.0),
            block: block_extent(physical.1),
            inset: match labels.inset {
                Inset::Automatic if !vertical => InlineExtent::zero(),
                Inset::Flush => InlineExtent::zero(),
                Inset::Automatic | Inset::OneEm => inline_extent(self.em()),
            },
            gap: labels.clearance(vertical, block_extent(self.em()))?,
            left,
        };
        if let Some(head) = labels.head {
            result.head = Some(margins.horizontal(head, true)?);
        }
        if let Some(number) = labels.number {
            result.number = Some(margins.horizontal(number, false)?);
        }
        Some(result)
    }
}
