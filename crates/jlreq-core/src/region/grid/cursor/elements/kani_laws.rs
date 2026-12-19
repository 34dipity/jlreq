// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Column, FootnoteLine, PageGrid, WritingMode};
use crate::axis::{block_extent, inline_extent};

#[kani::proof]
fn reserve_a_gap_only_between_body_and_notes() {
    let remaining: i32 = kani::any();
    let gap: i32 = kani::any();
    let has_notes: bool = kani::any();
    kani::assume(gap >= 0 && remaining >= 0);
    let result = Column::bottom(block_extent(remaining), block_extent(gap), has_notes);
    let expected = if has_notes {
        remaining - gap
    } else {
        remaining
    };
    kani::assert(
        result == Some(block_extent(expected)),
        "jlreq-law-assertion:reserve-one-boundary-gap",
    );
    kani::cover!(has_notes && gap > remaining, "jlreq-law-branch:notes-only");
    kani::cover!(has_notes && gap == remaining, "jlreq-law-branch:zero");
    kani::cover!(!has_notes && gap > 0, "jlreq-law-branch:body-only");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn displacing_the_suffix_preserves_the_heading_and_body_order() {
    use super::{Illustration, PageElementKind};
    use crate::model::Size;
    let depth: i32 = 66;
    let grid = PageGrid::new(8, 4, 10, 1)
        .expect("grid")
        .with_gaps(block_extent(4), inline_extent(0))
        .expect("gap");
    let mut col = Column::new(grid, WritingMode::HorizontalTb);
    col.cursor.slot = 4;
    col.line(4, block_extent(8)).expect("first");
    col.line(5, block_extent(8)).expect("second");
    let size = Size::new(inline_extent(16), block_extent(depth)).expect("positive");
    col.figure(6, Illustration::new(size)).expect("fits");
    let order = matches!(col.rows.as_slice(), [plate, first, second]
        if plate.index() == 6 && first.index() == 4 && second.index() == 5
            && first.position().page() == 2 && second.position().page() == 2
            && matches!(plate.kind(), PageElementKind::Illustration(_))
            && plate.position().origin().coordinates() == (8, 50));
    kani::assert(
        order,
        "jlreq-law-assertion:move-only-the-necessary-body-suffix",
    );
    kani::cover!(order, "jlreq-law-branch:two-lines");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn an_admitted_note_never_intersects_the_body() {
    let depth: i32 = kani::any();
    kani::assume(depth > 0);
    let grid = PageGrid::new(8, 4, 6, 1)
        .expect("grid")
        .with_gaps(block_extent(4), inline_extent(0))
        .expect("gap");
    let mut column = Column::new(grid, WritingMode::HorizontalTb);
    column.cursor.slot = 3;
    let note = FootnoteLine::new(0, inline_extent(6), block_extent(depth)).expect("positive");
    let room = column.note_room(note);
    let need = i64::from(depth) + (i64::from(depth) + 1) / 2 + 2;
    let exact = match room {
        None => need > 32,
        Some(value) => {
            need <= 32 && i32::try_from(68 - need).is_ok_and(|left| value == block_extent(left))
        },
    };
    kani::assert(
        exact,
        "jlreq-law-assertion:reserve-the-separator-before-acceptance",
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn the_latest_free_origin_is_the_first_displaced_line() {
    use super::Illustration;
    use crate::model::Size;
    let depth: i32 = kani::any();
    kani::assume(depth > 0);
    let grid = PageGrid::new(8, 4, 10, 1)
        .expect("grid")
        .with_gaps(block_extent(4), inline_extent(0))
        .expect("gap");
    let mut col = Column::new(grid, WritingMode::HorizontalTb);
    col.trailing.push((4, 4, block_extent(8)));
    col.trailing.push((5, 5, block_extent(8)));
    let size = Size::new(inline_extent(16), block_extent(depth)).expect("positive");
    let first = col.first_movable(Illustration::new(size));
    let expected = if depth <= 56 {
        1
    } else if depth <= 68 {
        0
    } else {
        2
    };
    kani::assert(
        first == Some(expected),
        "jlreq-law-assertion:find-the-shortest-suffix",
    );
    kani::cover!(depth == 56 && first == Some(1), "jlreq-law-branch:one-line");
    kani::cover!(
        depth == 68 && first == Some(0),
        "jlreq-law-branch:two-lines"
    );
    kani::cover!(
        depth == 69 && first == Some(2),
        "jlreq-law-branch:fixed-band"
    );
    kani::cover!(true, "jlreq-law-reached");
}
