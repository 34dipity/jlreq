// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Physical page dimensions and their ranges in the logical line array.

use std::{num::NonZeroU16, ops::Range};

use crate::units::{
    Positive26_6, block_extent, inline_extent, non_negative, raw_block_extent, raw_inline_extent,
    to_f32,
};
use crate::{FontSize, GridCounts, LayoutError, OptionKind, Rect, WritingMode};

mod parallel;

pub use parallel::ParallelNoteArea;

#[cfg(kani)]
mod kani_laws;

/// A character grid in the physical units used for font sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageFormat {
    pub(crate) grid: jlreq_core::PageGrid,
    pub(crate) em: Positive26_6,
    pub(crate) measure: Positive26_6,
    orphan: NonZeroU16,
    widow: NonZeroU16,
}

impl PageFormat {
    /// Use a square character cell with no extra space between lines or columns.
    ///
    /// # Errors
    ///
    /// All three counts must be positive and the resulting page must fit the coordinate range.
    pub fn try_new(font_size: FontSize, counts: GridCounts) -> Result<Self, LayoutError> {
        let em = font_size.0;
        let grid = jlreq_core::PageGrid::new(em.raw(), counts)?;
        let measure = Positive26_6::from_raw(raw_inline_extent(grid.line_extent()))
            .ok_or_else(invalid_page)?;
        Self {
            grid,
            em,
            measure,
            orphan: NonZeroU16::MIN,
            widow: NonZeroU16::MIN,
        }
        .checked()
    }

    /// Size of the character that fills one cell.
    #[must_use]
    pub const fn font_size(self) -> FontSize {
        FontSize(self.em)
    }

    /// Prefer at least this many paragraph lines before a column or page break.
    #[must_use]
    pub const fn with_orphan(mut self, lines: NonZeroU16) -> Self {
        self.orphan = lines;
        self
    }

    /// Prefer at least this many paragraph lines after a column or page break.
    #[must_use]
    pub const fn with_widow(mut self, lines: NonZeroU16) -> Self {
        self.widow = lines;
        self
    }

    /// Preferred minimum number of paragraph lines before a break.
    #[must_use]
    pub const fn orphan(self) -> NonZeroU16 {
        self.orphan
    }

    /// Preferred minimum number of paragraph lines after a break.
    #[must_use]
    pub const fn widow(self) -> NonZeroU16 {
        self.widow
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

    /// Set the space between adjacent lines and keep the column gap.
    ///
    /// # Errors
    ///
    /// The gap must be finite and nonnegative, and the page must fit the coordinate range.
    pub fn with_line_gap(self, gap: f32) -> Result<Self, LayoutError> {
        self.gaps(
            block_extent(non_negative(gap, OptionKind::LineGap)?),
            self.grid.column_gap(),
        )
    }

    /// Set the space between adjacent columns and keep the line gap.
    ///
    /// # Errors
    ///
    /// The gap must be finite and nonnegative, and the page must fit the coordinate range.
    pub fn with_column_gap(self, gap: f32) -> Result<Self, LayoutError> {
        self.gaps(
            self.grid.line_gap(),
            inline_extent(non_negative(gap, OptionKind::ColumnGap)?),
        )
    }

    /// Space between adjacent lines in physical units.
    #[must_use]
    pub fn line_gap(self) -> f32 {
        to_f32(raw_block_extent(self.grid.line_gap()))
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
        let (width, height) = self.grid.dimensions(mode);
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

/// An endnote at its reading position, with a reference to an earlier body cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endnote {
    anchor: crate::Anchor,
    pub(crate) format: jlreq_core::Endnote,
}

impl Endnote {
    /// Use a first indent near two body ems and a further two note cells on later lines.
    #[must_use]
    pub const fn new(anchor: crate::Anchor) -> Self {
        Self {
            anchor,
            format: jlreq_core::Endnote::new(),
        }
    }

    /// The body cluster that refers to the note.
    #[must_use]
    pub const fn anchor(&self) -> &crate::Anchor {
        &self.anchor
    }

    /// Set the first line length in cells of the note's initial font size.
    ///
    /// # Errors
    ///
    /// The cell count must be positive.
    pub fn with_first_line_characters(mut self, count: i32) -> Result<Self, LayoutError> {
        self.format = self.format.with_first_line_characters(count)?;
        Ok(self)
    }

    /// Indent later lines by one additional note cell.
    #[must_use]
    pub const fn with_single_cell_indent(mut self) -> Self {
        self.format = self.format.with_single_cell_indent();
        self
    }

    /// Set the gap between note lines in the same units as the font size.
    ///
    /// # Errors
    ///
    /// The gap must be finite, nonnegative and fit the coordinate range.
    pub fn with_line_gap(self, gap: f32) -> Result<Self, LayoutError> {
        self.gap(block_extent(non_negative(gap, OptionKind::LineGap)?))
    }

    pub(crate) fn gap(mut self, gap: jlreq_core::BlockExtent) -> Result<Self, LayoutError> {
        self.format = self.format.with_line_gap(gap)?;
        Ok(self)
    }
}

/// A contiguous part of a note in one column.
///
/// Links index the same slice returned by [`crate::TextLayout::sidenotes`], [`crate::TextLayout::footnotes`], [`crate::TextLayout::parallel_notes`], or [`crate::TextLayout::endnotes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFragment {
    page: usize,
    column: i32,
    lines: Range<usize>,
    previous: Option<usize>,
    next: Option<usize>,
    separator: Option<Rect>,
}

impl NoteFragment {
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

