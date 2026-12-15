// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Position measured running heads and page numbers relative to the original page grid.
//!
//! [JLReq §2.6.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#positioning_of_running_heads_and_page_numbers) specifies the outer edge and minimum clearances.

use super::PageGrid;
use crate::axis::{
    Block, BlockExtent, BlockOffset, Inline, InlineExtent, InlineOffset, PagePoint, WideExtent,
    WideOffset, block_extent, inline_extent,
};
use crate::model::{Size, WritingMode};
use crate::region::PageError;

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Inset {
    Automatic,
    Flush,
    OneEm,
}

/// The page margin and alignment of a measured label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LabelPosition {
    /// Align to the outer edge in the top margin.
    TopOuter,
    /// Center in the top margin.
    TopCenter,
    /// Align to the outer edge in the bottom margin.
    BottomOuter,
    /// Center in the bottom margin.
    BottomCenter,
    /// Set the label vertically on the outer side of a vertical page.
    ForeEdge,
}

impl LabelPosition {
    /// The name used in measured documents and replay records.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TopOuter => "top-outer",
            Self::TopCenter => "top-center",
            Self::BottomOuter => "bottom-outer",
            Self::BottomCenter => "bottom-center",
            Self::ForeEdge => "fore-edge",
        }
    }

    const fn top(self) -> bool {
        matches!(self, Self::TopOuter | Self::TopCenter)
    }

    const fn centered(self) -> bool {
        matches!(self, Self::TopCenter | Self::BottomCenter)
    }
}

/// Optional dimensions of a running head and a page number, each measured in its own writing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageLabels {
    head: Option<Size>,
    number: Option<Size>,
    head_position: LabelPosition,
    number_position: LabelPosition,
    narrow: bool,
    allow_adjacent: bool,
    inset: Inset,
    gap: Option<BlockExtent>,
}

impl PageLabels {
    /// Put a horizontal running head in the top margin and a page number in the bottom margin.
    #[must_use]
    pub const fn new(head: Option<Size>, number: Option<Size>) -> Self {
        Self {
            head,
            number,
            head_position: LabelPosition::TopOuter,
            number_position: LabelPosition::BottomOuter,
            narrow: false,
            allow_adjacent: false,
            inset: Inset::Automatic,
            gap: None,
        }
    }

    /// Omit the title on one page and release its margin space.
    #[must_use]
    pub const fn without_running_head(mut self) -> Self {
        self.head = None;
        self
    }

    /// Omit the number on one page and release its margin space.
    #[must_use]
    pub const fn without_page_number(mut self) -> Self {
        self.number = None;
        self
    }

    /// Keep a number beside an illustration or table unless their boxes overlap.
    #[must_use]
    pub const fn allow_adjacent_numbers(mut self) -> Self {
        self.allow_adjacent = true;
        self
    }

    /// Choose each label's margin and alignment.
    ///
    /// When both labels use the same outer corner, the page number goes on the outside.
    /// Use the fore edge for both labels in vertical books.
    #[must_use]
    pub const fn with_positions(mut self, head: LabelPosition, number: LabelPosition) -> Self {
        self.head_position = head;
        self.number_position = number;
        self
    }

    /// Separate paired labels by one and a half running head ems.
    ///
    /// The default spacing is two ems.
    /// The block extent of the running head supplies its em size.
    #[must_use]
    pub const fn with_narrow_pair(mut self) -> Self {
        self.narrow = true;
        self
    }

    fn pair_gap(self, head: Size) -> Option<InlineExtent> {
        let em = head.block().turned();
        em.checked_add(if self.narrow {
            em.half_rounded_up()
        } else {
            em
        })
    }

    fn uses_fore_edge(self) -> bool {
        self.head.is_some() && self.head_position == LabelPosition::ForeEdge
            || self.number.is_some() && self.number_position == LabelPosition::ForeEdge
    }

    /// Inset both outer edges by one body em when enabled.
    ///
    /// Vertical books use the inset by default.
    /// Horizontal books align the labels with the outer grid edge.
    #[must_use]
    pub const fn with_inset(mut self, enabled: bool) -> Self {
        self.inset = if enabled { Inset::OneEm } else { Inset::Flush };
        self
    }

    /// Set the distance from the grid to the nearest edge of each label.
    ///
    /// The default is one body em in vertical books and one and a half in horizontal books.
    #[must_use]
    pub const fn with_gap(mut self, gap: BlockExtent) -> Self {
        self.gap = Some(gap);
        self
    }

    fn clearance(self, vertical: bool, em: BlockExtent) -> Option<BlockExtent> {
        match self.gap {
            Some(gap) => (gap > em || (vertical && gap == em)).then_some(gap),
            None if vertical => Some(em),
            None => em.checked_add(em.half_rounded_up()),
        }
    }
}

