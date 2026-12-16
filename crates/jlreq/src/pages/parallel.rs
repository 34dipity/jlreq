// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Set parallel notes in the same physical units as the body text.

use super::PageFormat;
use crate::units::{
    block_extent, inline_extent, non_negative, positive, raw_inline_extent, to_f32,
};
use crate::{LayoutError, OptionKind, ParallelNoteEdge, WritingMode};

/// A band for vertical headnotes or footnotes, or for horizontal sidenotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelNoteArea {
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
    /// The font size and count must be positive and the measure must fit.
    pub fn try_new(
        edge: ParallelNoteEdge,
        font_size: f32,
        characters: i32,
    ) -> Result<Self, LayoutError> {
        let cell = positive(font_size, OptionKind::FontSize)?;
        Ok(Self {
            core: jlreq_core::ParallelNoteArea::new(edge, cell.raw(), characters)?,
        })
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
        })
    }

    /// The edge that holds the notes.
    #[must_use]
    pub const fn edge(self) -> ParallelNoteEdge {
        self.core.edge()
    }

    /// Font size of one note cell.
    #[must_use]
    pub fn font_size(self) -> f32 {
        to_f32(self.core.cell())
    }

    /// Whole note cells per line.
    #[must_use]
    pub const fn characters_per_line(self) -> i32 {
        raw_inline_extent(self.core.line_extent()).div_euclid(self.core.cell())
    }

    /// Writing mode required by the chosen edge.
    #[must_use]
    pub fn writing_mode(self) -> WritingMode {
        if self.core.writing_mode() == WritingMode::VerticalRl.core() {
            WritingMode::VerticalRl
        } else {
            WritingMode::HorizontalTb
        }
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
            .map(|core| ParallelNoteArea { core })
    }
}
