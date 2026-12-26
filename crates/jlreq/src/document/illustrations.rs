// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! References from measured illustrations to named text.

use crate::units::{Positive26_6, non_negative, positive, raw_block_extent, raw_inline_extent};
use crate::{IllustrationSide, LayoutError, OptionKind, Rect, WritingMode};
use jlreq_core::{IllustrationPosition, PageLayout, PagePlan, PagePosition, WrappedIllustration};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PictureFlow {
    Wrap {
        side: IllustrationSide,
        clearance: Option<(jlreq_core::InlineExtent, i32)>,
    },
    Relative {
        inside: i32,
        outside: i32,
    },
}

/// Measured picture with either adjacent text or a position relative to its reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Illustration {
    pub(crate) size: jlreq_core::Size,
    pub(crate) flow: PictureFlow,
}

impl Illustration {
    /// Place a picture at the inline start using the default clearance in JLReq §4.3.3.
    ///
    /// # Errors
    ///
    /// Both dimensions must be positive and representable.
    pub fn try_new(inline: f32, block: f32) -> Result<Self, LayoutError> {
        Self::from_dimensions(
            positive(inline, OptionKind::IllustrationInline)?,
            positive(block, OptionKind::IllustrationBlock)?,
        )
    }

    pub(crate) fn from_dimensions(
        inline: Positive26_6,
        block: Positive26_6,
    ) -> Result<Self, LayoutError> {
        let size = jlreq_core::Size::new(inline.inline_extent(), block.block_extent())?;
        Ok(Self {
            size,
            flow: PictureFlow::Wrap {
                side: IllustrationSide::InlineStart,
                clearance: None,
            },
        })
    }

    /// Place the illustration after its reference using the two-to-one threshold in JLReq §4.3.5.
    #[must_use]
    pub const fn relative(mut self) -> Self {
        self.flow = PictureFlow::Relative {
            inside: 2_i32,
            outside: 1_i32,
        };
        self
    }

    /// Select relative placement with a custom ratio of the parts inside and outside the column.
    ///
    /// # Errors
    ///
    /// Both weights must be positive.
    pub fn with_weight(mut self, inside: i32, outside: i32) -> Result<Self, LayoutError> {
        jlreq_core::Illustration::new(self.size).with_weight(inside, outside)?;
        self.flow = PictureFlow::Relative { inside, outside };
        Ok(self)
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
        let gap = non_negative(gap, OptionKind::IllustrationGap)?;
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
        if let Some((gap, n)) = clearance {
            WrappedIllustration::new(jlreq_core::Illustration::new(self.size), side)
                .with_clearance(gap, n)?;
        }
        self.flow = PictureFlow::Wrap { side, clearance };
        Ok(self)
    }

    pub(crate) fn register(
        self,
        pages: PagePlan,
        index: usize,
        byte: usize,
    ) -> Result<PagePlan, LayoutError> {
        let image = jlreq_core::Illustration::new(self.size);
        Ok(match self.flow {
            PictureFlow::Wrap { side, clearance } => {
                let wrapped = WrappedIllustration::new(image, side);
                let placed = match clearance {
                    Some((gap, n)) => wrapped.with_clearance(gap, n)?,
                    None => wrapped,
                };
                pages.with_block_illustration(index, byte, placed)
            },
            PictureFlow::Relative { inside, outside } => {
                pages.with_relative_illustration(index, byte, image.with_weight(inside, outside)?)
            },
        })
    }
}

/// The original anchor and the physical rectangle for drawing one picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedIllustration {
    source: Anchored<Illustration>,
    reference: usize,
    pub(crate) position: PagePosition,
    placement: Option<IllustrationPosition>,
    bounds: Rect,
}

impl PlacedIllustration {
    pub(crate) fn collect(
        images: &[(Anchored<Illustration>, usize)],
        results: &[PageLayout],
        mode: WritingMode,
    ) -> Option<Vec<Self>> {
        let (wrapped, relative) = images
            .iter()
            .enumerate()
            .partition::<Vec<_>, _>(|(_, image)| {
                matches!(image.0.item.flow, PictureFlow::Wrap { .. })
            });
        let mut placed = vec![None; images.len()];
        for result in results {
            for image in result.illustrations() {
                let &(id, pic) = wrapped.get(image.index)?;
                *placed.get_mut(id)? = Some(Self::place(pic, image.item, mode, None));
            }
            for image in result.relative_illustrations() {
                let &(id, pic) = relative.get(image.index)?;
                *placed.get_mut(id)? = Some(Self::place(
                    pic,
                    image.item.position,
                    mode,
                    Some(image.item.rule),
                ));
            }
        }
        let mut ordered = placed.into_iter().collect::<Option<Vec<_>>>()?;
        ordered.sort_by_key(Self::reference);
        Some(ordered)
    }

    fn place(
        source: &(Anchored<Illustration>, usize),
        position: PagePosition,
        mode: WritingMode,
        placement: Option<IllustrationPosition>,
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
            position,
            placement,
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
        self.position.page()
    }
    /// Zero-based column in reading order.
    #[must_use]
    pub const fn column(&self) -> i32 {
        self.position.column()
    }
    /// Placement relative to the anchor, or `None` when text wraps beside the picture.
    #[must_use]
    pub const fn placement(&self) -> Option<IllustrationPosition> {
        self.placement
    }
    /// Rectangle in physical page coordinates.
    #[must_use]
    pub const fn bounds(&self) -> Rect {
        self.bounds
    }
}
