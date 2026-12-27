// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finite variations in the available line measure of a repeating page grid.

use super::{
    BREAK_PENALTY, BlockHeading, FootnotePlacement, PageCursor, PageGrid, PagePosition,
    SpanningHeading, slack_demerits,
};
use crate::axis::{BlockExtent, ExactBlockExtent, InlineExtent, block_extent};
use crate::layout::Layout;
use crate::limits::ComposeError;
use crate::model::{InputError, InputErrorCode, WritingMode};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::Range;

mod endnote;
pub use endnote::Endnote;
mod footnotes;
mod inline_heading;
pub use inline_heading::InlineHeading;
mod relative;
mod spanning;
pub(crate) use spanning::{BodyFold, SpanColumns};
mod tables;
mod wrapping;
pub(crate) use footnotes::NoteRow;

pub use wrapping::{IllustrationSide, WrappedIllustration};
pub(crate) use wrapping::{LineSpace, Reservation};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Band {
    ordinal: usize,
    slots: Range<i32>,
    measure: InlineExtent,
}

struct ColumnMeasure<B> {
    grid: PageGrid,
    bands: B,
}

impl<'a, B: IntoIterator<Item = &'a Band> + Copy> ColumnMeasure<B> {
    fn fit(&self, at: PageSlot, depth: BlockExtent) -> Option<(PageSlot, InlineExtent)> {
        let count = depth.covering_cells(block_extent(self.grid.em()), self.grid.line_gap())?;
        let used = at.used.checked_add(count)?;
        if used > self.grid.lines_per_column() {
            return None;
        }
        let mut measure = self.grid.line_extent();
        for band in self.bands {
            if band.ordinal == at.ordinal && band.slots.start < used && at.used < band.slots.end {
                measure = measure.min(band.measure);
            }
        }
        Some((PageSlot { used, ..at }, measure))
    }
}

/// A grid with local changes to the available line measure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePlan {
    grid: PageGrid,
    bands: Vec<Band>,
    notes: Vec<footnotes::Note>,
    relative: Vec<relative::Relative>,
    tables: Vec<tables::Table>,
    endnotes: BTreeMap<usize, Endnote>,
    headings: BTreeMap<usize, BlockHeading>,
    spans: BTreeMap<usize, SpanningHeading>,
    inline_headings: BTreeMap<usize, InlineHeading>,
    illustrations: Vec<((usize, usize), usize, WrappedIllustration)>,
    orphan: u16,
    widow: u16,
    keep_blanks: bool,
}

/// A placed item and the index that identifies its registration in the page plan.
///
/// Every fragment of a table and every line of a note retains the same registration index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Registered<T> {
    /// Zero-based index in the registration order of the page plan.
    pub index: usize,
    /// The placed item.
    pub item: T,
}

/// The physical position of an illustration and the rule for placing it near a reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RelativeIllustration {
    /// The origin of the illustration on its page.
    pub position: PagePosition,
    /// The placement rule for the illustration.
    pub rule: super::IllustrationPosition,
}

/// A paragraph and the physical location and measure used for each line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLayout {
    pub(crate) layout: Layout,
    pub(crate) max_reserved: BlockExtent,
    pub(crate) first: Option<(WritingMode, PageSlot)>,
    pub(crate) tables: Vec<Registered<super::TableFragment>>,
    pub(crate) footnotes: Vec<Registered<FootnotePlacement>>,
    pub(crate) sidenotes: Vec<Registered<FootnotePlacement>>,
    pub(crate) positions: Vec<PagePosition>,
    pub(crate) measures: Vec<InlineExtent>,
    pub(crate) illustrations: Vec<Registered<PagePosition>>,
    pub(crate) relative: Vec<Registered<RelativeIllustration>>,
}

impl PageLayout {
    /// Logical paragraph coordinates and original source ranges.
    #[must_use]
    pub const fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Positions of line cells in logical reading order.
    #[must_use]
    pub fn positions(&self) -> &[PagePosition] {
        &self.positions
    }

    /// Actual available inline extent of each line, before alignment.
    #[must_use]
    pub fn measures(&self) -> &[InlineExtent] {
        &self.measures
    }

