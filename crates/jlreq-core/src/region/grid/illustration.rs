// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Relative placement from the original position of the anchor line in JLReq §4.3.5.

use super::{BlockExtent, InputError, InputErrorCode, PageGrid, Size};

#[cfg(kani)]
mod kani_laws;

/// An indivisible illustration and the weights used when it crosses the column boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Illustration {
    size: Size,
    inside: i32,
    outside: i32,
}

/// Where the illustration goes before text returns to the unoccupied area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IllustrationPosition {
    /// The entire illustration fits after the anchor.
    AfterReference,
    /// Move overlapping text to the following column, including the anchor.
    ColumnFoot,
    /// Keep the anchor in place and bring text back into the remaining area.
    NextColumn,
}

impl Illustration {
    /// Use the two-to-one threshold in Figures 276 through 279.
    #[must_use]
    pub const fn new(size: Size) -> Self {
        Self {
            size,
            inside: 2,
            outside: 1,
        }
    }

    /// Set the minimum ratio of the part inside the column to the part outside it.
    ///
    /// # Errors
    ///
    /// Returns an input error if either weight is nonpositive.
    pub const fn with_weight(mut self, inside: i32, outside: i32) -> Result<Self, InputError> {
        if inside <= 0_i32 || outside <= 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "illustration weights must be positive",
            ));
        }
        self.inside = inside;
        self.outside = outside;
        Ok(self)
    }

    /// The logical size of the complete illustration.
    #[must_use]
    pub const fn size(self) -> Size {
        self.size
    }

    /// Choose a position from the space left after the reference line and its gap.
    ///
    /// Returns `None` for an invalid remainder or a figure larger than the column.
    #[must_use]
    pub fn position(self, grid: PageGrid, remaining: BlockExtent) -> Option<IllustrationPosition> {
        let depth = self.size.block();
        let capacity = grid.size.block();
        if remaining.is_negative()
            || remaining > capacity
            || depth > capacity
            || self.size.inline() > grid.line_extent
        {
            return None;
        }
        if depth <= remaining {
            return Some(IllustrationPosition::AfterReference);
        }
        let overflow = depth.checked_sub(remaining)?;
        if remaining.weighted(self.outside)? >= overflow.weighted(self.inside)? {
            Some(IllustrationPosition::ColumnFoot)
        } else {
            Some(IllustrationPosition::NextColumn)
        }
    }
}
