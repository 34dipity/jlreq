// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{FootnoteLine, NoteRow, PagePlan, PageSlot, ReleasedNotes};
use crate::axis::{block_extent, inline_extent};
use crate::region::PageGrid;
use alloc::vec::Vec;

#[kani::proof]
#[kani::unwind(2)]
fn section_overflow_starts_in_the_first_column_of_the_following_page() {
    let grid = PageGrid::new(8, 4, 3, 2).expect("two columns");
    let plan = PagePlan::new(grid);
    let index: usize = kani::any();
    let dest = plan.side_overflow(index);
    let last = index >= usize::MAX - 1;
    kani::assert(
        dest.is_none() == last
            && dest.is_none_or(|n| n % 2 == 0 && n / 2 == index / 2 + 1 && n > index),
        "jlreq-law-assertion:overflow-starts-on-a-fresh-page",
    );
    kani::cover!(last, "jlreq-law-branch:no-following-page");
    kani::cover!(
        index == 2 && dest == Some(4),
        "jlreq-law-branch:skip-second-column"
    );
    kani::cover!(
        index == 5 && dest == Some(6),
        "jlreq-law-branch:odd-page-break"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(2)]
fn surplus_after_a_sidenote_moves_the_separator_against_the_body() {
    let grid = PageGrid::new(8, 4, 3, 2).expect("two columns");
    let plan = PagePlan::new(grid);
    let space: i32 = kani::any();
    kani::assume((0..=24).contains(&space));
    let used: i32 = kani::any();
    kani::assume((0..=3).contains(&used));
    let at = PageSlot { ordinal: 2, used };
    let left = plan.side_space(at, block_extent(space));
    let wanted = space - 8 * used;
    kani::assert(
        left == (wanted >= 0).then_some(block_extent(wanted)),
        "jlreq-law-assertion:put-only-the-surplus-after-the-notes",
    );
    kani::cover!(wanted < 0, "jlreq-law-branch:no-space-for-notes");
    kani::cover!(wanted == 0, "jlreq-law-branch:fits-exactly");
    kani::cover!(
        used == 0 && wanted > 0,
        "jlreq-law-branch:space-after-a-note-only-column"
    );
    kani::cover!(
        used > 0 && wanted > 0,
        "jlreq-law-branch:space-after-the-body-and-notes"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn a_table_continuation_limits_the_pending_sidenote() {
    let plan = two_sidenotes();
    let mut pending = Some(NoteRow {
        ordinal: 5,
        note: 0,
        row: 0,
    });
    let mut remaining = None;
    let mut rows = Vec::with_capacity(1);
    let used: i32 = kani::any();
    kani::assume((1..=3).contains(&used));
    let closed = [PageSlot { ordinal: 5, used }];
    plan.release_sidenotes(
        &mut rows,
        (
            PageSlot {
                ordinal: 6,
                used: 3,
            },
            &mut remaining,
            &closed,
        ),
        ((0, 3)..(0, 6), &mut pending),
    )
    .expect("checked table columns");
    let fits = used <= 2;
    kani::assert(
        remaining.is_none()
            && rows.len() == usize::from(fits)
            && rows.first().is_none_or(|r| r.ordinal == 5 && r.note == 0)
            && pending.map(|r| (r.ordinal, r.note)) == (!fits).then_some((9, 0)),
        "jlreq-law-assertion:reserve-the-table-before-a-carried-note",
    );
    kani::cover!(used == 2, "jlreq-law-branch:note-fits-beside-table");
    kani::cover!(!fits, "jlreq-law-branch:table-fills-the-column");
    kani::cover!(true, "jlreq-law-reached");
}

fn two_sidenotes() -> PagePlan {
    let grid = PageGrid::new(8, 4, 3, 2).expect("grid");
    let mut plan = PagePlan::new(grid);
    let mark = |i, id| super::Note {
        mark: (i, 0),
        id,
        side: true,
        lines: alloc::vec![FootnoteLine::new(id, inline_extent(4), block_extent(4)).expect("line")],
    };
    plan.notes = alloc::vec![mark(0, 1), mark(1, 0)];
    plan
}

#[kani::proof]
#[kani::unwind(3)]
fn an_even_page_holds_the_first_mark_for_the_odd_page() {
    let plan = two_sidenotes();
    let mut pending = None;
    let mut remaining = None;
    let mut rows = Vec::new();
    plan.release_sidenotes(
        &mut rows,
        (
            PageSlot {
                ordinal: 2,
                used: 1,
            },
            &mut remaining,
            &[],
        ),
        ((0, 0)..(0, 3), &mut pending),
    )
    .expect("even");
    kani::assert(
        rows.is_empty()
            && remaining.is_none()
            && pending.is_some_and(|n| n.ordinal == 5 && n.note == 0),
        "jlreq-law-assertion:wait-for-the-odd-page",
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn both_pages_release_their_sidenotes_in_reference_order() {
    let plan = two_sidenotes();
    let used: i32 = kani::any();
    kani::assume((1..=3).contains(&used));
    let mut rows = Vec::with_capacity(2);
    let mut remaining = None;
    let first = NoteRow {
        ordinal: 5,
        note: 0,
        row: 0,
    };
    let next = plan
        .side_prefix(
            &mut rows,
            (first, 2),
            (PageSlot { ordinal: 5, used }, &mut remaining),
        )
        .expect("prefix");
    let pending = (next.note < 2).then(|| NoteRow {
        ordinal: plan
            .grid
            .sidenote_column(next.ordinal + 1)
            .expect("following spread"),
        ..next
    });
    let taken = match used {
        1 => 2,
        2 => 1,
        _ => 0,
    };
    let room = match used {
        1 => Some(block_extent(10)),
        2 => Some(block_extent(16)),
        _ => None,
    };
    kani::assert(
        rows.len() == taken
            && remaining == room
            && pending.map(|n| (n.ordinal, n.note)) == (taken < 2).then_some((9, taken)),
        "jlreq-law-assertion:take-the-whole-fitting-prefix",
    );
    kani::assert(
        rows.iter()
            .enumerate()
            .all(|(index, n)| n.note == index && n.ordinal == 5 && n.row == 0),
        "jlreq-law-assertion:pending-line-precedes-fresh-line",
    );
    kani::cover!(used == 1, "jlreq-law-branch:both-fit");
    kani::cover!(used == 2, "jlreq-law-branch:one-overflows");
    kani::cover!(used == 3, "jlreq-law-branch:both-overflow");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn a_sidenote_in_the_final_column_leaves_no_unplaced_lines() {
    let mut plan = two_sidenotes();
    let small = kani::any::<bool>();
    plan.grid = PageGrid::new(8, 4, if small { 1 } else { 3 }, 2).expect("grid");
    let mut rows = Vec::with_capacity(2);
    let first = NoteRow {
        ordinal: 9,
        note: 0,
        row: 0,
    };
    plan.finish_sidenotes(first, &mut rows)
        .expect("next spread");
    kani::assert(
        matches!(
            rows.as_slice(),
            [
                NoteRow {
                    ordinal: 9,
                    note: 0,
                    row: 0
                },
                NoteRow {
                    ordinal: dest,
                    note: 1,
                    row: 0
                }
            ] if *dest == if small { 13 } else { 9 }
        ),
        "jlreq-law-assertion:both-marks-keep-their-order",
    );
    kani::cover!(small, "jlreq-law-branch:second-carries-again");
    kani::cover!(!small, "jlreq-law-branch:two-on-next-spread");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(3)]
fn the_next_spread_accepts_only_the_remaining_sidenote() {
    let plan = two_sidenotes();
    let mut rows = Vec::with_capacity(2);
    rows.push(NoteRow {
        ordinal: 5,
        note: 0,
        row: 0,
    });
    let first = NoteRow {
        ordinal: plan.grid.sidenote_column(6).expect("following spread"),
        note: 1,
        row: 0,
    };
    plan.finish_sidenotes(first, &mut rows)
        .expect("next spread");
    kani::assert(
        matches!(
            rows.as_slice(),
            [
                NoteRow {
                    ordinal: 5,
                    note: 0,
                    row: 0
                },
                NoteRow {
                    ordinal: 9,
                    note: 1,
                    row: 0
                }
            ]
        ),
        "jlreq-law-assertion:only-the-last-mark-carries",
    );
    kani::cover!(true, "jlreq-law-reached");
}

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
