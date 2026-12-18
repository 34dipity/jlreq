// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Release an illustration with the line containing its reference cluster.

use super::{PagePlan, PageSlot};
use crate::axis::{BlockExtent, InlineExtent, block_extent};
use crate::model::{InputError, InputErrorCode, ShapedText, WritingMode};
use crate::region::{Illustration, PageGrid, PagePosition};
use alloc::vec::Vec;
use core::ops::Range;

#[cfg(kani)]
mod kani_laws;

/// The edge of the column against which the illustration is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IllustrationSide {
    /// Left for horizontal text and top for vertical text.
    InlineStart,
    /// Right for horizontal text and bottom for vertical text.
    InlineEnd,
}

/// An illustration sharing its reference line's column with body text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WrappedIllustration {
    item: Illustration,
    side: IllustrationSide,
    clearance: Option<(InlineExtent, i32)>,
}

impl WrappedIllustration {
    /// Use the minimum gap and character count of [`Illustration::wrap_measure`].
    #[must_use]
    pub const fn new(item: Illustration, side: IllustrationSide) -> Self {
        Self {
            item,
            side,
            clearance: None,
        }
    }

    /// Choose a minimum gap and the fewest whole cells allowed beside the illustration.
    ///
    /// # Errors
    ///
    /// Returns an input error for a negative gap or nonpositive character count.
    pub const fn with_clearance(
        mut self,
        gap: InlineExtent,
        least: i32,
    ) -> Result<Self, InputError> {
        if gap.is_negative() || least <= 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "wrapping needs a nonnegative gap and a positive cell count",
            ));
        }
        self.clearance = Some((gap, least));
        Ok(self)
    }

    fn inset(self, grid: PageGrid) -> Option<InlineExtent> {
        let remaining = grid.line_extent().checked_sub(self.item.size().inline())?;
        if remaining.is_negative() {
            return None;
        }
        Some(match self.side {
            IllustrationSide::InlineStart => InlineExtent::zero(),
            IllustrationSide::InlineEnd => remaining,
        })
    }

    fn restrict(self, grid: PageGrid, edges: &mut Range<InlineExtent>) -> Option<()> {
        let (measure, _) = match self.clearance {
            None => self.item.wrap_measure(grid),
            Some((gap, least)) => self.item.wrap_with(grid, gap, least),
        }?;
        match self.side {
            IllustrationSide::InlineStart => {
                edges.start = edges.start.max(grid.line_extent().checked_sub(measure)?);
            },
            IllustrationSide::InlineEnd => edges.end = edges.end.min(measure),
        }
        (!edges.is_empty()).then_some(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Occupant {
    Picture(usize),
    Heading(InlineExtent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Reservation {
    occupant: Occupant,
    first: i32,
    end: i32,
}

impl Reservation {
    pub(crate) const fn is_heading(self) -> bool {
        matches!(self.occupant, Occupant::Heading(_))
    }
    pub(super) const fn heading(first: i32, end: i32, prefix: InlineExtent) -> Self {
        Self {
            occupant: Occupant::Heading(prefix),
            first,
            end,
        }
    }

    const fn intersects(self, used: i32, after: i32) -> bool {
        self.first < after && used < self.end
    }

    const fn remains(self, after: i32) -> bool {
        self.end > after
    }
}

pub(crate) struct LineSpace {
    pub(crate) at: PageSlot,
    pub(crate) after: PageSlot,
    pub(crate) inset: InlineExtent,
    pub(crate) measure: InlineExtent,
    pub(crate) active: Vec<Reservation>,
    pub(crate) released: Vec<Reservation>,
}

impl PagePlan {
    /// Anchor an illustration to the start of a cluster at the given source byte offset.
    /// Illustrations in the same column stack in reference order, breaking ties by insertion order.
    /// A strip that cannot hold enough whole cells stays empty.
    #[must_use]
    pub fn with_illustration(self, offset: usize, item: WrappedIllustration) -> Self {
        self.with_block_illustration(0, offset, item)
    }

    /// Use a zero-based paragraph ordinal and a byte offset within its source.
    #[must_use]
    pub fn with_block_illustration(
        mut self,
        paragraph_index: usize,
        byte: usize,
        item: WrappedIllustration,
    ) -> Self {
        let offset = (paragraph_index, byte);
        let index = self.illustrations.len();
        let at = self
            .illustrations
            .partition_point(|(anchor, _, _)| *anchor <= offset);
        self.illustrations.insert(at, (offset, index, item));
        self
    }

    pub(crate) fn valid_anchors<'a>(
        &self,
        source: impl Fn(usize) -> Option<&'a ShapedText>,
    ) -> bool {
        self.illustrations.iter().all(|((block, offset), _, _)| {
            source(*block).is_some_and(|text| {
                text.clusters()
                    .binary_search_by_key(offset, |cluster| cluster.range().start)
                    .is_ok()
            })
        })
    }

    pub(crate) fn picture(
        &self,
        at: PageSlot,
        mode: WritingMode,
        band: Reservation,
    ) -> Option<(usize, PagePosition)> {
        let Occupant::Picture(number) = band.occupant else {
            return None;
        };
        let (_, index, item) = self.illustrations.get(number)?;
        let slot = PageSlot {
            used: band.first,
            ..at
        };
        let bounds = (item.inset(self.grid)?, item.item.size().block());
        Some((*index, self.grid.locate(mode, slot, bounds)?))
    }

    fn release(
        &self,
        at: PageSlot,
        range: Range<(usize, usize)>,
        active: &[Reservation],
    ) -> Option<Vec<Reservation>> {
        let start = self
            .illustrations
            .partition_point(|(offset, _, _)| *offset < range.start);
        let items = self
            .illustrations
            .iter()
            .enumerate()
            .skip(start)
            .take_while(|(_, (offset, _, _))| *offset < range.end);
        let mut first = Self::reserved(at, active).used;
        let mut result = Vec::new();
        for (index, (_, _, item)) in items {
            item.inset(self.grid)?;
            let depth = item.item.size().block();
            let count = depth.covering_cells(block_extent(self.grid.em()), self.grid.line_gap())?;
            let end = first.checked_add(count)?;
            if end > self.grid.lines_per_column() {
                return None;
            }
            result.push(Reservation {
                occupant: Occupant::Picture(index),
                first,
                end,
            });
            first = end;
        }
        Some(result)
    }

    pub(crate) fn reserved(at: PageSlot, active: &[Reservation]) -> PageSlot {
        let used = active.last().map_or(at.used, |band| at.used.max(band.end));
        PageSlot { used, ..at }
    }

    pub(crate) fn line_space(
        &self,
        mut at: PageSlot,
        line: (Range<(usize, usize)>, BlockExtent),
        open: &[Reservation],
    ) -> Option<LineSpace> {
        let (range, depth) = line;
        for band in open {
            if band.first < 0_i32
                || band.first >= band.end
                || band.end > self.grid.lines_per_column()
            {
                return None;
            }
        }
        let released = self.release(at, range, open)?;
        let mut active = open.to_vec();
        active.extend_from_slice(&released);
        // Each retry passes the end of a distinct reservation.
        'place: for _ in 0..=active.len() {
            let (after, measure) = self.fit(at, depth)?;
            let mut edges = InlineExtent::zero()..self.grid.line_extent();
            for band in &active {
                if band.intersects(at.used, after.used) {
                    let index = match band.occupant {
                        Occupant::Picture(number) => number,
                        Occupant::Heading(prefix) => {
                            edges.start = prefix;
                            edges.end = measure.min(edges.end);
                            if edges.is_empty() {
                                return None;
                            }
                            continue;
                        },
                    };
                    let (_, _, picture) = self.illustrations.get(index)?;
                    if picture.restrict(self.grid, &mut edges).is_none() {
                        at.used = band.end;
                        continue 'place;
                    }
                }
            }
            active.retain(|band| band.remains(after.used));
            return Some(LineSpace {
                at,
                after,
                inset: edges.start,
                measure: measure.min(edges.end.checked_sub(edges.start)?),
                active,
                released,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{InlineExtent, PageGrid, PagePlan, PageSlot, Reservation, block_extent};

    #[test]
    fn only_nonempty_reservations_inside_the_column_can_narrow_a_line() {
        let plan = PagePlan::new(PageGrid::new(8, 4, 4, 1).expect("grid"));
        let prefix = InlineExtent::from_units(8);
        for first in -1_i32..=4_i32 {
            for end in -1_i32..=5_i32 {
                let open = [
                    Reservation::heading(0, 1, prefix),
                    Reservation::heading(first, end, prefix),
                ];
                let line = plan.line_space(
                    PageSlot::default(),
                    ((0, 0)..(0, 1), block_extent(8)),
                    &open,
                );
                let rows = first..end;
                let valid = !rows.is_empty() && rows.clone().all(|n| (0_i32..4_i32).contains(&n));
                assert_eq!(line.is_some(), valid, "reservation {first}..{end}");
            }
        }
    }
}
