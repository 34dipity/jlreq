// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Turn preceding body lines before a column-spanning heading in JLReq §4.1.11.

use super::{PageCursor, PagePlan, PageSlot, SpanningHeading};
use crate::model::{InputError, InputErrorCode, WritingMode};
use crate::region::HeadingStart;
use alloc::vec::Vec;

#[cfg(kani)]
mod kani_laws;

impl PagePlan {
    /// Reserve adjacent columns for a heading at a zero-based paragraph index.
    ///
    /// # Errors
    ///
    /// Returns an input error for incompatible reservations or a span outside the page.
    pub fn with_spanning_heading(
        mut self,
        index: usize,
        heading: SpanningHeading,
    ) -> Result<Self, InputError> {
        if heading.measure(self.grid).is_none() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a spanning heading must fit the page",
            ));
        }
        self = self.with_heading(index, heading.heading())?;
        self.spans.insert(index, heading);
        Ok(self)
    }

    pub(crate) fn spanning(&self, index: usize) -> Option<SpanningHeading> {
        self.spans.get(&index).copied()
    }

    pub(crate) fn spanning_measure(
        &self,
        heading: SpanningHeading,
    ) -> Option<crate::axis::InlineExtent> {
        heading.measure(self.grid)
    }

    pub(crate) fn has_spans(&self) -> bool {
        !self.spans.is_empty()
    }
}

/// The suffix before a heading, in source order.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BodyFold {
    first: PageSlot,
    through: usize,
    pub(crate) count: usize,
    rows: usize,
}

impl BodyFold {
    pub(crate) fn heading(self) -> Option<PageSlot> {
        let Ok(rows) = i32::try_from(self.rows) else {
            return None;
        };
        Some(PageSlot {
            used: self.first.used.checked_add(rows)?,
            ..self.first
        })
    }

    pub(crate) const fn precedes(self, slot: PageSlot) -> bool {
        self.through <= slot.ordinal
    }

    pub(crate) fn line(self, index: usize) -> Option<PageSlot> {
        if index >= self.count {
            return None;
        }
        let ordinal = self
            .first
            .ordinal
            .checked_add(index.checked_div(self.rows)?)?;
        let Ok(offset) = i32::try_from(index.checked_rem(self.rows)?) else {
            return None;
        };
        Some(PageSlot {
            ordinal,
            used: self.first.used.checked_add(offset)?,
        })
    }
}

/// Store only columns that already contain lines or a reservation.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SpanColumns {
    movable: Vec<(usize, usize)>,
    fixed: Option<PageSlot>,
    reserved: Vec<(usize, usize, i32)>,
}

impl SpanColumns {
    pub(crate) fn start(&self, mut at: PageSlot) -> PageSlot {
        for &(first, end, used) in &self.reserved {
            if (first..end).contains(&at.ordinal) {
                at.used = at.used.max(used);
            }
        }
        at
    }

    /// All columns up to the next edge have the same reserved rows.
    fn edge_distance(&self, column: usize) -> Option<core::num::NonZeroUsize> {
        self.reserved
            .iter()
            .flat_map(|&(first, end, _)| [first, end])
            .filter_map(|edge| core::num::NonZeroUsize::new(edge.checked_sub(column)?))
            .min()
    }

    /// Skip a whole run only after an object fails in the space below its heading.
    pub(crate) fn ordinary_heading(
        &self,
        plan: &PagePlan,
        head: (super::BlockHeading, WritingMode),
        (start, depths): (PageSlot, &[crate::axis::BlockExtent]),
    ) -> Option<(super::LineSpace, Vec<super::PagePosition>)> {
        let placed = plan.heading_space(head, start, depths)?;
        let mut first = self.start(placed.0.at);
        if first == placed.0.at {
            return Some(placed);
        }
        let (heading, _) = head;
        while first.used > 0_i32
            && (heading.start() != HeadingStart::Auto
                || heading.line_span() >= plan.grid.lines_per_column().checked_sub(first.used)?)
        {
            let distance = self.edge_distance(first.ordinal)?;
            first = self.start(PageSlot {
                ordinal: first.ordinal.checked_add(distance.get())?,
                used: 0,
            });
        }
        plan.heading_space(head, first, depths)
    }

