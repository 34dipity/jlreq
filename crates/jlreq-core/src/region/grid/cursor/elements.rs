// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Share one column between the body, anchored objects, and footnote continuations.

use super::super::{FootnoteLine, FootnotePlacement, Illustration, IllustrationPosition};
use super::{BlockHeading, DividableTable, PageCursor, PageGrid, PagePosition, TableFragment};
use crate::axis::{BlockExtent, BlockOffset, PagePoint, block_extent};
use crate::model::WritingMode;
use alloc::vec::Vec;

#[cfg(kani)]
mod kani_laws;

/// A measured item in reference order.
/// Place each anchor's objects immediately after the line or heading that releases them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageElement<'a> {
    /// A body line and its measured depth.
    Line(BlockExtent),
    /// One indivisible heading and its individual line depths.
    Heading(BlockHeading, &'a [BlockExtent]),
    /// One line of a newly released or continued footnote.
    Footnote(FootnoteLine),
    /// A relatively placed illustration.
    Illustration(Illustration),
    /// A table that can continue in the following columns.
    Table(DividableTable<'a>),
}

/// The fragment of a measured item that appears at a given position.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageElementKind {
    /// The complete body line.
    Line,
    /// The zero-based line within the heading.
    Heading(usize),
    /// The footnote line and the start of its separator, if present.
    Footnote(Option<PagePoint>),
    /// The placement of the illustration relative to its reference.
    Illustration(IllustrationPosition),
    /// A nonempty data row range with all required leading material.
    Table(TableFragment),
}

/// One physical position and the original element it represents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedElement {
    index: usize,
    position: PagePosition,
    kind: PageElementKind,
}

impl PlacedElement {
    /// The index of the original element in reference order.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    /// The position in the physical column.
    #[must_use]
    pub const fn position(&self) -> PagePosition {
        self.position
    }

    /// The fragment at this position.
    #[must_use]
    pub const fn kind(&self) -> &PageElementKind {
        &self.kind
    }
}

/// The first element without a legal placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnplacedElement(usize);

impl UnplacedElement {
    /// The original index of the element that could not fit.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }
}

struct Column {
    cursor: PageCursor,
    remaining: BlockExtent,
    numbers: Vec<usize>,
    notes: Vec<FootnoteLine>,
    rows: Vec<PlacedElement>,
    trailing: Vec<(usize, i32, BlockExtent)>,
    deferred: Option<(usize, Illustration)>,
}

impl Column {
    const fn new(grid: PageGrid, mode: WritingMode) -> Self {
        Self {
            cursor: PageCursor::new(grid, mode),
            remaining: grid.size.block(),
            numbers: Vec::new(),
            notes: Vec::new(),
            rows: Vec::new(),
            trailing: Vec::new(),
            deferred: None,
        }
    }

    const fn bottom(
        remaining: BlockExtent,
        gap: BlockExtent,
        has_notes: bool,
    ) -> Option<BlockExtent> {
        if has_notes {
            remaining.checked_sub(gap)
        } else {
            Some(remaining)
        }
    }

    fn edge(&self) -> Option<BlockExtent> {
        Self::bottom(
            self.remaining,
            self.cursor.grid.line_gap,
            !self.notes.is_empty(),
        )
    }

    fn used(&self, slot: i32) -> Option<BlockExtent> {
        let grid = self.cursor.grid;
        if slot == 0_i32 {
            return Some(BlockExtent::zero());
        }
        block_extent(grid.em).grid_span(slot, grid.line_gap)
    }

    fn occupied(&self) -> bool {
        self.cursor.slot != 0_i32 || !self.notes.is_empty()
    }

    fn close_notes(&mut self) -> Option<()> {
        if self.notes.is_empty() {
            return Some(());
        }
        let grid = self.cursor.grid;
        let bottom = grid.bottom_notes(self.cursor.ordinal, &self.notes)?;
        if bottom.len() != self.numbers.len() {
            return None;
        }
        for (index, part) in self.numbers.drain(..).zip(bottom) {
            let FootnotePlacement::Note { position, rule, .. } = part else {
                return None;
            };
            self.rows.push(PlacedElement {
                index,
                position,
                kind: PageElementKind::Footnote(rule),
            });
        }
        self.notes.clear();
        self.remaining = grid.size.block();
        Some(())
    }

    fn advance(&mut self) -> Option<()> {
        if !self.occupied() && self.deferred.is_none() {
            return None;
        }
        self.close_notes()?;
        self.trailing.clear();
        self.cursor = self.cursor.next_column()?;
        if let Some((index, item)) = self.deferred.take() {
            self.insert_figure(index, item, IllustrationPosition::NextColumn)?;
        }
        Some(())
    }

