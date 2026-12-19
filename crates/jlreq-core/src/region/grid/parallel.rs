// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Align a parallel note to its reference within the reserved area of the page.
//!
//! [JLReq §4.2.7](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_headnote_footnote_and_sidenote) gives carried lines priority over new references.

use super::PageGrid;
use crate::axis::{BlockExtent, BlockOffset};
use crate::model::{InputError, InputErrorCode};
use alloc::vec::Vec;

mod area;

pub use area::{ParallelNoteArea, ParallelNoteEdge};

#[cfg(kani)]
mod kani_laws;

const fn invalid() -> InputError {
    InputError::new(
        InputErrorCode::InvalidLineExtent,
        None,
        "a parallel note needs an ordered reference and room for every line",
    )
}

/// A line in reference order, measured from the top or right of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelNoteLine {
    page: usize,
    target: Option<BlockOffset>,
    depth: BlockExtent,
    gap: BlockExtent,
}

impl ParallelNoteLine {
    /// Start a note at a target on a one-based page or continue it with `None`.
    ///
    /// All lines of a note have the page number of its reference.
    /// The specified gap precedes the line unless the line starts a page.
    ///
    /// # Errors
    ///
    /// Returns an input error for a zero page, nonpositive depth, negative target, or negative gap.
    pub fn new(
        page: usize,
        target: Option<BlockOffset>,
        depth: BlockExtent,
        gap: BlockExtent,
    ) -> Result<Self, InputError> {
        if page == 0
            || target.is_some_and(|at| at < BlockOffset::zero())
            || !depth.is_positive()
            || gap.is_negative()
        {
            return Err(invalid());
        }
        Ok(Self {
            page,
            target,
            depth,
            gap,
        })
    }

    fn take(self, free: BlockExtent, first: bool) -> Option<BlockExtent> {
        let gap = if first { BlockExtent::zero() } else { self.gap };
        let room = free.checked_sub(gap)?;
        let left = room.checked_sub(self.depth)?;
        (!left.is_negative()).then_some(left)
    }

    fn goal(self, page: usize) -> BlockOffset {
        if self.page == page {
            self.target.unwrap_or_else(BlockOffset::zero)
        } else {
            BlockOffset::zero()
        }
    }

    fn align(
        self,
        row: &mut (usize, BlockOffset),
        shift: BlockExtent,
        slack: BlockExtent,
    ) -> BlockExtent {
        let (page, position) = row;
        let packed = *position;
        let lower = packed.advanced_by(shift);
        let upper = packed.advanced_by(slack);
        let target = self.goal(*page);
        *position = target.max(lower).min(upper);
        packed.extent_to(*position)
    }
}

fn validate(lines: &[ParallelNoteLine], limit: BlockExtent) -> Result<(), InputError> {
    let mut previous = 0_usize;
    let end = BlockOffset::zero().advanced_by(limit);
    for line in lines {
        if line.page < previous
            || line.target.is_none() && line.page != previous
            || line.target.is_some_and(|offset| offset >= end)
            || line.depth > limit
        {
            return Err(invalid());
        }
        previous = line.page;
    }
    Ok(())
}

/// A full page keeps its packed positions.
/// Otherwise the unused extent gives the latest start of every line in a backward pass.
fn fill_page(
    lines: &[ParallelNoteLine],
    page: usize,
    limit: BlockExtent,
    rows: &mut Vec<(usize, BlockOffset)>,
) -> Option<usize> {
    let start = rows.len();
    let end = BlockOffset::zero().advanced_by(limit);
    let mut free = limit;
    for line in lines {
        if line.page > page {
            break;
        }
        let Some(left) = line.take(free, rows.len() == start) else {
            return rows.len().checked_sub(start);
        };
        let position = end.retreated_by(left).retreated_by(line.depth);
        rows.push((page, position));
        free = left;
    }
    let filled = rows.get_mut(start..)?;
    let mut shift = BlockExtent::zero();
    for (line, row) in lines.iter().zip(&mut *filled) {
        shift = line.align(row, shift, free);
    }
    Some(filled.len())
}

fn spread_pages(previous: usize, reference: usize) -> Option<(usize, usize)> {
    let next = reference.max(previous.checked_add(1)?);
    if next == 1 {
        return Some((1, 1));
    }
    let even = next.checked_sub(next % 2)?;
    Some((even, even.checked_add(1)?))
}

fn packed_prefix(lines: &[ParallelNoteLine], last: usize, limit: BlockExtent) -> Option<usize> {
    let mut free = limit;
    let mut count = 0_usize;
    for line in lines.iter().take_while(|line| line.page <= last) {
        let Some(left) = line.take(free, count == 0) else {
            break;
        };
        free = left;
        count = count.checked_add(1)?;
    }
    Some(count)
}

