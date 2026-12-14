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
    kani::cover!(depth == 20 && room.is_some(), "jlreq-law-branch:just-fits");
    kani::cover!(depth == 21 && room.is_none(), "jlreq-law-branch:carry");
    kani::cover!(true, "jlreq-law-reached");
}
