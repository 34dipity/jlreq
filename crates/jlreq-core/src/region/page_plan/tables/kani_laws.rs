// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{DividableTable, PageGrid, PageSlot, PlacedTables, WritingMode};
use crate::axis::{block_extent, inline_extent};
use alloc::vec::Vec;

#[kani::proof]
#[kani::unwind(4)]
fn the_table_reservation_stops_before_the_footnote_band() {
    let grid = PageGrid::new(8, 4, 3, 1).expect("grid");
    let free: i32 = kani::any();
    kani::assume((0..=24).contains(&free));
    let vertical: bool = kani::any();
    let mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let continuation: bool = kani::any();
    let page: bool = kani::any();
    let reserved = PlacedTables {
        after: PageSlot {
            ordinal: usize::from(page),
            used: 1,
        },
        remaining: Some(block_extent(free)),
        parts: Vec::new(),
        closed: Vec::new(),
        slack: 0,
        rows: 0,
    };
    let heading = [block_extent(2)];
    let rows = [block_extent(6); 2];
    let table = DividableTable::new(inline_extent(16), &rows)
        .with_caption(&heading)
        .with_header(&heading);
    let result = reserved.step(grid, mode, (table, usize::from(continuation)));
    let expected = if continuation {
        let depth = if vertical && !page { 6 } else { 8 };
        (free >= 8 + depth).then_some((1..2, block_extent(depth)))
    } else {
        match free {
            0..18 => None,
            18..24 => Some((0..1, block_extent(10))),
            _ => Some((0..2, block_extent(16))),
        }
    };
    let actual = result.map(|(part, _)| (part.rows(), part.depth()));
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:table-fits-only-complete-row-groups",
    );
    kani::cover!(
        !continuation && free == 17,
        "jlreq-law-branch:one-unit-short"
    );
    kani::cover!(
        !continuation && free == 18,
        "jlreq-law-branch:exact-caption-header-and-row"
    );
    kani::cover!(
        !continuation && free == 23,
        "jlreq-law-branch:just-one-data-row"
    );
    kani::cover!(
        !continuation && free == 24,
        "jlreq-law-branch:both-data-rows"
    );
    kani::cover!(
        continuation && vertical && page && free == 16,
        "jlreq-law-branch:repeat-header-on-verso"
    );
    kani::cover!(
        continuation && vertical && !page && free == 14,
        "jlreq-law-branch:omit-header-on-recto"
    );
    kani::cover!(true, "jlreq-law-reached");
}
