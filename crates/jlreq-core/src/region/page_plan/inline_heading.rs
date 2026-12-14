// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Headings that share the first body line in JLReq §4.1.9.

use super::{LineSpace, PageCursor, PagePlan, PagePosition, PageSlot, Reservation};
use crate::axis::{InlineExtent, InlineOffset, block_extent, inline_extent};
use crate::layout::Line;
use crate::model::{InputError, InputErrorCode, WritingMode};
use alloc::vec;
use alloc::vec::Vec;

#[cfg(kani)]
mod kani_laws;

/// A heading set at the inline start of the following paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineHeading {
    gap: Option<InlineExtent>,
}

impl InlineHeading {
    /// Set the heading on the first body line with a gap of one body em.
    #[must_use]
    pub const fn run_in() -> Self {
        Self { gap: None }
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
        if self.headings.contains_key(&index)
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
                if self.headings.contains_key(&next) || self.inline_headings.contains_key(&next) {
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
        heading: (InlineHeading, WritingMode),
        line: &Line,
    ) -> Option<(LineSpace, PagePosition)> {
        let (heading, mode) = heading;
        let (end, measure) = self.fit(at, block_extent(self.grid.em()))?;
        let advance = InlineOffset::zero()
            .extent_to(line.inline_origin())
            .checked_add(line.inline_extent())?;
        let occupied = heading.prefix(inline_extent(self.grid.em()), advance, measure)?;
        let position =
            PageCursor::resume(self.grid, mode, at).run_in_position(line.block_extent())?;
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
            position,
        ))
    }
}