/// Upper left origins of the visible labels, relative to the upper left corner of the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageLabelPositions {
    head: Option<PagePoint>,
    number: Option<PagePoint>,
}

impl PageLabelPositions {
    /// Return the running head origin, including a negative ordinate in the top margin.
    #[must_use]
    pub const fn running_head(self) -> Option<PagePoint> {
        self.head
    }

    /// Return the page number origin.
    #[must_use]
    pub const fn page_number(self) -> Option<PagePoint> {
        self.number
    }
}

struct NumberEdge {
    start: WideOffset<Inline>,
    end: WideOffset<Inline>,
    limit: WideOffset<Block>,
    fore: bool,
    leading: bool,
}

impl NumberEdge {
    fn overlaps(
        &self,
        origin: (i32, i32),
        size: (i32, i32),
        band: (WideOffset<Block>, WideOffset<Block>),
    ) -> bool {
        let (along, across) = PagePoint::margin_offsets(origin, self.fore);
        let (span, depth) = PagePoint::margin_extents(size, self.fore);
        across < band.1
            && band.0 < across.advanced_by(depth)
            && along < self.end
            && self.start < along.advanced_by(span)
    }

    fn adjacent(&self, origin: (i32, i32), size: (i32, i32)) -> bool {
        let (along, across) = PagePoint::margin_offsets(origin, self.fore);
        let (span, depth) = PagePoint::margin_extents(size, self.fore);
        let last = across.advanced_by(depth);
        let reaches = if self.leading {
            across <= WideOffset::zero() && last > WideOffset::zero()
        } else {
            across < self.limit && last >= self.limit
        };
        reaches && along < self.end && self.start < along.advanced_by(span)
    }
}

struct Margins {
    inline: InlineExtent,
    block: BlockExtent,
    inset: InlineExtent,
    gap: BlockExtent,
    left: bool,
}

impl Margins {
    fn aligned(&self, position: LabelPosition, size: Size) -> Option<InlineExtent> {
        if !position.centered() {
            return Some(self.inset);
        }
        let free = self.inline.checked_sub(size.inline())?;
        if free.is_negative() {
            return None;
        }
        free.checked_sub(free.half_rounded_up())
    }

    fn separate(&self, labels: PageLabels, head: Size, number: Size) -> Option<InlineExtent> {
        let head_edge = self.aligned(labels.head_position, head)?;
        if labels.head_position.top() != labels.number_position.top() {
            return Some(head_edge);
        }
        let number_edge = self.aligned(labels.number_position, number)?;
        if labels.head_position.centered() {
            if labels.number_position.centered()
                || number_edge.checked_add(number.inline())? > head_edge
            {
                return None;
            }
            Some(head_edge)
        } else if labels.number_position.centered() {
            (head_edge.checked_add(head.inline())? <= number_edge).then_some(head_edge)
        } else {
            number_edge
                .checked_add(number.inline())?
                .checked_add(labels.pair_gap(head)?)
        }
    }

    fn place(mut self, labels: PageLabels) -> Option<PageLabelPositions> {
        let mut result = PageLabelPositions {
            head: None,
            number: None,
        };
        if let Some(head) = labels.head {
            let inset = match labels.number {
                Some(number) => self.separate(labels, head, number)?,
                None => self.aligned(labels.head_position, head)?,
            };
            let margins = Self { inset, ..self };
            result.head = Some(margins.horizontal(head, labels.head_position.top())?);
        }
        if let Some(number) = labels.number {
            self.inset = self.aligned(labels.number_position, number)?;
            result.number = Some(self.horizontal(number, labels.number_position.top())?);
        }
        Some(result)
    }

    fn horizontal(&self, size: Size, top: bool) -> Option<PagePoint> {
        let (inline, block) = self.offsets(size, top)?;
        Some(PagePoint::horizontal(inline, block))
    }

    fn offsets(&self, size: Size, top: bool) -> Option<(InlineOffset, BlockOffset)> {
        let opposite = self
            .inline
            .checked_sub(self.inset)?
            .checked_sub(size.inline())?;
        if opposite.is_negative() {
            return None;
        }
        let across = if self.left { self.inset } else { opposite };
        let down = if top {
            BlockExtent::zero()
                .checked_sub(self.gap)?
                .checked_sub(size.block())?
        } else {
            let edge = self.block.checked_add(self.gap)?;
            edge.checked_add(size.block())?;
            edge
        };
        Some((
            InlineOffset::zero().advanced_by(across),
            BlockOffset::zero().advanced_by(down),
        ))
    }
}