    /// Table registration indices and fragments in reading order.
    #[must_use]
    pub fn tables(&self) -> &[Registered<super::TableFragment>] {
        &self.tables
    }

    /// Sidenote indices and lines for this paragraph in reference order.
    #[must_use]
    pub fn sidenotes(&self) -> &[Registered<FootnotePlacement>] {
        &self.sidenotes
    }

    /// Footnote registration indices and placed note lines released by this paragraph.
    /// Both the registration index and the line index within the note start at zero.
    #[must_use]
    pub fn footnotes(&self) -> &[Registered<FootnotePlacement>] {
        &self.footnotes
    }

    /// Relative illustrations released by this paragraph, including displaced references.
    ///
    /// Each entry gives the zero-based registration index, the position, and the placement rule.
    #[must_use]
    pub fn relative_illustrations(&self) -> &[Registered<RelativeIllustration>] {
        &self.relative
    }

    /// Illustration indices in placement order, paired with their physical origins.
    /// Indices follow registration order and start at zero.
    #[must_use]
    pub fn illustrations(&self) -> &[Registered<PagePosition>] {
        &self.illustrations
    }
}

/// A page search that could not produce a complete paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageError {
    /// An illustration must refer to the start of a source cluster.
    InvalidIllustrationAnchor,
    /// A footnote needs a reference to a body cluster.
    InvalidFootnoteAnchor,
    /// A table needs a reference to a body cluster.
    InvalidTableAnchor,
    /// A table has invalid dimensions or cannot start in an empty column.
    TableDoesNotFit,
    /// A measured label has no valid position on its page.
    LabelDoesNotFit,
    /// A resource or composition failure.
    Composition(ComposeError),
    /// No admissible sequence fits the measured text into the available columns.
    NoPlacement,
}

impl From<ComposeError> for PageError {
    fn from(error: ComposeError) -> Self {
        Self::Composition(error)
    }
}

impl PageError {
    /// Explain which placement or composition requirement failed.
    #[must_use]
    pub const fn message(&self) -> &'static str {
        match self {
            Self::InvalidIllustrationAnchor => "illustration anchor is not a cluster start",
            Self::InvalidFootnoteAnchor => "a footnote requires a body cluster start",
            Self::InvalidTableAnchor => "a table requires a body cluster start",
            Self::TableDoesNotFit => "a table cannot fit its column",
            Self::LabelDoesNotFit => "a label cannot fit its page margin",
            Self::Composition(error) => error.message(),
            Self::NoPlacement => "no complete placement fits the page grid",
        }
    }

    /// The stable reason for rejecting the layout.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidIllustrationAnchor => "input.invalid-illustration-anchor",
            Self::InvalidTableAnchor => "input.invalid-table-anchor",
            Self::TableDoesNotFit => "layout.table-does-not-fit",
            Self::LabelDoesNotFit => "layout.label-does-not-fit",
            Self::InvalidFootnoteAnchor => "input.invalid-footnote-anchor",
            Self::Composition(error) => error.code(),
            Self::NoPlacement => "layout.line-does-not-fit",
        }
    }
}

impl core::fmt::Display for PageError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if let Self::Composition(error) = self {
            error.fmt(f)
        } else {
            f.write_str(self.message())
        }
    }
}

impl core::error::Error for PageError {}

/// The first free line in an absolute column, possibly at the column boundary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PageSlot {
    pub(crate) ordinal: usize,
    pub(crate) used: i32,
}

impl PageSlot {
    pub(crate) fn next(self) -> Option<Self> {
        Some(Self {
            ordinal: self.ordinal.checked_add(1)?,
            used: 0,
        })
    }

    pub(crate) fn shifted(self, first: i32, floor: i32) -> Option<Self> {
        let offset = self.used.checked_sub(first)?;
        Some(Self {
            used: floor.checked_add(offset)?,
            ..self.next()?
        })
    }
}

