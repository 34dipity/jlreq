// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Relative placement from the original position of the anchor line in JLReq §4.3.5.

use super::super::FlowLine;
use super::{BlockExtent, InputError, InputErrorCode, PageGrid, PagePosition, Size, WritingMode};
use crate::axis::{BlockOffset, InlineExtent, PagePoint, block_extent, inline_extent};
use alloc::vec::Vec;

#[cfg(kani)]
mod kani_laws;

/// An indivisible illustration and the weights used when it crosses the column boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Illustration {
    size: Size,
    inside: i32,
    outside: i32,
}

/// Where the illustration goes before text returns to the unoccupied area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IllustrationPosition {
    /// The entire illustration fits after the anchor.
    AfterReference,
    /// Move overlapping text to the following column, including the anchor.
    ColumnFoot,
    /// Keep the anchor in place and bring text back into the remaining area.
    NextColumn,
}

impl Illustration {
    /// Use the two-to-one threshold in Figures 276 through 279.
    #[must_use]
    pub const fn new(size: Size) -> Self {
        Self {
            size,
            inside: 2,
            outside: 1,
        }
    }

    /// Set the minimum ratio of the part inside the column to the part outside it.
    ///
    /// # Errors
    ///
    /// Returns an input error if either weight is nonpositive.
    pub const fn with_weight(mut self, inside: i32, outside: i32) -> Result<Self, InputError> {
        if inside <= 0_i32 || outside <= 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "illustration weights must be positive",
            ));
        }
        self.inside = inside;
        self.outside = outside;
        Ok(self)
    }

    /// The logical size of the complete illustration.
    #[must_use]
    pub const fn size(self) -> Size {
        self.size
    }

    /// Return the text measure and the actual gap beside the illustration.
    ///
    /// Use the English example in JLReq §4.3.3 and leave at least one full cell as a gap.
    #[must_use]
    pub fn wrap_measure(self, grid: PageGrid) -> Option<(InlineExtent, InlineExtent)> {
        self.wrap_with(grid, inline_extent(grid.em), 9)
    }

    /// Fit whole cells with a specified gap and a lower bound on the text length.
    ///
    /// Keep strips of a quarter of the line or less empty.
    /// Return `None` for a negative gap, a nonpositive count, or insufficient space.
    #[must_use]
    pub fn wrap_with(
        self,
        grid: PageGrid,
        gap: InlineExtent,
        least: i32,
    ) -> Option<(InlineExtent, InlineExtent)> {
        if gap.is_negative() {
            return None;
        }
        let cell = inline_extent(grid.em);
        let lower = cell.grid_span(least, InlineExtent::zero())?;
        let room = grid.line_extent.checked_sub(self.size.inline())?;
        let (measure, _) = room.checked_sub(gap)?.whole_cells(cell)?;
        if measure < lower || measure.weighted(4)? <= grid.line_extent.weighted(1)? {
            return None;
        }
        Some((measure, room.checked_sub(measure)?))
    }

    /// Choose a position from the space left after the reference line and its gap.
    ///
    /// Returns `None` for an invalid remainder or a figure larger than the column.
    #[must_use]
    pub fn position(self, grid: PageGrid, remaining: BlockExtent) -> Option<IllustrationPosition> {
        let depth = self.size.block();
        let capacity = grid.size.block();
        if remaining.is_negative()
            || remaining > capacity
            || depth > capacity
            || self.size.inline() > grid.line_extent
        {
            return None;
        }
        if depth <= remaining {
            return Some(IllustrationPosition::AfterReference);
        }
        let overflow = depth.checked_sub(remaining)?;
        if remaining.weighted(self.outside)? >= overflow.weighted(self.inside)? {
            Some(IllustrationPosition::ColumnFoot)
        } else {
            Some(IllustrationPosition::NextColumn)
        }
    }
}

/// One physical row in a grid with relative illustrations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum IllustratedRow {
    /// An original body line.
    Text {
        /// The line's logical index before inserting illustrations.
        line: usize,
        /// The origin of its first cell.
        position: PagePosition,
    },
    /// An illustration with its original index in reference order.
    Figure {
        /// Index in the supplied list of illustrations.
        index: usize,
        /// The top left of the illustration.
        position: PagePosition,
        /// Outcome of the relative placement decision.
        placement: IllustrationPosition,
    },
}

impl IllustratedRow {
    /// Physical position of the row on its page.
    #[must_use]
    pub const fn position(self) -> PagePosition {
        match self {
            Self::Text { position, .. } | Self::Figure { position, .. } => position,
        }
    }
}

struct Band {
    first: usize,
    end: usize,
    placement: IllustrationPosition,
}

impl Band {
    fn reserve(grid: PageGrid, item: Illustration, anchor: usize, lower: usize) -> Option<Self> {
        let Ok(count) = usize::try_from(grid.lines) else {
            return None;
        };
        let step = block_extent(grid.em);
        let occupied = item.size.block().covering_cells(step, grid.line_gap)?;
        let Ok(slots) = usize::try_from(occupied) else {
            return None;
        };
        let after = anchor.checked_add(1)?.max(lower);
        let last = after.checked_sub(1)?;
        let next = last
            .checked_div(count)?
            .checked_add(1)?
            .checked_mul(count)?;
        let Ok(free) = i32::try_from(next.checked_sub(after)?) else {
            return None;
        };
        let available = if free == 0_i32 {
            BlockExtent::zero()
        } else {
            step.grid_span(free, grid.line_gap)?
        };
        let mut placement = item.position(grid, available)?;
        let first = match placement {
            IllustrationPosition::AfterReference => after,
            IllustrationPosition::ColumnFoot if next.checked_sub(slots)? >= lower => {
                next.checked_sub(slots)?
            },
            IllustrationPosition::ColumnFoot | IllustrationPosition::NextColumn => {
                placement = IllustrationPosition::NextColumn;
                next
            },
        };
        Some(Self {
            first,
            end: first.checked_add(slots)?,
            placement,
        })
    }