    /// Rule on the first footnote or sidenote in a column.
    /// Parallel notes, endnotes and subsequent notes in the same column have no rule.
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
    pub(crate) head: Option<Box<PageLabel>>,
    pub(crate) folio: Option<Box<PageLabel>>,
    body: PageBody,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageBody {
    number: usize,
    spread: usize,
    left: bool,
    columns: Vec<PageColumn>,
    lines: Range<usize>,
}

impl Page {
    pub(crate) const fn from_body(body: PageBody) -> Self {
        Self {
            body,
            head: None,
            folio: None,
        }
    }

    /// The visible running head, if any.
    #[must_use]
    pub fn running_head(&self) -> Option<&PageLabel> {
        self.head.as_deref()
    }

    /// The visible page number, if any.
    #[must_use]
    pub fn page_number(&self) -> Option<&PageLabel> {
        self.folio.as_deref()
    }

    /// Page number in reading order, starting at one.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.body.number
    }

    /// Spread ordinal, counting the opening page as spread zero.
    #[must_use]
    pub const fn spread_index(&self) -> usize {
        self.body.spread
    }

    /// Whether the page lies to the left of the binding.
    #[must_use]
    pub const fn is_left(&self) -> bool {
        self.body.left
    }

    /// Occupied columns in reading order.
    #[must_use]
    pub fn columns(&self) -> &[PageColumn] {
        &self.body.columns
    }

    /// Indices into the document line array.
    #[must_use]
    pub fn lines(&self) -> Range<usize> {
        self.body.lines.clone()
    }
}

impl PageBody {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LabelInset {
    Automatic,
    OneEm,
    Flush,
}

/// Running head text and the character size for both page labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLabels {
    pub(crate) hidden_heads: Vec<usize>,
    pub(crate) hidden_numbers: Vec<usize>,
    pub(crate) centered_numbers: Vec<usize>,
    pub(crate) positions: (crate::LabelPosition, crate::LabelPosition),
    pub(crate) gap: Option<jlreq_core::BlockExtent>,
    pub(crate) inset: LabelInset,
    pub(crate) show_numbers: bool,
    pub(crate) narrow: bool,
    pub(crate) allow_adjacent: bool,
    pub(crate) size: Positive26_6,
    pub(crate) odd: Option<String>,
    pub(crate) even: Option<String>,
}

impl PageLabels {
    /// Print consecutive numbers beginning at one.
    #[must_use]
    pub const fn new(font_size: FontSize) -> Self {
        Self {
            size: font_size.0,
            odd: None,
            even: None,
            positions: (
                crate::LabelPosition::TopOuter,
                crate::LabelPosition::BottomOuter,
            ),
            gap: None,
            inset: LabelInset::Automatic,
            show_numbers: true,
            hidden_heads: Vec::new(),
            hidden_numbers: Vec::new(),
            centered_numbers: Vec::new(),
            narrow: false,
            allow_adjacent: false,
        }
    }

    fn selected_pages(pages: &[usize]) -> Result<Vec<usize>, LayoutError> {
        let mut leaves = pages.to_vec();
        leaves.sort_unstable();
        if leaves.first() == Some(&0) || !leaves.is_sorted_by(|a, b| a < b) {
            return Err(LayoutError::invalid_document(
                "document.invalid-page-labels",
                None,
                "use each positive page number once per list",
            ));
        }
        Ok(leaves)
    }

    /// Omit the running head on the listed physical pages.
    ///
    /// Count blank pages from page one.
    /// Replace the current list.
    ///
    /// # Errors
    ///
    /// A zero or repeated page number is invalid.
    pub fn omit_running_heads_on(mut self, pages: &[usize]) -> Result<Self, LayoutError> {
        self.hidden_heads = Self::selected_pages(pages)?;
        Ok(self)
    }

    /// Hide selected page numbers and keep the count.
    ///
    /// Count blank pages from page one.
    /// Replace the current list.
    ///
    /// # Errors
    ///
    /// A zero or repeated page number is invalid.
    pub fn omit_page_numbers_on(mut self, pages: &[usize]) -> Result<Self, LayoutError> {
        self.hidden_numbers = Self::selected_pages(pages)?;
        Ok(self)
    }