    pub(crate) fn suffix(
        &self,
        plan: &PagePlan,
        at: PageSlot,
        first: i32,
    ) -> Option<(i32, PageSlot)> {
        let floor = self.start(at.next()?).used;
        let after = at.shifted(first, floor)?;
        (after.used <= plan.grid.lines_per_column()).then_some((floor, after))
    }

    pub(crate) fn next_fit(
        &self,
        at: PageSlot,
        fits: impl Fn(PageSlot) -> bool,
    ) -> Option<PageSlot> {
        let mut next = self.start(at.next()?);
        while !fits(next) {
            let distance = self.edge_distance(next.ordinal)?;
            next = self.start(PageSlot {
                ordinal: next.ordinal.checked_add(distance.get())?,
                used: 0,
            });
        }
        Some(next)
    }

    /// A fragment consumes at least one row.
    /// The first failure can leave a partly occupied column.
    /// Each later failure must cross an edge of a reserved span.
    pub(super) fn placement_attempts(&self, rows: usize) -> Option<usize> {
        let edges = self.reserved.len().checked_mul(2)?;
        rows.checked_add(1)?.checked_add(edges)
    }

    pub(super) fn carry(
        &self,
        plan: &PagePlan,
        at: PageSlot,
        remaining: Option<crate::axis::BlockExtent>,
    ) -> Option<(PageSlot, u128)> {
        let cost = plan.break_cost(at, 0, remaining)?;
        let mut next = at.next()?;
        if remaining.is_none() && at.used > 0_i32 && self.start(PageSlot { used: 0, ..at }) == at {
            let distance = self.edge_distance(at.ordinal)?;
            next.ordinal = at.ordinal.checked_add(distance.get())?;
        }
        let Ok(count) = u128::try_from(next.ordinal.checked_sub(at.ordinal)?) else {
            return None;
        };
        Some((self.start(next), cost.checked_mul(count)?))
    }

    fn page(&mut self, plan: &PagePlan, at: PageSlot) -> Option<()> {
        let Ok(columns) = usize::try_from(plan.grid.columns()) else {
            return None;
        };
        let page = at.ordinal.checked_sub(at.ordinal.checked_rem(columns)?)?;
        if self
            .movable
            .first()
            .is_some_and(|&(column, _)| column < page)
        {
            self.movable.clear();
        }
        self.reserved.retain(|&(_, end, _)| end > page);
        self.fixed = self.fixed.filter(|p| p.ordinal >= page);
        Some(())
    }

    /// Only starts in this inclusive interval can intersect a preceding line.
    fn window(
        grid: super::PageGrid,
        span: SpanningHeading,
        at: PageSlot,
    ) -> Option<(usize, usize)> {
        let Ok(columns) = usize::try_from(grid.columns()) else {
            return None;
        };
        let local = at.ordinal.checked_rem(columns)?;
        let page = at.ordinal.checked_sub(local)?;
        let last = grid.columns().checked_sub(span.columns())?;
        let Ok(column) = i32::try_from(local) else {
            return None;
        };
        let line = at.used.min(grid.lines_per_column().checked_sub(1)?);
        let first = span.first_column(grid, column, line)?;
        let Ok(lower) = usize::try_from(first) else {
            return None;
        };
        let Ok(upper) = usize::try_from(span.requested_column().unwrap_or(last)) else {
            return None;
        };
        Some((page.checked_add(lower)?, page.checked_add(upper)?))
    }

    /// Lines in columns beyond the last available start have identical membership.
    fn remember(
        &mut self,
        grid: super::PageGrid,
        span: SpanningHeading,
        at: PageSlot,
    ) -> Option<()> {
        let (first, last) = Self::window(grid, span, at)?;
        let ordinal = at.ordinal;
        self.movable.retain(|&(column, _)| column >= first);
        if ordinal < first {
            return Some(());
        }
        let key = ordinal.min(last);
        if let Some((_, count)) = self.movable.last_mut().filter(|entry| entry.0 == key) {
            *count = count.checked_add(1)?;
        } else {
            self.movable.push((key, 1));
        }
        Some(())
    }

