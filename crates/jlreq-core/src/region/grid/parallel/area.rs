// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reserve whole note cells and the space between the notes and the body.
//!
//! [JLReq §4.2.7](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_headnote_footnote_and_sidenote) recommends fifteen to twenty characters per line.

use crate::axis::{BlockExtent, InlineExtent};
use crate::model::{InputError, InputErrorCode, Size, WritingMode};

mod placement;

#[cfg(kani)]
mod kani_laws;

const fn invalid_area() -> InputError {
    InputError::new(
        InputErrorCode::InvalidSize,
        None,
        "parallel notes need positive cells and counts, nonnegative gaps and a compatible edge",
    )
}

/// Edge of the text area occupied by parallel notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParallelNoteEdge {
    /// Above the vertical text.
    Head,
    /// Below the vertical text.
    Foot,
    /// To the right of the horizontal text on both pages.
    Right,
    /// Beside the horizontal text, away from the binding.
    ForeEdge,
}

impl ParallelNoteEdge {
    /// Stable name in a measured document or replay record.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Foot => "foot",
            Self::Right => "right",
            Self::ForeEdge => "fore-edge",
        }
    }
}

/// A band of parallel notes sharing the block extent of the main text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParallelNoteArea {
    edge: ParallelNoteEdge,
    cell: i32,
    line_extent: InlineExtent,
    line_gap: BlockExtent,
    note_gap: BlockExtent,
    clearance: Option<InlineExtent>,
    spread: bool,
}

impl ParallelNoteArea {
    /// Set a whole number of square note cells per line.
    ///
    /// The line gap defaults to half a note cell rounded up to a whole unit.
    /// The gap between notes defaults to the line gap.
    ///
    /// # Errors
    ///
    /// Returns an input error for a nonpositive cell or count or an unrepresentable measure.
    pub fn new(edge: ParallelNoteEdge, cell: i32, characters: i32) -> Result<Self, InputError> {
        let size = Size::square(cell)?;
        let line_extent = size
            .inline()
            .grid_span(characters, InlineExtent::zero())
            .ok_or_else(invalid_area)?;
        let line_gap = size.block().half_rounded_up();
        Ok(Self {
            edge,
            cell,
            line_extent,
            line_gap,
            note_gap: line_gap,
            clearance: None,
            spread: false,
        })
    }

    /// Replace the line gap and optionally the space between consecutive notes.
    ///
    /// # Errors
    ///
    /// Returns an input error for a negative gap.
    pub fn with_gaps(
        self,
        line_gap: BlockExtent,
        note_gap: Option<BlockExtent>,
    ) -> Result<Self, InputError> {
        let note_gap = note_gap.unwrap_or(line_gap);
        if line_gap.is_negative() || note_gap.is_negative() {
            return Err(invalid_area());
        }
        Ok(Self {
            line_gap,
            note_gap,
            ..self
        })
    }

    /// Replace the default clearance of two body ems.
    ///
    /// # Errors
    ///
    /// Returns an input error for a negative distance.
    pub const fn with_clearance(mut self, clearance: InlineExtent) -> Result<Self, InputError> {
        if clearance.is_negative() {
            return Err(invalid_area());
        }
        self.clearance = Some(clearance);
        Ok(self)
    }

    /// Allow vertical notes to move to the facing page.
    ///
    /// # Errors
    ///
    /// Returns an input error for horizontal notes.
    pub const fn by_spread(mut self) -> Result<Self, InputError> {
        if !self.vertical() {
            return Err(invalid_area());
        }
        self.spread = true;
        Ok(self)
    }

    /// The side of the body reserved for the notes.
    #[must_use]
    pub const fn edge(self) -> ParallelNoteEdge {
        self.edge
    }

    /// Body and note writing mode for the requested edge.
    #[must_use]
    pub const fn writing_mode(self) -> WritingMode {
        if self.vertical() {
            WritingMode::VerticalRl
        } else {
            WritingMode::HorizontalTb
        }
    }

    const fn vertical(self) -> bool {
        matches!(self.edge, ParallelNoteEdge::Head | ParallelNoteEdge::Foot)
    }

    /// Whether notes may move between the pages of a spread.
    #[must_use]
    pub const fn uses_spread(self) -> bool {
        self.spread
    }

    /// Side of a square note cell.
    #[must_use]
    pub const fn cell(self) -> i32 {
        self.cell
    }

    /// Measure for the note lines.
    #[must_use]
    pub const fn line_extent(self) -> InlineExtent {
        self.line_extent
    }

    /// Space between adjacent lines in one note.
    #[must_use]
    pub const fn line_gap(self) -> BlockExtent {
        self.line_gap
    }

    /// Space between notes on the same page.
    #[must_use]
    pub const fn note_gap(self) -> BlockExtent {
        self.note_gap
    }

    /// Explicit clearance from the main text, or `None` for two body ems.
    #[must_use]
    pub const fn clearance(self) -> Option<InlineExtent> {
        self.clearance
    }

    /// Combined measure and clearance for notes smaller than the body cell.
    ///
    /// Returns `None` for incompatible cell sizes or an unrepresentable total.
    #[must_use]
    pub fn reservation(self, body: i32) -> Option<InlineExtent> {
        if self.cell >= body {
            return None;
        }
        let gap = match self.clearance {
            Some(gap) => gap,
            None => {
                let body = crate::axis::inline_extent(body);
                body.checked_add(body)?
            },
        };
        self.line_extent.checked_add(gap)
    }
}
