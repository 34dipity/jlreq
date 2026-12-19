// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Headings that share space with body lines in JLReq §§4.1.9 and 4.1.10.

use super::{LineSpace, PageCursor, PagePlan, PagePosition, PageSlot, Reservation};
use crate::axis::{BlockExtent, InlineExtent, InlineOffset, block_extent, inline_extent};
use crate::model::{InputError, InputErrorCode, ShapedText, WritingMode};
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

#[cfg(kani)]
mod kani_laws;

/// A heading set at the inline start of the following paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineHeading {
    cut: bool,
    compact: bool,
    spacing: Option<(InlineExtent, BlockExtent)>,
    gap: Option<InlineExtent>,
}

impl InlineHeading {
    /// Set the heading on the first body line with a gap of one body em.
    #[must_use]
    pub const fn run_in() -> Self {
        Self {
            cut: false,
            compact: false,
            spacing: None,
            gap: None,
        }
    }

    /// Center one, two or three heading lines across the first two or three body lines.
    #[must_use]
    pub const fn cut_in() -> Self {
        Self {
            cut: true,
            compact: false,
            spacing: None,
            gap: None,
        }
    }

    /// Whether the heading spans the starts of multiple body lines.
    #[must_use]
    pub const fn is_cut_in(self) -> bool {
        self.cut
    }