impl PagePlan {
    /// Fill each column at its full measure unless a band narrows it.
    #[must_use]
    pub const fn new(grid: PageGrid) -> Self {
        Self {
            grid,
            bands: Vec::new(),
            notes: Vec::new(),
            relative: Vec::new(),
            tables: Vec::new(),
            endnotes: BTreeMap::new(),
            headings: BTreeMap::new(),
            spans: BTreeMap::new(),
            inline_headings: BTreeMap::new(),
            illustrations: Vec::new(),
            orphan: 1,
            widow: 1,
            keep_blanks: false,
        }
    }

    pub(crate) fn close_columns(&self, blocks: &mut [PageLayout]) -> Option<()> {
        if self.grid.columns() == 1_i32
            || (self.orphan, self.widow) != (1, 1)
            || !self.bands.is_empty()
            || !self.inline_headings.is_empty()
            || !self.endnotes.is_empty()
            || !self.illustrations.is_empty()
            || !self.relative.is_empty()
            || !self.notes.is_empty()
            || !self.tables.is_empty()
        {
            return Some(());
        }
        let mut start = 0;
        let mut protected = 0;
        for (&index, heading) in &self.headings {
            let spanning = self.spanning(index);
            let full = spanning.is_some_and(|s| s.columns() == self.grid.columns())
                && blocks
                    .get(index)?
                    .first
                    .is_some_and(|(_, slot)| slot.used == 0_i32);
            if full
                || matches!(
                    heading.start(),
                    super::HeadingStart::Page
                        | super::HeadingStart::Recto
                        | super::HeadingStart::Verso
                )
            {
                self.close_run(blocks.get_mut(start..index)?, protected)?;
            }
            if spanning.is_some() {
                protected = blocks.get(index)?.positions.first()?.page();
            }
            start = index.checked_add(1)?;
        }
        self.close_run(blocks.get_mut(start..)?, protected)
    }

    fn close_run(&self, blocks: &mut [PageLayout], protected: usize) -> Option<()> {
        let Some((mode, mut start)) = blocks.iter().find_map(|block| block.first) else {
            return Some(());
        };
        if blocks.iter().any(|block| {
            block.first.is_some_and(|(writing, _)| writing != mode)
                || block.max_reserved > block_extent(self.grid.em())
        }) {
            return Some(());
        }
        let Ok(columns) = usize::try_from(self.grid.columns()) else {
            return None;
        };
        let first = protected.checked_mul(columns)?;
        if start.ordinal < first {
            start = PageSlot {
                ordinal: first,
                used: 0,
            };
        }
        let count = blocks
            .iter()
            .flat_map(|block| &block.positions)
            .filter(|p| p.page() > protected)
            .try_fold(0_usize, |n, _| n.checked_add(1))?;
        let cursor = PageCursor::resume(self.grid, mode, start);
        for (index, position) in blocks
            .iter_mut()
            .flat_map(|block| &mut block.positions)
            .filter(|p| p.page() > protected)
            .enumerate()
        {
            *position = cursor
                .closing_line(index, count)?
                .with_interlinear(position.interlinear_before());
        }
        Some(())
    }

    /// Reserve a group of body slots for a zero-based paragraph ordinal.
    ///
    /// # Errors
    ///
    /// A paragraph can have only one heading reservation.
    pub fn with_heading(mut self, index: usize, heading: BlockHeading) -> Result<Self, InputError> {
        if self.endnotes.contains_key(&index)
            || self.inline_headings.contains_key(&index)
            || self.headings.insert(index, heading).is_some()
        {
            return Err(InputError::new(
                InputErrorCode::CrossingConstructs,
                None,
                "a paragraph already has a heading reservation",
            ));
        }
        Ok(self)
    }

    pub(crate) fn heading(&self, index: usize) -> Option<BlockHeading> {
        self.headings.get(&index).copied()
    }

    pub(crate) fn valid_headings(&self, nonempty: impl Fn(usize) -> bool) -> bool {
        self.headings
            .keys()
            .chain(self.endnotes.keys())
            .all(|index| nonempty(*index))
            && self
                .illustrations
                .iter()
                .all(|((block, _), _, _)| !self.headings.contains_key(block))
    }

