// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Split a measured table only between data rows under JLReq §4.4.6.

use alloc::vec::Vec;
use core::ops::Range;

use super::{PageCursor, PagePosition, WritingMode};
use crate::axis::{BlockExtent, BlockOffset, InlineExtent, block_extent};

#[cfg(kani)]
mod kani_laws;

/// A table whose measurements include cell padding and rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DividableTable<'a> {
    pub(in crate::region) inline: InlineExtent,
    pub(in crate::region) caption: &'a [BlockExtent],
    pub(in crate::region) header: &'a [BlockExtent],
    pub(in crate::region) rows: &'a [BlockExtent],
    pub(in crate::region) gap: Option<BlockExtent>,
    pub(in crate::region) repeat: bool,
    pub(in crate::region) both: bool,
}

impl<'a> DividableTable<'a> {
    /// Set the table width and the depth of each indivisible data row.
    #[must_use]
    pub const fn new(inline: InlineExtent, rows: &'a [BlockExtent]) -> Self {
        Self {
            inline,
            caption: &[],
            header: &[],
            rows,
            gap: None,
            repeat: false,
            both: false,
        }
    }

    /// Include the caption lines only in the first fragment.
    #[must_use]
    pub const fn with_caption(mut self, lines: &'a [BlockExtent]) -> Self {
        self.caption = lines;
        self
    }

    /// Group all header rows with the first data row of the fragment.
    #[must_use]
    pub const fn with_header(mut self, rows: &'a [BlockExtent]) -> Self {
        self.header = rows;
        self
    }

    /// Replace the default line gap after the anchor line.
    #[must_use]
    pub const fn with_gap(mut self, gap: BlockExtent) -> Self {
        self.gap = Some(gap);
        self
    }

    /// Repeat the header even on odd vertical continuation pages.
    #[must_use]
    pub const fn repeat_every_header(mut self) -> Self {
        self.repeat = true;
        self
    }

    /// Draw both sides of a split instead of just the continuation edge.
    #[must_use]
    pub const fn show_both_rules(mut self) -> Self {
        self.both = true;
        self
    }

    fn includes_header(self, first: bool, mode: WritingMode, page: usize) -> bool {
        !self.header.is_empty()
            && (first || self.repeat || mode == WritingMode::HorizontalTb || page % 2 == 0)
    }

    pub(super) const fn row_count(self) -> usize {
        self.rows.len()
    }

    pub(in crate::region) fn valid(self, limit: InlineExtent) -> bool {
        self.inline.is_positive()
            && self.inline <= limit
            && !self.rows.is_empty()
            && self.gap.is_none_or(|gap| !gap.is_negative())
            && self
                .rows
                .iter()
                .chain(self.caption)
                .chain(self.header)
                .all(|row| row.is_positive())
    }

    pub(in crate::region) fn fragment(
        self,
        cursor: PageCursor,
        start: usize,
        bottom: BlockExtent,
    ) -> Option<(TableFragment, PageCursor)> {
        let grid = cursor.grid;
        let initial = grid.position(cursor.mode, cursor.ordinal, cursor.slot)?;
        let caption = start == 0 && !self.caption.is_empty();
        let header = self.includes_header(start == 0, cursor.mode, initial.page());
        let gap = self.gap.unwrap_or(grid.line_gap);
        let room = cursor.table_room(gap, bottom)?;
        let mut free = room;
        if caption {
            free = reserve(free, self.caption)?;
        }
        if header {
            free = reserve(free, self.header)?;
        }
        let (count, rest) = data_rows(free, self.rows.get(start..)?)?;
        let end = start.checked_add(count)?;
        let depth = room.checked_sub(rest)?;
        let used = bottom.checked_sub(rest)?;
        let edge = bottom.checked_sub(room)?;
        let position = cursor.on_line(BlockOffset::zero().advanced_by(edge), depth)?;
        let slot = used.covering_cells(block_extent(grid.em), grid.line_gap)?;
        let trailing = self.both || end == self.rows.len();
        Some((
            TableFragment {
                position,
                rows: start..end,
                caption,
                header,
                depth,
                rules: (true, trailing),
            },
            PageCursor { slot, ..cursor },
        ))
    }
}

fn reserve(mut free: BlockExtent, lines: &[BlockExtent]) -> Option<BlockExtent> {
    for &line in lines {
        if line > free {
            return None;
        }
        free = free.checked_sub(line)?;
    }
    Some(free)
}

fn data_rows(mut free: BlockExtent, rows: &[BlockExtent]) -> Option<(usize, BlockExtent)> {
    let mut count = 0_usize;
    for &row in rows {
        if row > free {
            break;
        }
        free = free.checked_sub(row)?;
        count = count.checked_add(1)?;
    }
    (count != 0).then_some((count, free))
}

/// A nonempty range of data rows with the leading material on its page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableFragment {
    position: PagePosition,
    rows: Range<usize>,
    caption: bool,
    header: bool,
    depth: BlockExtent,
    rules: (bool, bool),
}

impl TableFragment {
    /// Physical top left of the table fragment.
    #[must_use]
    pub const fn position(&self) -> PagePosition {
        self.position
    }

    /// Half-open interval in the original data rows.
    #[must_use]
    pub const fn rows(&self) -> Range<usize> {
        self.rows.start..self.rows.end
    }

    /// Depth including the caption and header when present.
    #[must_use]
    pub const fn depth(&self) -> BlockExtent {
        self.depth
    }

    /// Whether the fragment opens with the caption.
    #[must_use]
    pub const fn has_caption(&self) -> bool {
        self.caption
    }

    /// Whether the fragment includes the original header rows.
    #[must_use]
    pub const fn has_header(&self) -> bool {
        self.header
    }

    /// The leading edge of a fragment always keeps its rule.
    #[must_use]
    pub const fn leading_rule(&self) -> bool {
        self.rules.0
    }

    /// Whether to draw the trailing edge of the fragment.
    #[must_use]
    pub const fn trailing_rule(&self) -> bool {
        self.rules.1
    }
}

impl PageCursor {
    fn table_room(self, gap: BlockExtent, total: BlockExtent) -> Option<BlockExtent> {
        let grid = self.grid;
        if self.slot == 0_i32 {
            return Some(total);
        }
        let prior = block_extent(grid.em).grid_span(self.slot, grid.line_gap)?;
        total.checked_sub(prior)?.checked_sub(gap)
    }

    /// Fit a table after the anchor line, leaving the cursor unchanged on refusal.
    ///
    /// Returns `None` for invalid measurements or an inseparable group that exceeds a column.
    pub fn table(&mut self, table: DividableTable<'_>) -> Option<Vec<TableFragment>> {
        if !table.valid(self.grid.line_extent) {
            return None;
        }
        let mut cursor = self.available()?;
        let mut start = 0;
        let mut result = Vec::new();
        for _ in table.rows {
            let step = table.fragment(cursor, start, self.grid.size.block());
            let (part, after) = if step.is_none() && cursor.slot != 0_i32 {
                table.fragment(cursor.next_column()?, start, self.grid.size.block())?
            } else {
                step?
            };
            start = part.rows.end;
            result.push(part);
            if start == table.rows.len() {
                *self = after;
                return Some(result);
            }
            cursor = after.next_column()?;
        }
        None
    }
}
