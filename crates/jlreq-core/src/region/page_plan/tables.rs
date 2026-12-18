// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Release measured tables after the line and all notes sharing its reference.

use super::{PageError, PagePlan, PageSlot, SpanColumns};
use crate::axis::{BlockExtent, InlineExtent};
use crate::model::{ShapedText, WritingMode};
use crate::region::{DividableTable, PageCursor, PageGrid, TableFragment};
use alloc::vec::Vec;
use core::ops::Range;

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Table {
    mark: (usize, usize),
    id: usize,
    inline: InlineExtent,
    caption: Vec<BlockExtent>,
    header: Vec<BlockExtent>,
    rows: Vec<BlockExtent>,
    gap: Option<BlockExtent>,
    repeat: bool,
    both: bool,
}

impl Table {
    fn measured(&self) -> DividableTable<'_> {
        DividableTable {
            inline: self.inline,
            caption: &self.caption,
            header: &self.header,
            rows: &self.rows,
            gap: self.gap,
            repeat: self.repeat,
            both: self.both,
        }
    }
}

pub(crate) struct PlacedTables {
    pub(crate) after: PageSlot,
    pub(crate) remaining: Option<BlockExtent>,
    pub(crate) parts: Vec<(usize, TableFragment)>,
    pub(crate) closed: Vec<PageSlot>,
    pub(crate) slack: u128,
    pub(crate) rows: usize,
}

impl PlacedTables {
    fn advance(&mut self, plan: &PagePlan, spans: &SpanColumns) -> Option<()> {
        if self.after.used == 0_i32 && self.remaining.is_none() {
            return None;
        }
        let (next, cost) = spans.carry(plan, self.after, self.remaining)?;
        self.slack = self.slack.checked_add(cost)?;
        if plan.has_sidenotes() {
            self.closed.push(self.after);
        }
        self.after = next;
        self.remaining = None;
        Some(())
    }

    fn step(
        &self,
        grid: PageGrid,
        mode: WritingMode,
        table: (DividableTable<'_>, usize),
    ) -> Option<(TableFragment, PageSlot)> {
        let cursor = PageCursor::resume(grid, mode, self.after);
        let bottom = match self.remaining {
            Some(space) => space.checked_sub(grid.line_gap())?,
            None => grid.size().block(),
        };
        let (part, after) = table.0.fragment(cursor, table.1, bottom)?;
        Some((part, after.slot()))
    }

    fn insert(
        &mut self,
        plan: &PagePlan,
        (mode, spans): (WritingMode, &SpanColumns),
        source: &Table,
    ) -> Option<()> {
        let table = source.measured();
        let mut row = 0;
        self.rows = self.rows.checked_add(source.rows.len())?;
        let mut attempts = 0..spans.placement_attempts(source.rows.len())?;
        while row < source.rows.len() {
            attempts.next()?;
            let Some((part, after)) = self.step(plan.grid, mode, (table, row)) else {
                self.advance(plan, spans)?;
                continue;
            };
            row = part.rows().end;
            self.after = after;
            self.parts.push((source.id, part));
            if row < source.rows.len() {
                self.advance(plan, spans)?;
            }
        }
        Some(())
    }
}

impl PagePlan {
    /// Place a dividable table after the line containing the marked cluster.
    /// The plan copies the measured rows and preserves registration order at a shared mark.
    #[must_use]
    pub fn with_table(mut self, paragraph: usize, byte: usize, table: DividableTable<'_>) -> Self {
        let mark = (paragraph, byte);
        let record = Table {
            mark,
            id: self.tables.len(),
            inline: table.inline,
            rows: table.rows.to_vec(),
            caption: table.caption.to_vec(),
            header: table.header.to_vec(),
            gap: table.gap,
            repeat: table.repeat,
            both: table.both,
        };
        let index = self.tables.partition_point(|t| t.mark <= mark);
        self.tables.insert(index, record);
        self
    }

    pub(crate) fn check_tables<'a>(
        &self,
        source: impl Fn(usize) -> Option<(&'a ShapedText, WritingMode)>,
    ) -> Result<(), (usize, PageError)> {
        self.tables
            .iter()
            .filter_map(|table| match self.check_table(table, &source) {
                Ok(()) => None,
                Err(error) => Some((table.id, error)),
            })
            .min_by_key(|(id, _)| *id)
            .map_or(Ok(()), Err)
    }

    fn check_table<'a>(
        &self,
        table: &Table,
        source: impl Fn(usize) -> Option<(&'a ShapedText, WritingMode)>,
    ) -> Result<(), PageError> {
        let (block, byte) = table.mark;
        let Some((text, mode)) = source(block) else {
            return Err(PageError::InvalidTableAnchor);
        };
        if self.heading(block).is_some()
            || text
                .clusters()
                .binary_search_by_key(&byte, |c| c.range().start)
                .is_err()
        {
            return Err(PageError::InvalidTableAnchor);
        }
        let measured = table.measured();
        let limit = self.grid.size().block();
        if !measured.valid(self.grid.line_extent())
            || table.rows.iter().any(|&row| row > limit)
            || measured
                .fragment(PageCursor::new(self.grid, mode), 0, limit)
                .is_none()
        {
            return Err(PageError::TableDoesNotFit);
        }
        Ok(())
    }

    pub(crate) fn has_table(&self, range: &Range<(usize, usize)>) -> bool {
        self.tables
            .get(
                self.tables
                    .partition_point(|table| table.mark < range.start),
            )
            .is_some_and(|table| table.mark < range.end)
    }

    pub(crate) fn place_tables(
        &self,
        from: (PageSlot, Option<BlockExtent>),
        geometry: (WritingMode, &SpanColumns),
        range: Range<(usize, usize)>,
    ) -> Result<PlacedTables, (usize, usize)> {
        let mut placed = PlacedTables {
            after: from.0,
            remaining: from.1,
            parts: Vec::new(),
            closed: Vec::new(),
            slack: 0,
            rows: 0,
        };
        let start = self.tables.partition_point(|t| t.mark < range.start);
        for table in self
            .tables
            .iter()
            .skip(start)
            .take_while(|t| t.mark < range.end)
        {
            placed
                .insert(self, geometry, table)
                .ok_or((table.mark.1, table.id))?;
        }
        Ok(placed)
    }
}

#[cfg(test)]
mod tests {
    use super::{BlockExtent, PageGrid, PagePlan, PageSlot, SpanColumns, WritingMode};

    #[test]
    fn a_table_continuation_leaves_only_an_occupied_column() {
        let plan = PagePlan::new(PageGrid::new(8, 4, 4, 1).expect("grid"));
        let spans = SpanColumns::default();
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            for used in [0_i32, 1_i32] {
                for remaining in [None, Some(BlockExtent::from_units(8))] {
                    let at = PageSlot { ordinal: 0, used };
                    let mut cursor = plan
                        .place_tables((at, remaining), (mode, &spans), (0, 0)..(0, 0))
                        .expect("no tables");
                    let moved = cursor.advance(&plan, &spans);
                    if used == 0_i32 && remaining.is_none() {
                        assert_eq!(moved, None);
                        assert_eq!(cursor.after, at);
                        assert_eq!(cursor.slack, 0);
                    } else {
                        assert_eq!(moved, Some(()));
                        assert_eq!(cursor.after, at.next().expect("next column"));
                        assert_eq!(cursor.remaining, None);
                    }
                }
            }
        }
    }
}