    fn offset(&self, grid: PageGrid, size: Size) -> Option<BlockExtent> {
        let depth = size.block();
        match self.placement {
            IllustrationPosition::ColumnFoot => grid.size.block().checked_sub(depth),
            IllustrationPosition::NextColumn => Some(BlockExtent::zero()),
            IllustrationPosition::AfterReference => {
                let cell = block_extent(grid.em);
                let Ok(n) = i32::try_from(self.end.checked_sub(self.first)?) else {
                    return None;
                };
                let extra = cell.grid_span(n, grid.line_gap)?.checked_sub(depth)?;
                let (_, slot) = grid.slot_address(self.first)?;
                let start = cell.grid_origin(slot, grid.lines, grid.line_gap)?;
                let centered = start.advanced_by(extra.checked_sub(extra.half_rounded_up())?);
                Some(BlockOffset::zero().extent_to(centered))
            },
        }
    }

    fn position(&self, grid: PageGrid, mode: WritingMode, size: Size) -> Option<PagePosition> {
        let mut position = grid.slot_position(mode, self.first)?;
        let inset = grid.line_extent.checked_sub(size.inline())?;
        let half = inset.checked_sub(inset.half_rounded_up())?;
        let inline = grid
            .line_extent
            .grid_origin(position.column, grid.columns, grid.column_gap)?
            .advanced_by(half);
        let block = self.offset(grid, size)?;
        position.origin = match mode {
            WritingMode::HorizontalTb => {
                PagePoint::horizontal(inline, BlockOffset::zero().advanced_by(block))
            },
            WritingMode::VerticalRl => {
                let reverse = grid
                    .size
                    .block()
                    .checked_sub(block)?
                    .checked_sub(size.block())?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(reverse), inline)
            },
        };
        Some(position)
    }
}

struct Placement {
    rows: Vec<IllustratedRow>,
    line: usize,
    slot: usize,
}

impl Placement {
    fn text(&mut self, grid: PageGrid, mode: WritingMode, until: usize) -> Option<()> {
        while self.line < until {
            let position = grid.slot_position(mode, self.slot)?;
            self.rows.push(IllustratedRow::Text {
                line: self.line,
                position,
            });
            self.line = self.line.checked_add(1)?;
            self.slot = self.slot.checked_add(1)?;
        }
        Some(())
    }
}

impl PageGrid {
    fn slot_address(self, slot: usize) -> Option<(usize, i32)> {
        let Ok(n) = usize::try_from(self.lines) else {
            return None;
        };
        let Ok(line) = i32::try_from(slot.checked_rem(n)?) else {
            return None;
        };
        Some((slot.checked_div(n)?, line))
    }

    fn slot_position(self, mode: WritingMode, slot: usize) -> Option<PagePosition> {
        let (ordinal, line) = self.slot_address(slot)?;
        self.position(mode, ordinal, line)
    }

    fn insert_illustrations(
        self,
        mode: WritingMode,
        count: usize,
        figures: &[(usize, Illustration)],
    ) -> Option<Vec<IllustratedRow>> {
        let mut placed = Placement {
            rows: Vec::new(),
            line: 0,
            slot: 0,
        };
        for (index, &(anchor, item)) in figures.iter().enumerate() {
            let reserved = placed.slot.checked_sub(placed.line)?;
            let reference = anchor.checked_add(reserved)?;
            let band = Band::reserve(self, item, reference, placed.slot)?;
            let before = band.first.checked_sub(reserved)?.min(count);
            placed.text(self, mode, before)?;
            let position = band.position(self, mode, item.size)?;
            placed.rows.push(IllustratedRow::Figure {
                index,
                position,
                placement: band.placement,
            });
            placed.slot = band.end;
        }
        placed.text(self, mode, count)?;
        Some(placed.rows)
    }

    /// Insert relative illustrations into a run of single-slot body lines.
    ///
    /// Each pair names a zero-based reference line and a complete illustration.
    /// The returned rows follow the physical reading order and preserve every logical index.
    ///
    /// # Errors
    ///
    /// Returns an input error for unordered or missing references, a line with a forced break,
    /// an illustration that exceeds its column, or an unrepresentable grid address.
    pub fn place_illustrations(
        self,
        mode: WritingMode,
        lines: &[FlowLine],
        figures: &[(usize, Illustration)],
    ) -> Result<Vec<IllustratedRow>, InputError> {
        let invalid = || {
            InputError::new(
                InputErrorCode::InvalidLineExtent,
                None,
                "the illustrated run needs ordered marks and room for each item",
            )
        };
        if !figures.is_sorted_by_key(|pair| pair.0)
            || figures.last().is_some_and(|pair| pair.0 >= lines.len())
            || lines.iter().any(FlowLine::starts_region)
        {
            return Err(invalid());
        }
        self.insert_illustrations(mode, lines.len(), figures)
            .ok_or_else(invalid)
    }
}