impl PageGrid {
    /// Position the visible running head and page number for a one-based physical page.
    ///
    /// Use the basic grid even if local text occupies a smaller area.
    ///
    /// # Errors
    ///
    /// Reject invalid page numbers, insufficient clearance, and coordinates outside the unit range.
    pub fn place_labels(
        self,
        mode: WritingMode,
        page: usize,
        labels: PageLabels,
    ) -> Result<PageLabelPositions, PageError> {
        self.label_positions(mode, page, labels)
            .ok_or(PageError::LabelDoesNotFit)
    }

    /// Position labels next to measured illustrations and table fragments on a physical page.
    ///
    /// Pass the writing mode and one-based page number with the same grid as the body.
    /// Each object supplies a physical top-left corner and a logical size.
    /// Omit the number on overlap.
    /// By default, also omit it if an object reaches its grid edge and shares a positive length along it.
    /// Place the running head in the space left by the visible number under [JLReq §2.6.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#ways_of_arranging_running_heads_and_page_numbers).
    ///
    /// # Errors
    ///
    /// Return the same placement errors as [`Self::place_labels`].
    pub fn place_labels_around(
        self,
        (mode, page): (WritingMode, usize),
        mut labels: PageLabels,
        objects: &[((i32, i32), Size)],
    ) -> Result<PageLabelPositions, PageError> {
        if let Some(number) = labels.number
            && !objects.is_empty()
        {
            let only = labels.without_running_head();
            let point = self
                .place_labels(mode, page, only)?
                .page_number()
                .ok_or(PageError::LabelDoesNotFit)?;
            let fore = labels.number_position == LabelPosition::ForeEdge;
            let (start, across) = PagePoint::margin_offsets(point.coordinates(), fore);
            let (_, limit) = PagePoint::margin_offsets(self.dimensions(mode), fore);
            let edge = NumberEdge {
                start,
                end: start.advanced_by(WideExtent::from_extent(number.inline())),
                fore,
                leading: across < WideOffset::zero(),
                limit,
            };
            let band = (
                across,
                across.advanced_by(WideExtent::from_extent(number.block())),
            );
            if objects.iter().any(|&(origin, size)| {
                let physical = Self::physical_size(mode, size);
                edge.overlaps(origin, physical, band)
                    || (!labels.allow_adjacent && edge.adjacent(origin, physical))
            }) {
                labels = labels.without_page_number();
            }
        }
        self.place_labels(mode, page, labels)
    }

    fn label_positions(
        self,
        mode: WritingMode,
        page: usize,
        labels: PageLabels,
    ) -> Option<PageLabelPositions> {
        let Ok(columns) = usize::try_from(self.columns()) else {
            return None;
        };
        let ordinal = page.checked_sub(1)?.checked_mul(columns)?;
        let left = self.position(mode, ordinal, 0)?.is_left();
        if labels.head.is_none() && labels.number.is_none() {
            return Some(PageLabelPositions {
                head: None,
                number: None,
            });
        }
        let vertical = mode == WritingMode::VerticalRl;
        if labels.uses_fore_edge() {
            return if vertical {
                self.fore_edge(labels, left)
            } else {
                None
            };
        }
        let physical = self.dimensions(mode);
        let margins = Margins {
            inline: inline_extent(physical.0),
            block: block_extent(physical.1),
            inset: match labels.inset {
                Inset::Automatic if !vertical => InlineExtent::zero(),
                Inset::Flush => InlineExtent::zero(),
                Inset::Automatic | Inset::OneEm => inline_extent(self.em()),
            },
            gap: labels.clearance(vertical, block_extent(self.em()))?,
            left,
        };
        margins.place(labels)
    }

    fn fore_edge(self, labels: PageLabels, left: bool) -> Option<PageLabelPositions> {
        let gap = labels.gap.unwrap_or_else(|| self.line_gap());
        if gap < self.line_gap() {
            return None;
        }
        let mut result = PageLabelPositions {
            head: None,
            number: None,
        };
        let mut end = InlineExtent::zero();
        let mut margin = Margins {
            inline: self.size().inline(),
            block: self.size().block(),
            inset: InlineExtent::zero(),
            gap,
            left: true,
        };
        let em = inline_extent(self.em());
        if let Some(head) = labels.head {
            if labels.head_position != LabelPosition::ForeEdge {
                return None;
            }
            margin.inset = em.grid_span(4, InlineExtent::zero())?;
            let (down, across) = margin.offsets(head, left)?;
            end = margin.inset.checked_add(head.inline())?;
            result.head = Some(PagePoint::vertical(across, down));
        }
        if let Some(number) = labels.number {
            if labels.number_position != LabelPosition::ForeEdge {
                return None;
            }
            margin.left = false;
            margin.inset = em.grid_span(5, InlineExtent::zero())?;
            let (down, across) = margin.offsets(number, left)?;
            if InlineOffset::zero().advanced_by(end) > down {
                return None;
            }
            result.number = Some(PagePoint::vertical(across, down));
        }
        Some(result)
    }
}