    /// Allow a two-line cut-in heading to stay in two remaining slots at the column foot.
    ///
    /// # Errors
    /// Returns an input error for a run-in heading.
    pub const fn with_compact_foot(mut self) -> Result<Self, InputError> {
        if !self.cut {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "only a cut-in heading can occupy multiple slots",
            ));
        }
        self.compact = true;
        Ok(self)
    }

    /// Whether the two remaining slots may hold a two-line cut-in heading.
    #[must_use]
    pub const fn uses_compact_foot(self) -> bool {
        self.compact
    }

    /// Override the indent and line gap of a cut-in heading.
    ///
    /// # Errors
    /// Returns an input error for a run-in heading or a negative distance.
    pub const fn with_cut_in_spacing(
        mut self,
        indent: InlineExtent,
        line_gap: BlockExtent,
    ) -> Result<Self, InputError> {
        if !self.cut || indent.is_negative() || line_gap.is_negative() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "a cut-in heading needs a nonnegative indent and line gap",
            ));
        }
        self.spacing = Some((indent, line_gap));
        Ok(self)
    }

    /// Return the explicit cut-in indent and line gap.
    #[must_use]
    pub const fn cut_in_spacing(self) -> Option<(InlineExtent, BlockExtent)> {
        self.spacing
    }

    const fn slots(self, rows: usize, remaining: i32) -> i32 {
        if !self.cut {
            1_i32
        } else if rows == 1 || (self.compact && rows == 2 && remaining == 2_i32) {
            2_i32
        } else {
            3_i32
        }
    }

    const fn row_count(self, count: usize) -> usize {
        match count {
            _ if !self.cut => 1,
            ..=6 => 1,
            7..=20 => 2,
            _ => 3,
        }
    }

    pub(crate) fn shape(self, text: &ShapedText, range: Range<usize>) -> Option<InlineShape> {
        let count = text.clusters().len();
        let rows = self.row_count(count);
        let per_row = count.div_ceil(rows);
        if range.end != range.start.checked_add(per_row)?.min(count) || range.is_empty() {
            return None;
        }
        Some(InlineShape {
            heading: self,
            rows,
            cell: text.size().block(),
        })
    }

    pub(crate) fn metrics(
        start: InlineOffset,
        extent: InlineExtent,
        reserved: BlockExtent,
    ) -> Option<(InlineExtent, BlockExtent)> {
        let advance = InlineOffset::zero().extent_to(start).checked_add(extent)?;
        Some((advance, reserved))
    }

    /// Override the gap between the heading and the body.
    ///
    /// # Errors
    /// Returns an input error for a negative gap.
    pub const fn with_gap(mut self, gap: InlineExtent) -> Result<Self, InputError> {
        if gap.is_negative() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "an inline heading needs a nonnegative gap",
            ));
        }
        self.gap = Some(gap);
        Ok(self)
    }

    /// Return the explicit gap, or `None` for one body em.
    #[must_use]
    pub const fn gap(self) -> Option<InlineExtent> {
        self.gap
    }

    fn prefix(
        self,
        em: InlineExtent,
        advance: InlineExtent,
        measure: InlineExtent,
    ) -> Option<InlineExtent> {
        let prefix = advance.checked_add(self.gap.unwrap_or(em))?;
        (prefix < measure).then_some(prefix)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct InlineShape {
    heading: InlineHeading,
    rows: usize,
    cell: BlockExtent,
}

impl InlineShape {
    fn clearance(
        self,
        em: InlineExtent,
        advance: InlineExtent,
        measure: InlineExtent,
    ) -> Option<(InlineExtent, InlineExtent, BlockExtent)> {
        let heading = self.heading;
        if !heading.cut {
            return Some((
                heading.prefix(em, advance, measure)?,
                InlineExtent::zero(),
                BlockExtent::zero(),
            ));
        }
        let (indent, gap) = heading.spacing.unwrap_or_else(|| {
            (
                em.half_rounded_up(),
                self.cell.half_rounded_up().half_rounded_up(),
            )
        });
        let start = indent.checked_add(advance)?;
        let required = heading.prefix(em, start, measure)?;
        let cells = required.covering_cells(em, InlineExtent::zero())?;
        let occupied = em.grid_span(cells, InlineExtent::zero())?;
        (occupied < measure).then_some((occupied, indent, gap))
    }
}

impl PagePlan {
    /// Pair a heading paragraph with the next nonempty body at the adjacent index.
    ///
    /// # Errors
    /// Returns an input error if the paragraph already carries a heading.
    pub fn with_inline_heading(
        mut self,
        index: usize,
        heading: InlineHeading,
    ) -> Result<Self, InputError> {
        if self.endnotes.contains_key(&index)
            || self.headings.contains_key(&index)
            || self.inline_headings.insert(index, heading).is_some()
        {
            return Err(InputError::new(
                InputErrorCode::CrossingConstructs,
                None,
                "a paragraph already has a heading reservation",
            ));
        }
        Ok(self)
    }

    pub(crate) fn inline_heading(&self, index: usize) -> Option<InlineHeading> {
        self.inline_headings.get(&index).copied()
    }

    pub(crate) fn unpaired(&self, source: impl Fn(usize) -> Option<WritingMode>) -> Option<usize> {
        self.inline_headings.keys().copied().find(|&index| {
            let body = index.checked_add(1).and_then(|next| {
                if self.headings.contains_key(&next)
                    || self.inline_headings.contains_key(&next)
                    || self.endnotes.contains_key(&next)
                {
                    return None;
                }
                source(next)
            });
            body.is_none() || source(index) != body
        })
    }

    pub(crate) fn inline_space(
        &self,
        at: PageSlot,
        head: (InlineShape, WritingMode),
        rows: &[(InlineExtent, BlockExtent)],
    ) -> Option<(LineSpace, Vec<PagePosition>)> {
        let (shape, mode) = head;
        let remaining = self.grid.lines_per_column().checked_sub(at.used)?;
        let slots = shape.heading.slots(shape.rows, remaining);
        let room = block_extent(self.grid.em()).grid_span(slots, self.grid.line_gap())?;
        let (end, measure) = self.fit(at, room)?;
        let advance = rows.iter().map(|row| row.0).max()?;
        let (occupied, indent, gap) =
            shape.clearance(inline_extent(self.grid.em()), advance, measure)?;
        let positions =
            PageCursor::resume(self.grid, mode, at).inline_positions(room, (indent, gap), rows)?;
        let band = Reservation::heading(at.used, end.used, occupied);
        Some((
            LineSpace {
                at,
                after: at,
                measure,
                inset: InlineExtent::zero(),
                active: vec![band],
                released: Vec::new(),
            },
            positions,
        ))
    }
}
