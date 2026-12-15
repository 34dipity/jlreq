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
#[kani::unwind(4)]
fn a_note_retries_below_the_heading_and_then_on_an_empty_page() {
    let depth = i32::from(kani::any::<u8>());
    kani::assume((1..=30).contains(&depth));
    let grid = PageGrid::new(8, 4, 6, 2).expect("two columns");
    let plan = PagePlan::new(grid);
    let line = FootnoteLine::new(0, inline_extent(6), block_extent(depth)).expect("one note");
    let spans = super::SpanColumns::under_two_column_heading();
    let at = PageSlot {
        ordinal: 0,
        used: 4,
    };
    let mut out = ReleasedNotes {
        at,
        remaining: None,
        placed: Vec::new(),
        slack: 0,
    };
    let position = NoteRow {
        ordinal: 0,
        note: 0,
        row: 0,
    };
    plan.insert_note_line(&mut out, (position, line), &spans)
        .expect("fits on an empty page");
    let (column, used, charge) = match depth {
        1..=9 => (0, 4, 0),
        10..=14 => (1, 3, 256),
        _ => (2, 0, 832),
    };
    kani::assert(
        out.at
            == PageSlot {
                ordinal: column,
                used,
            }
            && out.placed.len() == 1,
        "jlreq-law-assertion:note-uses-first-unobstructed-location",
    );
    kani::assert(
        out.slack == charge && out.remaining == Some(block_extent(46 - depth - (depth + 1) / 2)),
        "jlreq-law-assertion:carry-respects-heading-and-rule",
    );
    kani::cover!(
        depth == 9 && out.at.ordinal == 0,
        "jlreq-law-branch:fits-under-body"
    );
    kani::cover!(
        depth == 14 && out.at.ordinal == 1,
        "jlreq-law-branch:fits-under-continued-heading"
    );
    kani::cover!(
        depth == 15 && out.at.ordinal == 2,
        "jlreq-law-branch:separator-forces-next-page"
    );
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
        (
            NoteRow {
                ordinal: 0,
                note: 0,
                row: 0,
            },
            line,
        ),
        &super::SpanColumns::default(),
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
