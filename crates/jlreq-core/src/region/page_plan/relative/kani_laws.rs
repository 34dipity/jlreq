// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{PagePlan, PageSlot};
use crate::axis::{block_extent, inline_extent};
use crate::region::PageGrid;

#[kani::proof]
fn the_reference_space_excludes_the_gap_and_reserved_notes() {
    let grid = PageGrid::new(8, 4, 10, 1)
        .expect("grid")
        .with_gaps(block_extent(4), inline_extent(0))
        .expect("line gap");
    let plan = PagePlan::new(grid);
    let used: i32 = kani::any();
    let free: i32 = kani::any();
    let reserved: bool = kani::any();
    kani::assume((1..=10).contains(&used) && (0..=116).contains(&free));
    let remaining = reserved.then_some(block_extent(free));
    let (edge, room) = plan.relative_room(PageSlot { ordinal: 0, used }, remaining);
    let limit = if reserved { (free - 4).max(0) } else { 116 };
    let expected = (limit - 12 * used).max(0);
    kani::assert(
        edge == block_extent(limit) && room == block_extent(expected),
        "jlreq-law-assertion:space-after-reference-above-notes",
    );
    kani::cover!(
        reserved && used == 6 && room == block_extent(39),
        "jlreq-law-branch:note-removes-five-units"
    );
    kani::cover!(
        !reserved && used == 6 && room == block_extent(44),
        "jlreq-law-branch:weight-threshold"
    );
    kani::cover!(
        reserved && used == 6 && room == block_extent(0),
        "jlreq-law-branch:notes-fill-column"
    );
    kani::cover!(
        !reserved && used == 10 && room == block_extent(0),
        "jlreq-law-branch:last-slot"
    );
    kani::cover!(true, "jlreq-law-reached");
}
