// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! References from measured illustrations to named text.

use crate::units::{Positive26_6, non_negative, positive, raw_block_extent, raw_inline_extent};
use crate::{IllustrationSide, LayoutError, OptionKind, Rect, WritingMode};
use jlreq_core::{PagePosition, WrappedIllustration};

/// A byte offset relative to the start of a named body paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    block_id: String,
    offset: usize,
}

impl Anchor {
    /// Refer to the start of a body cluster.
    /// The paragraph can be registered after the reference.
    #[must_use]
    pub fn new(block_id: impl Into<String>, offset: usize) -> Self {
        Self {
            block_id: block_id.into(),
            offset,
        }
    }

    /// Target paragraph name.
    #[must_use]
    pub fn block_id(&self) -> &str {
        &self.block_id
    }

    /// Byte offset within the paragraph.
    #[must_use]
    pub const fn offset(&self) -> usize {
        self.offset
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Anchored<T> {
    pub(crate) id: String,
    pub(crate) anchor: Anchor,
    pub(crate) item: T,
}

/// Measured inline and block extents of a picture with space for adjacent text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Illustration {
    pub(crate) size: jlreq_core::Size,
    pub(crate) side: IllustrationSide,
    pub(crate) clearance: Option<(jlreq_core::InlineExtent, i32)>,
}

impl Illustration {
    /// Place a picture at the inline start using the default clearance in JLReq §4.3.3.
    ///
    /// # Errors
    ///
    /// Both dimensions must be positive and representable.
    pub fn try_new(inline: f32, block: f32) -> Result<Self, LayoutError> {
        Self::from_dimensions(
            positive(inline, OptionKind::ConstructGeometry)?,
            positive(block, OptionKind::ConstructGeometry)?,
        )
    }

    pub(crate) fn from_dimensions(
        inline: Positive26_6,
        block: Positive26_6,
    ) -> Result<Self, LayoutError> {
        let size = jlreq_core::Size::new(inline.inline_extent(), block.block_extent())?;
        Ok(Self {
            size,
            side: IllustrationSide::InlineStart,
            clearance: None,
        })
    }

    /// Select the side, gap, and minimum number of whole body cells beside the illustration.
    ///
    /// # Errors
    ///
    /// The gap must be nonnegative and the character count must be positive.
    pub fn wrap_with(
        self,
        side: IllustrationSide,
        gap: f32,
        minimum_cells: i32,
    ) -> Result<Self, LayoutError> {
        let gap = non_negative(gap, OptionKind::ConstructGeometry)?;
        self.wrapped(
            side,
            Some((crate::units::inline_extent(gap), minimum_cells)),
        )
    }

    pub(crate) fn wrapped(
        mut self,
        side: IllustrationSide,
        clearance: Option<(jlreq_core::InlineExtent, i32)>,
    ) -> Result<Self, LayoutError> {
        self.side = side;
        self.clearance = clearance;
        self.core()?;
        Ok(self)
    }

    pub(crate) fn core(self) -> Result<WrappedIllustration, LayoutError> {
        let image = WrappedIllustration::new(jlreq_core::Illustration::new(self.size), self.side);
        match self.clearance {
            None => Ok(image),
            Some((gap, n)) => Ok(image.with_clearance(gap, n)?),
        }
    }
}

/// The original anchor and the physical rectangle for drawing one picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedIllustration {
    source: Anchored<Illustration>,
    reference: usize,
    page: usize,
    column: i32,
    bounds: Rect,
}

impl PlacedIllustration {
    pub(crate) fn place(
        source: &(Anchored<Illustration>, usize),
        position: PagePosition,
        mode: WritingMode,
    ) -> Self {
        let (x, y) = position.origin().coordinates();
        let size = source.0.item.size;
        let inline = raw_inline_extent(size.inline());
        let block = raw_block_extent(size.block());
        let bounds = match mode {
            WritingMode::HorizontalTb => Rect::from_fixed(x, y, inline, block),
            WritingMode::VerticalRl => Rect::from_fixed(x, y, block, inline),
        };
        Self {
            source: source.0.clone(),
            reference: source.1,
            page: position.page(),
            column: position.column(),
            bounds,
        }
    }

    /// Picture name supplied to the builder.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.source.id
    }
    /// Reference relative to the body paragraph.
    #[must_use]
    pub const fn anchor(&self) -> &Anchor {
        &self.source.anchor
    }
    /// Byte offset in the original document.
    #[must_use]
    pub const fn reference(&self) -> usize {
        self.reference
    }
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
    /// Rectangle in physical page coordinates.
    #[must_use]
    pub const fn bounds(&self) -> Rect {
        self.bounds
    }
}
