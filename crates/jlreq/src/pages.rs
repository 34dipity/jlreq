// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Physical page dimensions and their ranges in the logical line array.

use std::{num::NonZeroU16, ops::Range};

use crate::units::{
    Positive26_6, block_extent, inline_extent, non_negative, positive, raw_block_extent,
    raw_inline_extent, to_f32,
};
use crate::{LayoutError, OptionKind, Rect, WritingMode};

#[cfg(kani)]
mod kani_laws;

/// A character grid in the physical units used for font sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageFormat {
    pub(crate) grid: jlreq_core::PageGrid,
    pub(crate) em: Positive26_6,
    pub(crate) measure: Positive26_6,
    minima: (NonZeroU16, NonZeroU16),
}

impl PageFormat {
    /// Use a square character cell with no extra space between lines or columns.
    ///
    /// # Errors
    ///
    /// All four inputs must be positive and the resulting page must fit the coordinate range.
    pub fn try_new(
        em: f32,
        characters: i32,
        lines: i32,
        columns: i32,
    ) -> Result<Self, LayoutError> {
        Self::from_cell(
            positive(em, OptionKind::FontSize)?,
            characters,
            lines,
            columns,
        )
    }

    pub(crate) fn from_cell(
        em: Positive26_6,
        characters: i32,
        lines: i32,
        columns: i32,
    ) -> Result<Self, LayoutError> {
        let grid = jlreq_core::PageGrid::new(em.raw(), characters, lines, columns)?;
        let measure = Positive26_6::from_raw(raw_inline_extent(grid.line_extent()))
            .ok_or_else(invalid_page)?;
        Self {
            grid,
            em,
            measure,
            minima: (NonZeroU16::MIN, NonZeroU16::MIN),
        }
        .checked()
    }

    /// Prefer at least the given number of paragraph lines before and after each column or page break.
    #[must_use]
    pub const fn with_line_minima(mut self, orphan: NonZeroU16, widow: NonZeroU16) -> Self {
        self.minima = (orphan, widow);
        self
    }

    /// The preferred numbers of lines before and after each break, in that order.
    #[must_use]
    pub const fn line_minima(self) -> (NonZeroU16, NonZeroU16) {
        self.minima
    }

    const fn checked(self) -> Result<Self, LayoutError> {
        let size = self.grid.size();
        if raw_inline_extent(size.inline()) > crate::units::MAX_UNITS_26_6
            || raw_block_extent(size.block()) > crate::units::MAX_UNITS_26_6
        {
            Err(invalid_page())
        } else {
            Ok(self)
        }
    }

    /// Set the space between adjacent lines and between adjacent columns.
    ///
    /// # Errors
    ///
    /// Gaps must be finite and nonnegative, and the resulting dimensions must fit the coordinate range.
    pub fn with_gaps(self, line_gap: f32, column_gap: f32) -> Result<Self, LayoutError> {
        self.gaps(
            block_extent(non_negative(line_gap, OptionKind::LineGap)?),
            inline_extent(non_negative(column_gap, OptionKind::ColumnGap)?),
        )
    }

    pub(crate) fn gaps(
        mut self,
        line: jlreq_core::BlockExtent,
        column: jlreq_core::InlineExtent,
    ) -> Result<Self, LayoutError> {
        self.grid = self.grid.with_gaps(line, column)?;
        self.checked()
    }

    /// Physical bounds of the type area with its top left corner at the origin.
    #[must_use]
    pub const fn bounds(self, mode: WritingMode) -> Rect {
        let (width, height) = self.grid.dimensions(mode.core());
        Rect::from_fixed(0, 0, width, height)
    }

    /// Number of full character cells on a line.
    #[must_use]
    pub const fn characters_per_line(self) -> i32 {
        self.grid.characters_per_line()
    }

    /// Number of lines on the basic grid in one column.
    #[must_use]
    pub const fn lines_per_column(self) -> i32 {
        self.grid.lines_per_column()
    }

    /// Number of columns available on each page.
    #[must_use]
    pub const fn columns(self) -> i32 {
        self.grid.columns()
    }

    /// Space between adjacent columns in physical units.
    #[must_use]
    pub fn column_gap(self) -> f32 {
        to_f32(raw_inline_extent(self.grid.column_gap()))
    }
}

/// A contiguous part of a footnote in one column.
/// Links are indices in [`crate::TextLayout::footnotes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootnoteFragment {
    page: usize,
    column: i32,
    lines: Range<usize>,
    previous: Option<usize>,
    next: Option<usize>,
    separator: Option<Rect>,
}

impl FootnoteFragment {
    /// One-based page number.
    #[must_use]
    pub const fn page(&self) -> usize {
        self.page
    }

    /// Zero-based column in reading order.
    #[must_use]
    pub const fn column(&self) -> i32 {
        self.column
    }

