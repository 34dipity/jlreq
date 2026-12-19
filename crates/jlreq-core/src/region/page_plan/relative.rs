// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Resolve a relative illustration against the reference line before displacing text.

use super::{PageCursor, PagePlan, PagePosition, PageSlot};
use crate::axis::{BlockExtent, BlockOffset, block_extent};
use crate::model::{ShapedText, WritingMode};
use crate::region::{Illustration, IllustrationPosition};
use core::ops::Range;

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Relative {
    mark: (usize, usize),
    id: usize,
    picture: Illustration,
}

impl PagePlan {
    /// Place an illustration relative to the line containing a measured cluster.
    ///
    /// The paragraph index and byte offset start at zero.
    /// The comparison in JLReq §4.3.5 uses the space below the original reference.
    /// Registration order resolves ties at the same offset.
    #[must_use]
    pub fn with_relative_illustration(
        mut self,
        paragraph: usize,
        byte: usize,
        picture: Illustration,
    ) -> Self {
        let mark = (paragraph, byte);
        let id = self.relative.len();
        let at = self.relative.partition_point(|entry| entry.mark <= mark);
        self.relative.insert(at, Relative { mark, id, picture });
        self
    }

    pub(crate) fn relative_anchors<'a>(
        &self,
        source: impl Fn(usize) -> Option<&'a ShapedText>,
    ) -> bool {
        self.relative.iter().all(|entry| {
            let (block, byte) = entry.mark;
            source(block).is_some_and(|text| {
                text.clusters()
                    .binary_search_by_key(&byte, |cluster| cluster.range().start)
                    .is_ok()
            })
        })
    }

    pub(crate) fn may_displace(&self, start: (usize, usize)) -> bool {
        self.bands.is_empty()
            && self
                .relative
                .last()
                .is_some_and(|entry| start <= entry.mark)
    }

    pub(crate) fn relative_between(
        &self,
        range: Range<(usize, usize)>,
    ) -> impl Iterator<Item = (usize, Illustration)> {
        let first = self
            .relative
            .partition_point(|entry| entry.mark < range.start);
        self.relative
            .iter()
            .skip(first)
            .take_while(move |entry| entry.mark < range.end)
            .map(|entry| (entry.id, entry.picture))
    }

    pub(crate) fn relative_choice(
        &self,
        picture: Illustration,
        room: BlockExtent,
    ) -> Option<IllustrationPosition> {
        picture.position(self.grid, room)
    }

    pub(crate) fn place_relative(
        &self,
        mode: WritingMode,
        at: PageSlot,
        item: (Illustration, IllustrationPosition, BlockExtent),
    ) -> Option<(PagePosition, PageSlot)> {
        let mut cursor = PageCursor::resume(self.grid, mode, at);
        let position = cursor.place_illustration(item.0, item.1, item.2)?;
        Some((position, cursor.slot()))
    }

    pub(crate) fn relative_room(
        &self,
        at: PageSlot,
        remaining: Option<BlockExtent>,
    ) -> (BlockExtent, BlockExtent) {
        let bottom = remaining
            .map_or_else(
                || self.grid.size().block(),
                |free| {
                    free.checked_sub(self.grid.line_gap())
                        .unwrap_or(BlockExtent::zero())
                },
            )
            .max(BlockExtent::zero());
        (bottom, self.relative_space(bottom, at.used))
    }

    pub(crate) fn relative_space(&self, bottom: BlockExtent, slot: i32) -> BlockExtent {
        let origin = block_extent(self.grid.em()).grid_origin(
            slot,
            self.grid.lines_per_column(),
            self.grid.line_gap(),
        );
        origin
            .and_then(|edge| bottom.checked_sub(BlockOffset::zero().extent_to(edge)))
            .unwrap_or(BlockExtent::zero())
            .max(BlockExtent::zero())
    }
}