    /// Lines and notes can try the current column, a deferred figure's column and an empty one.
    fn line(&mut self, index: usize, depth: BlockExtent) -> Option<()> {
        let grid = self.cursor.grid;
        let cell = block_extent(grid.em);
        let count = depth.covering_cells(cell, grid.line_gap)?;
        if count > grid.lines {
            return None;
        }
        for _ in 0..3_usize {
            let last = self.cursor.slot.checked_add(count)?;
            if last <= grid.lines && self.used(last)? <= self.edge()? {
                let first = cell.grid_origin(self.cursor.slot, grid.lines, grid.line_gap)?;
                let position = self.cursor.on_line(first, depth)?;
                self.rows.push(PlacedElement {
                    index,
                    position,
                    kind: PageElementKind::Line,
                });
                self.trailing.push((index, self.cursor.slot, depth));
                self.cursor.slot = last;
                return Some(());
            }
            self.advance()?;
        }
        None
    }

    fn note_room(&self, note: FootnoteLine) -> Option<BlockExtent> {
        let space = note.take(self.remaining, self.notes.is_empty())?;
        let leading = Self::bottom(space, self.cursor.grid.line_gap, self.cursor.slot > 0_i32)?;
        (self.used(self.cursor.slot)? <= leading).then_some(space)
    }

    fn note(&mut self, index: usize, note: FootnoteLine) -> Option<()> {
        let grid = self.cursor.grid;
        if self.cursor.mode != WritingMode::HorizontalTb || !note.fits_column(grid) {
            return None;
        }
        for _ in 0..3_usize {
            if let Some(space) = self.note_room(note) {
                self.remaining = space;
                self.numbers.push(index);
                self.notes.push(note);
                return Some(());
            }
            self.advance()?;
        }
        None
    }

    fn heading(
        &mut self,
        index: usize,
        heading: BlockHeading,
        depths: &[BlockExtent],
    ) -> Option<()> {
        if self.deferred.is_some() {
            self.advance()?;
        }
        let mut next = self.cursor;
        let initial = next.heading(heading, depths)?;
        let placements = if next.ordinal == self.cursor.ordinal
            && !self.notes.is_empty()
            && self.used(next.slot)? >= self.edge()?
        {
            self.advance()?;
            next = self.cursor;
            next.heading(heading, depths)?
        } else {
            initial
        };
        if next.ordinal != self.cursor.ordinal {
            self.close_notes()?;
        }
        self.cursor = next;
        for (line, position) in placements.into_iter().enumerate() {
            self.rows.push(PlacedElement {
                index,
                position,
                kind: PageElementKind::Heading(line),
            });
        }
        Some(())
    }

    fn table(&mut self, index: usize, table: DividableTable<'_>) -> Option<()> {
        if !table.valid(self.cursor.grid.line_extent) {
            return None;
        }
        if self.deferred.is_some() {
            self.advance()?;
        }
        let mut start = 0;
        // Only the initial column can lack room for a fragment that fits an empty column.
        for _ in 0..=table.row_count() {
            let Some((part, after)) = table.fragment(self.cursor, start, self.edge()?) else {
                self.advance()?;
                continue;
            };
            let position = part.position();
            start = part.rows().end;
            self.rows.push(PlacedElement {
                index,
                position,
                kind: PageElementKind::Table(part),
            });
            self.cursor = after;
            if start == table.row_count() {
                return Some(());
            }
            self.advance()?;
        }
        None
    }

    fn first_movable(&self, item: Illustration) -> Option<usize> {
        let grid = self.cursor.grid;
        let cell = block_extent(grid.em);
        let limit = self.edge()?.checked_sub(item.size().block())?;
        for (first, &(_, slot, _)) in self.trailing.iter().enumerate().rev() {
            let before = cell.grid_origin(slot, grid.lines, grid.line_gap)?;
            if BlockOffset::zero().extent_to(before) > limit {
                continue;
            }
            return Some(first);
        }
        Some(self.trailing.len())
    }

    fn displace(&mut self, index: usize, item: Illustration) -> Option<()> {
        let first = self.first_movable(item)?;
        if first < self.trailing.len() {
            let slot = self.trailing.get(first)?.1;
            let moved = self.trailing.split_off(first);
            self.rows
                .truncate(self.rows.len().checked_sub(moved.len())?);
            self.cursor.slot = slot;
            self.insert_figure(index, item, IllustrationPosition::ColumnFoot)?;
            self.advance()?;
            for (source, _, depth) in moved {
                self.line(source, depth)?;
            }
            return Some(());
        }
        self.trailing.clear();
        self.deferred = Some((index, item));
        Some(())
    }

    fn figure(&mut self, index: usize, item: Illustration) -> Option<()> {
        if self.deferred.is_some() {
            self.advance()?;
        }
        let grid = self.cursor.grid;
        let cell = block_extent(grid.em);
        let start = cell.grid_origin(self.cursor.slot, grid.lines, grid.line_gap);
        let room = if let Some(origin) = start {
            let distance = BlockOffset::zero().extent_to(origin);
            let edge = self.edge()?;
            if edge > distance {
                edge.checked_sub(distance)?
            } else {
                BlockExtent::zero()
            }
        } else {
            BlockExtent::zero()
        };
        let placement = item.position(grid, room)?;
        if placement == IllustrationPosition::ColumnFoot {
            return self.displace(index, item);
        }
        self.trailing.clear();
        if placement == IllustrationPosition::AfterReference {
            return self.insert_figure(index, item, placement);
        }
        self.deferred = Some((index, item));
        Some(())
    }