    /// Range in [`crate::TextLayout::lines`].
    #[must_use]
    pub fn lines(&self) -> Range<usize> {
        self.lines.clone()
    }

    /// Previous fragment of the same note.
    #[must_use]
    pub const fn previous(&self) -> Option<usize> {
        self.previous
    }

    /// Following fragment of the same note.
    #[must_use]
    pub const fn next(&self) -> Option<usize> {
        self.next
    }

    /// Rule rectangle on the first fragment in the column.
    #[must_use]
    pub const fn separator(&self) -> Option<Rect> {
        self.separator
    }

    pub(crate) fn record(
        fragments: &mut Vec<Self>,
        previous: &mut Option<usize>,
        placement: (jlreq_core::PagePosition, Option<Rect>),
        line: usize,
    ) -> Result<(), LayoutError> {
        let (at, separator) = placement;
        let end = line.checked_add(1).ok_or_else(invalid_page)?;
        let next = fragments.len();
        if let Some(prior) = *previous {
            let fragment = fragments.get_mut(prior).ok_or_else(invalid_page)?;
            if fragment.page == at.page() && fragment.column == at.column() {
                if fragment.lines.end != line || separator.is_some() {
                    return Err(invalid_page());
                }
                fragment.lines.end = end;
                return Ok(());
            }
            fragment.next = Some(next);
        }
        fragments.push(Self {
            page: at.page(),
            column: at.column(),
            lines: line..end,
            previous: *previous,
            next: None,
            separator,
        });
        *previous = Some(next);
        Ok(())
    }
}

/// A view of the pages facing each other in one spread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spread<'a> {
    pub(crate) index: usize,
    pub(crate) pages: &'a [Page],
}

impl<'a> Spread<'a> {
    /// The opening spread has index zero.
    #[must_use]
    pub const fn index(self) -> usize {
        self.index
    }

    /// Pages in reading order.
    #[must_use]
    pub const fn pages(self) -> &'a [Page] {
        self.pages
    }

    /// Page to the left of the binding, if present.
    #[must_use]
    pub fn left(self) -> Option<&'a Page> {
        self.pages.iter().find(|page| page.is_left())
    }

    /// Page to the right of the binding, if present.
    #[must_use]
    pub fn right(self) -> Option<&'a Page> {
        self.pages.iter().find(|page| !page.is_left())
    }
}

const fn invalid_page() -> LayoutError {
    LayoutError::invalid_option(
        OptionKind::PageFormat,
        "the type area exceeds the physical coordinate range",
    )
}

/// A column of lines in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageColumn {
    index: i32,
    lines: Range<usize>,
}

impl PageColumn {
    /// The column ordinal within its page, starting at zero.
    #[must_use]
    pub const fn index(&self) -> i32 {
        self.index
    }

    /// Indices into the document line array.
    #[must_use]
    pub fn lines(&self) -> Range<usize> {
        self.lines.clone()
    }
}

/// A physical page and its occupied columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    number: usize,
    spread: usize,
    left: bool,
    columns: Vec<PageColumn>,
    lines: Range<usize>,
}

impl Page {
    /// Page number in reading order, starting at one.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.number
    }

    /// Spread ordinal, counting the opening page as spread zero.
    #[must_use]
    pub const fn spread_index(&self) -> usize {
        self.spread
    }

    /// Whether the page lies to the left of the binding.
    #[must_use]
    pub const fn is_left(&self) -> bool {
        self.left
    }

    /// Occupied columns in reading order.
    #[must_use]
    pub fn columns(&self) -> &[PageColumn] {
        &self.columns
    }

    /// Indices into the document line array.
    #[must_use]
    pub fn lines(&self) -> Range<usize> {
        self.lines.clone()
    }

    pub(crate) fn record(
        pages: &mut Vec<Self>,
        at: jlreq_core::PagePosition,
        index: usize,
    ) -> Result<(), LayoutError> {
        let end = index.checked_add(1).ok_or_else(invalid_page)?;
        Self::include(pages, at, index..end)
    }

    pub(crate) fn include(
        pages: &mut Vec<Self>,
        at: jlreq_core::PagePosition,
        lines: Range<usize>,
    ) -> Result<(), LayoutError> {
        let Range { start: index, end } = lines;
        for index_before in pages.len()..at.page() {
            let number = index_before.checked_add(1).ok_or_else(invalid_page)?;
            pages.push(Self {
                number,
                spread: number.div_euclid(2),
                left: at.is_left() == (number % 2 == at.page() % 2),
                columns: Vec::new(),
                lines: index..index,
            });
        }
        let page = pages.last_mut().ok_or_else(invalid_page)?;
        page.lines.end = end;
        if let Some(col) = page.columns.last_mut().filter(|c| c.index == at.column()) {
            col.lines.end = end;
        } else {
            page.columns.push(PageColumn {
                index: at.column(),
                lines: index..end,
            });
        }
        Ok(())
    }
}
