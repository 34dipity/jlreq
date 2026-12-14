// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{FootnoteLine, NoteRow, PagePlan, PageSlot, ReleasedNotes};
use crate::axis::{block_extent, inline_extent};
use crate::region::PageGrid;
use alloc::vec::Vec;

#[kani::proof]
#[kani::unwind(3)]
fn note_clearance_keeps_an_exact_body_fit_and_defers_the_heading() {
    let grid = PageGrid::new(8, 4, 4, 2)
        .expect("body grid")
        .with_gaps(block_extent(2), inline_extent(4))
        .expect("gaps");
    let plan = PagePlan::new(grid);
    let used: i32 = kani::any();
    let free: i32 = kani::any();
    let heading: bool = kani::any();
    kani::assume((1..=4).contains(&used));
    kani::assume((0..=38).contains(&free));
    let wanted = used * 10;
    let expected = if heading {
        wanted < free
    } else {
        wanted <= free
    };
    let slot = PageSlot { ordinal: 0, used };
    kani::assert(
        plan.above_notes(slot, Some(block_extent(free)), heading) == expected,
        "jlreq-law-assertion:body-gap-fits-before-note-band",
    );
    kani::cover!(
        heading && wanted == free,
        "jlreq-law-branch:heading-would-touch-note-band"
    );
    kani::cover!(
        !heading && wanted == free,
        "jlreq-law-branch:body-exact-note-boundary"
    );
    kani::cover!(wanted > free, "jlreq-law-branch:occupied-note-band");
    kani::cover!(wanted < free, "jlreq-law-branch:free-note-band");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn a_released_note_reserves_its_column_before_the_next_body_line() {
    let grid = PageGrid::new(8, 4, 4, 2).expect("columns");
    let plan = PagePlan::new(grid);
    let line = FootnoteLine::new(0, inline_extent(4), block_extent(4)).expect("note");
    let used: i32 = kani::any();
    kani::assume((1..=4).contains(&used));
    let slot = PageSlot { ordinal: 0, used };
    let mut result = ReleasedNotes {
        at: slot,
        remaining: None,
        placed: Vec::new(),
        slack: 0,
    };
    plan.insert_note_line(
        &mut result,
        NoteRow {
            ordinal: 0,
            note: 0,
            row: 0,
        },
        line,
    )
    .expect("fits here or carries");
    let column = usize::from(used == 4);
    kani::assert(
        result.at.ordinal == column
            && result.remaining == Some(block_extent(24))
            && result.placed.len() == 1
            && result
                .placed
                .first()
                .is_some_and(|row| row.ordinal == column),
        "jlreq-law-assertion:body-and-note-share-one-capacity",
    );
    kani::cover!(used == 3, "jlreq-law-branch:whole-released-note-fits");
    kani::cover!(used == 4, "jlreq-law-branch:whole-released-note-carries");
    kani::cover!(true, "jlreq-law-reached");
}