    fn insert_figure(
        &mut self,
        index: usize,
        item: Illustration,
        placement: IllustrationPosition,
    ) -> Option<()> {
        let position = self
            .cursor
            .place_illustration(item, placement, self.edge()?)?;
        self.rows.push(PlacedElement {
            index,
            position,
            kind: PageElementKind::Illustration(placement),
        });
        Some(())
    }

    fn insert(&mut self, index: usize, item: PageElement<'_>) -> Option<()> {
        if !matches!(item, PageElement::Line(_) | PageElement::Illustration(_)) {
            self.trailing.clear();
        }
        match item {
            PageElement::Line(depth) => self.line(index, depth),
            PageElement::Heading(heading, lines) => self.heading(index, heading, lines),
            PageElement::Footnote(note) => self.note(index, note),
            PageElement::Illustration(picture) => self.figure(index, picture),
            PageElement::Table(table) => self.table(index, table),
        }
    }
}

impl PageCursor {
    pub(in crate::region) fn place_illustration(
        &mut self,
        item: Illustration,
        placement: IllustrationPosition,
        bottom: BlockExtent,
    ) -> Option<PagePosition> {
        let grid = self.grid;
        let cell = block_extent(grid.em);
        let depth = item.size().block();
        let count = depth.covering_cells(cell, grid.line_gap)?;
        let end = self.slot.checked_add(count)?;
        if end > grid.lines {
            return None;
        }
        let origin = cell.grid_origin(self.slot, grid.lines, grid.line_gap)?;
        let before = BlockOffset::zero().extent_to(origin);
        let spare = bottom.checked_sub(before)?;
        if spare < depth {
            return None;
        }
        let available = cell.grid_span(count, grid.line_gap)?.min(spare);
        let extra = available.checked_sub(depth)?;
        let start = match placement {
            IllustrationPosition::ColumnFoot => {
                BlockOffset::zero().advanced_by(bottom.checked_sub(depth)?)
            },
            IllustrationPosition::NextColumn => origin,
            IllustrationPosition::AfterReference => {
                origin.advanced_by(extra.checked_sub(extra.half_rounded_up())?)
            },
        };
        let mut position = self.on_line(start, depth)?;
        let side = grid.line_extent.checked_sub(item.size().inline())?;
        let inline = grid
            .column_origin(position.column(), position.is_left())?
            .advanced_by(side.checked_sub(side.half_rounded_up())?);
        position.origin = match self.mode {
            WritingMode::HorizontalTb => PagePoint::horizontal(inline, start),
            WritingMode::VerticalRl => {
                let far = BlockOffset::zero().advanced_by(grid.size.block());
                let across = start.extent_to(far).checked_sub(depth)?;
                PagePoint::vertical(BlockOffset::zero().advanced_by(across), inline)
            },
        };
        self.slot = end;
        Some(position)
    }
}

impl PageGrid {
    /// Lay out the measured elements in physical column order with their source indices.
    ///
    /// # Errors
    ///
    /// Returns the failing element without publishing any partial columns.
    pub fn place_elements(
        self,
        mode: WritingMode,
        elements: &[PageElement<'_>],
    ) -> Result<Vec<PlacedElement>, UnplacedElement> {
        let mut column = Column::new(self, mode);
        for (index, &item) in elements.iter().enumerate() {
            column.insert(index, item).ok_or(UnplacedElement(index))?;
        }
        if let Some((index, _)) = column.deferred {
            column.advance().ok_or(UnplacedElement(index))?;
        }
        if let Some(&index) = column.numbers.first() {
            column.close_notes().ok_or(UnplacedElement(index))?;
        }
        Ok(column.rows)
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, FootnoteLine, Illustration, PageGrid, WritingMode, block_extent};
    use crate::axis::InlineExtent;
    use crate::model::Size;

    #[test]
    fn only_content_or_a_deferred_figure_can_advance_a_column() {
        let grid = PageGrid::new(8, 4, 4, 1).expect("grid");
        let extent = InlineExtent::from_units(6);
        let depth = block_extent(6);
        let [horizontal, vertical] = WritingMode::ALL;
        for (mode, accepts_note) in [(horizontal, true), (vertical, false)] {
            let mut column = Column::new(grid, mode);
            assert_eq!(column.advance(), None);
            assert_eq!(column.cursor.ordinal, 0);
            column.line(0, depth).expect("body");
            column.advance().expect("body alone");
            let note = FootnoteLine::new(0, extent, depth).expect("note");
            if accepts_note {
                column.note(1, note).expect("room for the separator");
                column.advance().expect("note alone");
            } else {
                assert_eq!(column.note(1, note), None);
            }
            assert_eq!(column.advance(), None);
            column.deferred = Some((
                2,
                Illustration::new(Size::new(extent, depth).expect("size")),
            ));
            column.advance().expect("deferred figure");
            let expected = 2 + usize::from(accepts_note);
            assert_eq!(column.cursor.ordinal, expected);
            assert!(column.deferred.is_none());
            assert_eq!(column.rows.len(), expected);
        }
    }
}
