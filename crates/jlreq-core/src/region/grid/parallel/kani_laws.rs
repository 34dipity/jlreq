// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BlockOffset, ParallelNoteLine};
use crate::axis::block_extent;

#[kani::proof]
fn packed_space_omits_only_the_first_gap() {
    let free: i32 = kani::any();
    let depth: i32 = kani::any();
    let gap: i32 = kani::any();
    let first: bool = kani::any();
    kani::assume(depth > 0 && gap >= 0 && free >= 0);
    let line = ParallelNoteLine::new(
        1,
        Some(BlockOffset::zero()),
        block_extent(depth),
        block_extent(gap),
    )
    .expect("positive depth");
    let expected = i64::from(free) - i64::from(depth) - if first { 0 } else { i64::from(gap) };
    let matches = match line.take(block_extent(free), first) {
        Some(left) => expected >= 0 && i32::try_from(expected).map(block_extent) == Ok(left),
        None => expected < 0,
    };
    kani::assert(matches, "jlreq-law-assertion:room-after-each-line");
    kani::cover!(expected == 0 && !first && gap > 0, "jlreq-law-branch:exact");
    kani::cover!(
        first && gap == i32::MAX && expected == 0,
        "jlreq-law-branch:first"
    );
    kani::cover!(
        expected == -1 && free == i32::MAX,
        "jlreq-law-branch:one-short"
    );
    kani::cover!(
        expected < i64::from(i32::MIN),
        "jlreq-law-branch:wide-deficit"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn each_shift_is_the_closest_feasible_reference_offset() {
    let packed: i32 = kani::any();
    let shift: i32 = kani::any();
    let slack: i32 = kani::any();
    let target: i32 = kani::any();
    let local: bool = kani::any();
    kani::assume(packed >= 0 && shift >= 0 && shift <= slack && target >= 0);
    let lower = i64::from(packed) + i64::from(shift);
    let upper = i64::from(packed) + i64::from(slack);
    kani::assume(upper < i64::from(i32::MAX));
    let line = ParallelNoteLine::new(
        if local { 2 } else { 1 },
        Some(BlockOffset::zero().advanced_by(block_extent(target))),
        block_extent(1),
        block_extent(0),
    )
    .expect("positive depth");
    let mut row = (2, BlockOffset::zero().advanced_by(block_extent(packed)));
    let next = line.align(&mut row, block_extent(shift), block_extent(slack));
    let desired = if local { i64::from(target) } else { 0 };
    let expected = if desired < lower {
        lower
    } else if desired > upper {
        upper
    } else {
        desired
    };
    kani::assert(
        row.0 == 2
            && i32::try_from(expected).map(block_extent)
                == Ok(BlockOffset::zero().extent_to(row.1)),
        "jlreq-law-assertion:closest-target",
    );
    kani::assert(
        i32::try_from(expected - i64::from(packed)).map(block_extent) == Ok(next),
        "jlreq-law-assertion:shift-passed-to-next-line",
    );
    kani::cover!(
        !local && desired < lower && i64::from(target) > upper,
        "jlreq-law-branch:carry"
    );
    kani::cover!(
        local && lower < desired && desired < upper,
        "jlreq-law-branch:aligned"
    );
    kani::cover!(
        local && upper < desired && lower < upper,
        "jlreq-law-branch:backward"
    );
    kani::cover!(true, "jlreq-law-reached");
}