    pub(crate) fn heading_space(
        &self,
        head: (BlockHeading, WritingMode),
        start: PageSlot,
        depths: &[BlockExtent],
    ) -> Option<(LineSpace, Vec<PagePosition>)> {
        let (heading, mode) = head;
        let mut cursor = PageCursor::resume(self.grid, mode, start);
        let positions = cursor.heading(heading, depths)?;
        let after = cursor.slot();
        let at = PageSlot {
            used: after.used.checked_sub(heading.line_span())?,
            ..after
        };
        let reservation: BlockExtent =
            block_extent(self.grid.em()).grid_span(heading.line_span(), self.grid.line_gap())?;
        let (_, measure) = self.fit(at, reservation)?;
        Some((
            LineSpace {
                at,
                after,
                measure,
                inset: InlineExtent::zero(),
                active: Vec::new(),
                released: Vec::new(),
            },
            positions,
        ))
    }

    pub(crate) const fn has_room(&self, at: PageSlot) -> bool {
        at.used < self.grid.lines_per_column()
    }

    /// Reserve a line for each empty paragraph, including an empty final paragraph.
    #[must_use]
    pub const fn with_blank_lines(mut self) -> Self {
        self.keep_blanks = true;
        self
    }

    pub(crate) const fn ends_paragraph(&self, start: usize, last: usize, empty: bool) -> bool {
        start == last || (empty && !self.keep_blanks)
    }

    /// Set the preferred number of lines before a column break.
    #[must_use]
    pub const fn with_orphan(mut self, lines: u16) -> Self {
        self.orphan = lines;
        self
    }

    /// Set the preferred number of lines after a column break.
    #[must_use]
    pub const fn with_widow(mut self, lines: u16) -> Self {
        self.widow = lines;
        self
    }

    /// Preferred number of lines before a column break.
    #[must_use]
    pub const fn orphan(&self) -> u16 {
        self.orphan
    }

    /// Preferred number of lines after a column break.
    #[must_use]
    pub const fn widow(&self) -> u16 {
        self.widow
    }

    /// Limit a half-open run of line slots in a zero-based absolute column.
    /// Overlapping bands use the smallest measure.
    ///
    /// # Errors
    ///
    /// Returns an input error for an empty or out-of-bounds band.
    pub fn with_measure(
        mut self,
        ordinal: usize,
        slots: Range<i32>,
        measure: InlineExtent,
    ) -> Result<Self, InputError> {
        if slots.is_empty()
            || slots.start < 0_i32
            || slots.end > self.grid.lines_per_column()
            || !measure.is_positive()
            || measure > self.grid.line_extent()
        {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a line band must fit its column",
            ));
        }
        self.bands.push(Band {
            ordinal,
            slots,
            measure,
        });
        Ok(self)
    }

    pub(crate) fn position(
        &self,
        slot: PageSlot,
        mode: WritingMode,
        inset: InlineExtent,
    ) -> Option<PagePosition> {
        self.grid
            .locate(mode, slot, (inset, block_extent(self.grid.em())))
    }

    fn column_measure(&self) -> ColumnMeasure<&[Band]> {
        ColumnMeasure {
            grid: self.grid,
            bands: &self.bands,
        }
    }

    pub(crate) fn fit(&self, at: PageSlot, depth: BlockExtent) -> Option<(PageSlot, InlineExtent)> {
        self.column_measure().fit(at, depth)
    }

    pub(crate) fn break_cost(
        &self,
        at: PageSlot,
        lines: usize,
        remaining: Option<BlockExtent>,
    ) -> Option<u128> {
        let occupied = self.occupied(at)?;
        let slack = slack_demerits(
            ExactBlockExtent::from_extent(self.available(at, remaining)?),
            ExactBlockExtent::from_extent(occupied),
            false,
        );
        slack.checked_add(self.orphan_cost(lines))
    }

    pub(crate) fn orphan_cost(&self, lines: usize) -> u128 {
        if lines != 0 && lines < usize::from(self.orphan) {
            BREAK_PENALTY
        } else {
            0
        }
    }

    pub(crate) fn widow_cost(count: usize) -> Option<u128> {
        let Ok(n) = u128::try_from(count) else {
            return None;
        };
        n.checked_mul(BREAK_PENALTY)
    }
}