/// Work backwards to find the fewest lines that must stay on the first leaf.
/// The gap belongs to the following line.
fn required_prefix(lines: &[ParallelNoteLine], limit: BlockExtent) -> Option<usize> {
    let mut following = BlockExtent::zero();
    let mut free = limit;
    for (index, line) in lines.iter().enumerate().rev() {
        let left = free
            .checked_sub(following)
            .and_then(|room| room.checked_sub(line.depth));
        let Some(remaining) = left.filter(|space| !space.is_negative()) else {
            return index.checked_add(1);
        };
        following = line.gap;
        free = remaining;
    }
    Some(0)
}

fn spread_cut(local: usize, front: usize, required: usize) -> usize {
    local.min(front).max(required)
}

const fn on_leaf(
    line: &ParallelNoteLine,
    page: usize,
    packed: bool,
    end: BlockOffset,
) -> ParallelNoteLine {
    let source = line.page;
    let target = if packed || source < page {
        Some(BlockOffset::zero())
    } else if source > page {
        Some(end)
    } else {
        line.target
    };
    ParallelNoteLine {
        page,
        target,
        ..*line
    }
}

impl PageGrid {
    fn spread_leaf(
        self,
        lines: &[ParallelNoteLine],
        (page, packed): (usize, bool),
        rows: &mut Vec<(usize, BlockOffset)>,
    ) -> Option<()> {
        let limit = self.size.block();
        let end = BlockOffset::zero().advanced_by(limit);
        let leaf = lines
            .iter()
            .map(|line| on_leaf(line, page, packed, end))
            .collect::<Vec<_>>();
        let placed = fill_page(&leaf, page, limit, rows)?;
        (placed == lines.len()).then_some(())
    }

    fn spread(
        self,
        lines: &[ParallelNoteLine],
        (first, last): (usize, usize),
        rows: &mut Vec<(usize, BlockOffset)>,
    ) -> Option<usize> {
        let limit = self.size.block();
        if first == last {
            return fill_page(lines, first, limit, rows);
        }
        let front = packed_prefix(lines, last, limit)?;
        let back = packed_prefix(lines.get(front..)?, last, limit)?;
        let count = front.checked_add(back)?;
        let packed = lines.get(count).is_some_and(|line| last >= line.page);
        let here = lines.get(..count)?;
        let cut = if packed {
            front
        } else {
            let local = here.partition_point(|line| line.page <= first);
            spread_cut(local, front, required_prefix(here, limit)?)
        };
        self.spread_leaf(here.get(..cut)?, (first, packed), rows)?;
        self.spread_leaf(here.get(cut..)?, (last, packed), rows)?;
        Some(count)
    }

    /// Adjust vertical parallel notes over each spread, leaving the opening page alone.
    ///
    /// Preserve the reference page where possible.
    /// Move the fewest lines across the binding that make both leaves fit.
    /// Overflow starts the next spread ahead of local notes.
    ///
    /// # Errors
    ///
    /// Returns an input error for an invalid reference, an unplaceable line, or a page number overflow.
    pub fn place_vertical_parallel_notes_by_spread(
        self,
        mut lines: &[ParallelNoteLine],
    ) -> Result<Vec<(usize, BlockOffset)>, InputError> {
        validate(lines, self.size.block())?;
        let mut rows = Vec::with_capacity(lines.len());
        let mut previous = 0_usize;
        while let Some(line) = lines.first() {
            let (first, last) = spread_pages(previous, line.page).ok_or_else(invalid)?;
            let used = self
                .spread(lines, (first, last), &mut rows)
                .ok_or_else(invalid)?;
            if used == 0 {
                return Err(invalid());
            }
            lines = lines.get(used..).ok_or_else(invalid)?;
            previous = last;
        }
        Ok(rows)
    }

    /// Return one page number and block offset for each parallel note line in reference order.
    ///
    /// Offsets run downwards in horizontal text and leftwards in vertical text.
    /// Lines that overflow start the following page before any local note.
    ///
    /// # Errors
    ///
    /// Returns an input error for unordered or missing references, a target outside the body,
    /// an unplaceable line, or an unrepresentable page number.
    pub fn place_parallel_notes(
        self,
        mut lines: &[ParallelNoteLine],
    ) -> Result<Vec<(usize, BlockOffset)>, InputError> {
        let limit = self.size.block();
        validate(lines, limit)?;
        let mut rows = Vec::with_capacity(lines.len());
        let mut page = 0_usize;
        while let Some(first) = lines.first() {
            page = first.page.max(page.checked_add(1).ok_or_else(invalid)?);
            let used = fill_page(lines, page, limit, &mut rows).ok_or_else(invalid)?;
            if used == 0 {
                return Err(invalid());
            }
            lines = lines.get(used..).ok_or_else(invalid)?;
        }
        Ok(rows)
    }
}