    /// Move selected numbers to the bottom center before checking for adjacent figures.
    ///
    /// Count blank pages from page one.
    /// Replace the current list.
    /// Hidden numbers stay hidden.
    ///
    /// # Errors
    ///
    /// A zero or repeated page number is invalid.
    pub fn with_bottom_center_numbers_on(mut self, pages: &[usize]) -> Result<Self, LayoutError> {
        self.centered_numbers = Self::selected_pages(pages)?;
        Ok(self)
    }

    pub(crate) fn number_position(&self, page: usize) -> crate::LabelPosition {
        if self.centered_numbers.binary_search(&page).is_ok() {
            crate::LabelPosition::BottomCenter
        } else {
            self.positions.1
        }
    }

    pub(crate) fn prints_number(&self, page: usize) -> bool {
        self.show_numbers && self.hidden_numbers.binary_search(&page).is_err()
    }

    /// Keep a number beside an illustration or table unless their boxes overlap.
    #[must_use]
    pub const fn allow_adjacent_numbers(mut self) -> Self {
        self.allow_adjacent = true;
        self
    }

    /// Select the edges for the head and the page number.
    #[must_use]
    pub const fn with_positions(
        mut self,
        head: crate::LabelPosition,
        number: crate::LabelPosition,
    ) -> Self {
        self.positions = (head, number);
        self
    }

    /// Use one and a half head ems between two labels in the same corner.
    #[must_use]
    pub const fn with_narrow_pair(mut self) -> Self {
        self.narrow = true;
        self
    }

    /// Inset horizontal labels by a body em or align them with the outer edge.
    #[must_use]
    pub const fn with_inset(mut self, inset: bool) -> Self {
        self.inset = if inset {
            LabelInset::OneEm
        } else {
            LabelInset::Flush
        };
        self
    }

    /// Set the gap from the nearest edge of the basic grid.
    ///
    /// # Errors
    ///
    /// The gap must be a finite nonnegative length.
    pub fn with_gap(mut self, gap: f32) -> Result<Self, LayoutError> {
        self.gap = Some(block_extent(non_negative(gap, OptionKind::LabelGap)?));
        Ok(self)
    }

    /// Hide or show numbers without changing page order or parity.
    #[must_use]
    pub const fn with_page_numbers(mut self, show: bool) -> Self {
        self.show_numbers = show;
        self
    }

    pub(crate) const fn measured(
        &self,
        position: crate::LabelPosition,
        head: Option<jlreq_core::Size>,
        number: Option<jlreq_core::Size>,
    ) -> jlreq_core::PageLabels {
        let mut labels =
            jlreq_core::PageLabels::new(head, number).with_positions(self.positions.0, position);
        labels = match self.inset {
            LabelInset::Automatic => labels,
            LabelInset::Flush => labels.with_inset(false),
            LabelInset::OneEm => labels.with_inset(true),
        };
        if let Some(gap) = self.gap {
            labels = labels.with_gap(gap);
        }
        if self.narrow {
            labels = labels.with_narrow_pair();
        }
        if self.allow_adjacent {
            labels = labels.allow_adjacent_numbers();
        }
        labels
    }

    /// Use a single running head when the even title is absent.
    ///
    /// # Errors
    ///
    /// Every title must be a single nonempty paragraph.
    pub fn with_running_heads(
        mut self,
        odd: &str,
        even: Option<&str>,
    ) -> Result<Self, LayoutError> {
        for text in [Some(odd), even].into_iter().flatten() {
            if text.is_empty() || crate::document::paragraph_ranges(text).nth(1).is_some() {
                return Err(label_error());
            }
        }
        self.odd = Some(odd.to_owned());
        self.even = even.map(str::to_owned);
        Ok(self)
    }

    /// Text intended for a numbered page before the blank page rule applies.
    #[must_use]
    pub fn running_head(&self, page: usize) -> Option<&str> {
        if self.hidden_heads.binary_search(&page).is_ok() {
            None
        } else if page.is_multiple_of(2) {
            self.even.as_deref()
        } else {
            self.odd.as_deref()
        }
    }

    /// Character size of both labels.
    #[must_use]
    pub const fn font_size(&self) -> FontSize {
        FontSize(self.size)
    }
}

pub(crate) const fn label_error() -> LayoutError {
    LayoutError::invalid_document(
        jlreq_core::PageError::LabelDoesNotFit.code(),
        None,
        "a page label must fit on one nonempty line",
    )
}

/// A line in page coordinates with byte offsets into the label text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLabel {
    pub(crate) text: String,
    pub(crate) line: crate::TextLine,
    pub(crate) diagnostics: Vec<crate::Diagnostic>,
}

impl PageLabel {
    /// Text for the byte ranges in the drawing instructions and diagnostics.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Positioned characters in the same coordinate system as the body.
    #[must_use]
    pub const fn line(&self) -> &crate::TextLine {
        &self.line
    }

    /// Diagnostics local to the label.
    #[must_use]
    pub fn diagnostics(&self) -> &[crate::Diagnostic] {
        &self.diagnostics
    }
}
