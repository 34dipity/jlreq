// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{FootnoteFragment, Rect};
use jlreq_core::{PageGrid, WritingMode};

#[kani::proof]
#[kani::unwind(4)]
fn footnote_rows_merge_only_in_the_same_page_and_column() {
    let grid = PageGrid::new(8, 4, 3, 2).expect("grid");
    let column: usize = kani::any();
    kani::assume(column <= 2);
    let place = |n| {
        grid.position(WritingMode::HorizontalTb, n, 0)
            .expect("column")
    };
    let mut links = Vec::new();
    let mut last = None;
    let separator = Rect::from_fixed(0, 1, 4, 1);
    FootnoteFragment::record(&mut links, &mut last, (place(0), Some(separator)), 1)
        .expect("first row");
    FootnoteFragment::record(&mut links, &mut last, (place(column), None), 2).expect("second row");
    let split = column != 0;
    let first = links.first().expect("nonempty");
    let tail = links.last().expect("nonempty");
    kani::assert(
        links.len() == if split { 2 } else { 1 }
            && first.lines() == (1..if split { 2 } else { 3 })
            && first.previous().is_none()
            && first.next() == split.then_some(1)
            && first.separator() == Some(separator)
            && tail.lines() == (if split { 2 } else { 1 }..3)
            && tail.previous() == split.then_some(0)
            && tail.next().is_none()
            && last == Some(usize::from(split)),
        "jlreq-law-assertion:each-note-line-belongs-to-one-fragment",
    );
    kani::cover!(column == 0, "jlreq-law-branch:two-rows-one-column");
    kani::cover!(column == 1, "jlreq-law-branch:continued-in-another-column");
    kani::cover!(column == 2, "jlreq-law-branch:continued-on-another-page");
    kani::cover!(true, "jlreq-law-reached");
}
