// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::reference;
use jlreq_core::{PageGrid, WritingMode};

#[kani::proof]
#[kani::unwind(5)]
fn parallel_lookup_follows_the_half_open_line_ranges() {
    let grid = PageGrid::new(8, 2, 2, 1).expect("grid");
    let left = grid
        .position(WritingMode::HorizontalTb, 0, 0)
        .expect("first");
    let right = grid
        .position(WritingMode::HorizontalTb, 1, 0)
        .expect("next");
    let start: usize = kani::any();
    let middle: usize = kani::any();
    let end: usize = kani::any();
    let byte: usize = kani::any();
    kani::assume(start <= middle && middle <= end);
    let body = [(start..middle, left), (middle..end, right)];
    let row = reference(&body, byte);
    kani::assert(
        (row == Some(left)) == (start <= byte && byte < middle)
            && (row == Some(right)) == (middle <= byte && byte < end)
            && row.is_none() == (byte < start || end <= byte),
        "jlreq-law-assertion:each-reference-belongs-to-its-own-line",
    );
    kani::cover!(row == Some(left), "jlreq-law-branch:earlier-line");
    kani::cover!(
        byte == middle && row == Some(right),
        "jlreq-law-branch:reference-at-break"
    );
    kani::cover!(
        start == middle && row == Some(right),
        "jlreq-law-branch:empty-first-line"
    );
    kani::cover!(row.is_none() && byte == end, "jlreq-law-branch:past-body");
    kani::cover!(true, "jlreq-law-reached");
}
