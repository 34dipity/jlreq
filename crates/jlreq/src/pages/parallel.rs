// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Set parallel notes in the same physical units as the body text.

use super::PageFormat;
use crate::units::{Positive26_6, block_extent, inline_extent, non_negative, raw_inline_extent};
use crate::{FontSize, LayoutError, OptionKind, ParallelNoteEdge, WritingMode};

/// A band for vertical headnotes or footnotes, or for horizontal sidenotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelNoteArea {
    pub(crate) font_size: FontSize,
    pub(crate) core: jlreq_core::ParallelNoteArea,
}

impl ParallelNoteArea {
    /// Set the edge, note font size and number of characters per line.
    ///
    /// The default line gap is half a note cell rounded up to the next 26.6 unit.
    /// The space between the area and the main text defaults to two body ems.
    ///
    /// # Errors
    ///
    /// The count must be positive and the measure must fit.
    pub fn try_new(
        edge: ParallelNoteEdge,
        font_size: FontSize,
        characters: i32,
    ) -> Result<Self, LayoutError> {
        Ok(Self {
            font_size,
            core: jlreq_core::ParallelNoteArea::new(edge, font_size.0.raw(), characters)?,
        })
    }

    /// Restore an area that a page grid holds, whose cells are positive.
    fn from_core(core: jlreq_core::ParallelNoteArea) -> Option<Self> {
        let font_size = FontSize(Positive26_6::from_raw(core.cell())?);
        Some(Self { font_size, core })
    }

    /// Set the line gap and the optional gap between notes.
    ///
    /// # Errors
    ///
    /// Both gaps must be finite, nonnegative and representable.
    pub fn with_gaps(self, line: f32, between: Option<f32>) -> Result<Self, LayoutError> {
        let gap = |n| non_negative(n, OptionKind::LineGap).map(block_extent);
        Ok(Self {
            core: self
                .core
                .with_gaps(gap(line)?, between.map(gap).transpose()?)?,
            ..self
        })
    }

    /// Set the distance between parallel notes and the main text.
    ///
    /// # Errors
    ///
    /// The distance must be finite, nonnegative and representable.
    pub fn with_clearance(self, distance: f32) -> Result<Self, LayoutError> {
        let units = non_negative(distance, OptionKind::ColumnGap)?;
        Ok(Self {
            core: self.core.with_clearance(inline_extent(units))?,
            ..self
        })
    }

    /// Allow notes to move to the facing page in vertical writing.
    ///
    /// # Errors
    ///
    /// Horizontal notes can move only within a page.
    pub fn by_spread(self) -> Result<Self, LayoutError> {
        Ok(Self {
            core: self.core.by_spread()?,
            ..self
        })
    }

    /// The edge that holds the notes.
    #[must_use]
    pub const fn edge(self) -> ParallelNoteEdge {
        self.core.edge()
    }

    /// Font size of one note cell.
    #[must_use]
    pub const fn font_size(self) -> FontSize {
        self.font_size
    }

    /// Whole note cells per line.
    #[must_use]
    pub const fn characters_per_line(self) -> i32 {
        raw_inline_extent(self.core.line_extent()).div_euclid(self.core.cell())
    }

    /// Writing mode required by the chosen edge.
    #[must_use]
    pub const fn writing_mode(self) -> WritingMode {
        self.core.writing_mode()
    }
}

impl PageFormat {
    /// Reserve space for parallel notes without reducing the body measure.
    ///
    /// # Errors
    ///
    /// The note cell must be smaller than the body cell and the resulting page must fit.
    pub fn with_parallel_area(mut self, area: ParallelNoteArea) -> Result<Self, LayoutError> {
        self.grid = self.grid.with_parallel_area(area.core)?;
        self.checked()
    }

    /// The reserved parallel note area, if present.
    #[must_use]
    pub fn parallel_area(self) -> Option<ParallelNoteArea> {
        self.grid
            .parallel_area()
            .and_then(ParallelNoteArea::from_core)
    }
}