    pub(crate) fn record(
        &mut self,
        (plan, index): (&PagePlan, usize),
        slots: (PageSlot, PageSlot),
        unobstructed: bool,
    ) -> Option<()> {
        if !plan.has_spans() {
            return Some(());
        }
        let (at, after) = slots;
        self.page(plan, after)?;
        let Some((_, &span)) = plan.spans.range(index..).next() else {
            self.movable.clear();
            self.fixed = None;
            return Some(());
        };
        if unobstructed
            && plan.bands.is_empty()
            && after.ordinal == at.ordinal
            && at.used.checked_add(1) == Some(after.used)
        {
            self.remember(plan.grid, span, after)?;
        } else {
            self.movable.clear();
            self.fixed = Some(after);
        }
        Some(())
    }

    pub(crate) fn reserve(
        &mut self,
        plan: &PagePlan,
        fold: BodyFold,
        after: PageSlot,
    ) -> Option<()> {
        self.page(plan, after)?;
        self.movable.clear();
        self.fixed = Some(after);
        self.reserved
            .push((after.ordinal, fold.through, after.used));
        Some(())
    }

    fn over(
        &self,
        heading: SpanningHeading,
        first: usize,
        (lines, booked): (i32, Option<PageSlot>),
    ) -> Option<BodyFold> {
        let Ok(columns) = usize::try_from(heading.columns()) else {
            return None;
        };
        let through = first.checked_add(columns)?;
        let mut first_slot = PageSlot {
            ordinal: first,
            used: 0,
        };
        if let Some(fixed) = self.fixed {
            if fixed.ordinal > first {
                return None;
            }
            if fixed.ordinal == first {
                first_slot.used = fixed.used;
            }
        }
        if let Some(slot) = booked.filter(|entry| (first..through).contains(&entry.ordinal)) {
            first_slot.used = first_slot.used.max(slot.used);
        }
        for &(start, end, used) in &self.reserved {
            if start < through && first < end {
                first_slot.used = first_slot.used.max(used);
            }
        }
        let count = self
            .movable
            .iter()
            .filter(|&&(col, _)| col >= first)
            .try_fold(0_usize, |total, (_, amount)| total.checked_add(*amount))?;
        let fold = BodyFold {
            first: first_slot,
            through,
            count,
            rows: count.div_ceil(columns),
        };
        let bottom = fold
            .heading()?
            .used
            .checked_add(heading.heading().line_span())?;
        (bottom < lines).then_some(fold)
    }

    pub(crate) fn turn(
        &self,
        plan: &PagePlan,
        head: (SpanningHeading, WritingMode),
        (at, booked): (PageSlot, Option<PageSlot>),
    ) -> Option<BodyFold> {
        let (heading, mode) = head;
        let grid = plan.grid;
        let Ok(columns) = usize::try_from(grid.columns()) else {
            return None;
        };
        let policy = heading.heading().start();
        let cursor = PageCursor::resume(grid, mode, at)
            .heading_start(policy)?
            .slot();
        let column = cursor.ordinal.checked_rem(columns)?;
        let page = cursor.ordinal.checked_sub(column)?;
        let page_end = page.checked_add(columns)?;
        let Ok(local) = i32::try_from(column) else {
            return None;
        };
        let Ok(preferred) = usize::try_from(heading.first_column(grid, local, cursor.used)?) else {
            return None;
        };
        let initial = page.checked_add(preferred)?;
        let explicit = heading.requested_column().is_some();
        let first = if !explicit && policy == HeadingStart::Column {
            cursor.ordinal
        } else {
            initial
        };
        let available = |start| {
            let fold = self.over(heading, start, (grid.lines_per_column(), booked))?;
            (policy == HeadingStart::Auto
                || fold.heading()?.used == 0_i32 && start >= cursor.ordinal)
                .then_some(fold)
        };
        let options = [
            Some(first),
            first.checked_add(1),
            cursor.ordinal.checked_add(1),
        ];
        for start in options.into_iter().flatten() {
            if explicit && start != initial {
                continue;
            }
            if let Some(fold) = available(start).filter(|fold| fold.through <= page_end) {
                return Some(fold);
            }
        }
        let Ok(offset) = usize::try_from(heading.requested_column().unwrap_or(0_i32)) else {
            return None;
        };
        let stride = if matches!(policy, HeadingStart::Recto | HeadingStart::Verso) {
            columns.checked_mul(2)?
        } else {
            columns
        };
        let next = page.checked_add(stride)?;
        let candidate = next.checked_add(offset)?;
        available(candidate).or_else(|| available(candidate.checked_add(stride)?))
    }
}
