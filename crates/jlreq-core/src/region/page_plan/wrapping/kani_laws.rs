// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Illustration, IllustrationSide, PageGrid, PagePlan, PageSlot, WrappedIllustration};
use crate::axis::{block_extent, inline_extent};
use crate::model::Size;

#[kani::proof]
#[kani::unwind(3)]
fn release_selects_only_in_range_anchors() {
    let anchor: usize = kani::any();
    let leading: bool = kani::any();
    let side = if leading {
        IllustrationSide::InlineStart
    } else {
        IllustrationSide::InlineEnd
    };
    let grid = PageGrid::new(1, 4, 3, 1).expect("three rows");
    let image = Illustration::new(Size::new(inline_extent(1), block_extent(2)).expect("two slots"));
    let entry = WrappedIllustration::new(image, side)
        .with_clearance(inline_extent(1), 2)
        .expect("two cells");
    let paragraph: usize = kani::any();
    let plan = PagePlan::new(grid).with_block_illustration(paragraph, anchor, entry);

    let released = plan
        .release(PageSlot::default(), (1, 3)..(1, 6), &[])
        .expect("slots");
    let hit = paragraph == 1 && (3..6).contains(&anchor);
    kani::assert(
        released.len() == usize::from(hit)
            && released.first().is_none_or(|band| {
                band.occupant == super::Occupant::Picture(0) && band.first == 0 && band.end == 2
            }),
        "jlreq-law-assertion:release-at-half-open-boundaries",
    );
    kani::cover!(
        paragraph == 0 && anchor == 3,
        "jlreq-law-branch:earlier-block"
    );
    kani::cover!(
        paragraph == 2 && anchor == 3,
        "jlreq-law-branch:later-block"
    );
    kani::cover!(hit && anchor == 3 && leading, "jlreq-law-branch:leading");
    kani::cover!(hit && anchor == 5 && !leading, "jlreq-law-branch:trailing");
    kani::cover!(paragraph == 1 && anchor == 6, "jlreq-law-branch:next");
    kani::cover!(paragraph == 1 && anchor == 9, "jlreq-law-branch:beyond");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn intersecting_strips_reserve_only_the_requested_logical_edge() {
    let leading: bool = kani::any();
    let side = if leading {
        IllustrationSide::InlineStart
    } else {
        IllustrationSide::InlineEnd
    };
    let grid = PageGrid::new(1, 4, 3, 1).expect("three rows");
    let image = Illustration::new(Size::new(inline_extent(1), block_extent(2)).expect("two slots"));
    let entry = WrappedIllustration::new(image, side)
        .with_clearance(inline_extent(1), 2)
        .expect("two cells");
    let start: i32 = kani::any();
    let end: i32 = kani::any();
    let used: i32 = kani::any();
    let after: i32 = kani::any();
    kani::assume(0 <= start && start < end && 0 <= used && used < after);
    let band = super::Reservation {
        first: start,
        end,
        occupant: super::Occupant::Picture(0),
    };
    let mut edges = inline_extent(0)..inline_extent(4);
    let shared = band.intersects(used, after);
    let wrapped = !shared || entry.restrict(grid, &mut edges).is_some();
    let hit = used.max(start) < after.min(end);
    kani::assert(
        wrapped
            && band.remains(after) == (after < end)
            && shared == hit
            && edges.start == inline_extent(if hit && leading { 2 } else { 0 })
            && edges.end == inline_extent(if hit && !leading { 2 } else { 4 }),
        "jlreq-law-assertion:intersect-retain-and-expire-at-half-open-boundaries",
    );
    kani::cover!(
        hit && leading && after < end,
        "jlreq-law-branch:leading-retained"
    );
    kani::cover!(
        hit && !leading && after == end,
        "jlreq-law-branch:trailing-exhausted"
    );
    kani::cover!(after == start, "jlreq-law-branch:before");
    kani::cover!(used == end, "jlreq-law-branch:beyond");
    kani::cover!(true, "jlreq-law-reached");
}
