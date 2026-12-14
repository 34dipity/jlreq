// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{DividableTable, WritingMode};
use crate::axis::{block_extent, inline_extent};

#[kani::proof]
fn the_first_header_and_every_horizontal_or_even_continuation() {
    let page: usize = kani::any();
    let first: bool = kani::any();
    let repeat: bool = kani::any();
    let vertical: bool = kani::any();
    let mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let rows = [block_extent(8)];
    let base = DividableTable::new(inline_extent(8), &rows);
    let mut table = base.with_header(&rows);
    if repeat {
        table = table.repeat_every_header();
    }
    let visible = table.includes_header(first, mode, page);
    let omit = vertical && page & 1 == 1 && !first && !repeat;
    kani::assert(
        visible != omit && !base.includes_header(first, mode, page),
        "jlreq-law-assertion:omit-only-odd-vertical-continuations",
    );
    kani::cover!(
        visible && first && page == 1 && vertical,
        "jlreq-law-branch:odd-first"
    );
    kani::cover!(
        visible && !first && page == 14 && vertical && !repeat,
        "jlreq-law-branch:even"
    );
    kani::cover!(!visible && page == 13, "jlreq-law-branch:absent");
    kani::cover!(
        visible && !first && page == 13 && vertical,
        "jlreq-law-branch:explicit"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn a_nonempty_prefix_ends_at_the_last_fitting_row() {
    let a: i32 = kani::any();
    let b: i32 = kani::any();
    let free: i32 = kani::any();
    kani::assume(a > 0 && b > 0);
    let rows = [block_extent(a), block_extent(b)];
    let result = super::data_rows(block_extent(free), &rows);
    let sum = i64::from(a) + i64::from(b);
    let correct = match result {
        None => a > free,
        Some((1, left)) => a <= free && sum > i64::from(free) && left == block_extent(free - a),
        Some((2, left)) => sum <= i64::from(free) && left == block_extent(free - a - b),
        Some(_) => false,
    };
    kani::assert(
        correct,
        "jlreq-law-assertion:data-row-prefix-is-maximal-and-nonempty",
    );
    kani::cover!(a > free && free >= 0, "jlreq-law-branch:move");
    kani::cover!(a == free, "jlreq-law-branch:one");
    kani::cover!(sum == i64::from(free), "jlreq-law-branch:both");
    kani::cover!(
        sum > i64::from(i32::MAX) && a <= free,
        "jlreq-law-branch:wide"
    );
    kani::cover!(true, "jlreq-law-reached");
}
