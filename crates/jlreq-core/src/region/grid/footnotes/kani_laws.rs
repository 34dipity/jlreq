// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{FlowLine, FootnoteLine, PageGrid, Progress, Text};
use crate::axis::{block_extent, inline_extent};

#[kani::proof]
fn a_note_line_and_separator_fit_exactly_when_their_sum_does() {
    let depth: i32 = kani::any();
    let available: i32 = kani::any();
    let first: bool = kani::any();
    kani::assume(depth > 0);
    let note =
        FootnoteLine::new(0, inline_extent(7), block_extent(depth)).expect("positive note line");
    let actual = note.take(block_extent(available), first);
    let gap = (i64::from(depth) + 1) / 2;
    let total = i64::from(depth) + gap + if first { 2 } else { 0 };
    let expected = i64::from(available) - total;
    let matches = match actual {
        Some(rest) => expected >= 0 && i32::try_from(expected).map(block_extent) == Ok(rest),
        None => expected < 0,
    };
    kani::assert(
        matches,
        "jlreq-law-assertion:the-rule-is-charged-once-without-overflow",
    );
    kani::cover!(first && expected == 0, "jlreq-law-branch:exact");
    kani::cover!(!first && expected == -1, "jlreq-law-branch:one-short");
    kani::cover!(
        depth == i32::MAX && available == i32::MIN,
        "jlreq-law-branch:extreme-extent"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn an_empty_column_checks_both_axes_and_the_full_separator_charge() {
    let em: i32 = kani::any();
    let depth: i32 = kani::any();
    let cell: i32 = kani::any();
    kani::assume(em > 0 && depth > 0 && cell > 0);
    let grid = PageGrid::new(em, 1, 1, 1).expect("positive square");
    let note =
        FootnoteLine::new(0, inline_extent(cell), block_extent(depth)).expect("positive note");
    let needed = i64::from(depth) + (i64::from(depth) + 1) / 2 + 2;
    let enough = needed <= i64::from(em);
    kani::assert(
        note.fits_column(grid) == (cell <= em && enough),
        "jlreq-law-assertion:no-line-lost-on-an-empty-page",
    );
    kani::cover!(
        needed == i64::from(em) && cell == em,
        "jlreq-law-branch:exact"
    );
    kani::cover!(cell > em && enough, "jlreq-law-branch:wide");
    kani::cover!(
        needed == i64::from(em) + 1 && cell <= em,
        "jlreq-law-branch:deep"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn three_carried_lines_leave_room_for_a_new_mark_only_after_the_pending_prefix() {
    let count: u8 = kani::any();
    kani::assume(count <= 3);
    let grid = PageGrid::new(8, 4, 4, 2)
        .expect("fixed grid")
        .with_gaps(block_extent(4), inline_extent(8))
        .expect("fixed gaps");
    let line = FlowLine::new(0..3, block_extent(8), 0).expect("fixed line");
    let body = [line.clone(), line];
    let note = FootnoteLine::new(0, inline_extent(6), block_extent(6)).expect("carried note");
    let local = FootnoteLine::new(1, inline_extent(6), block_extent(6)).expect("local note");
    let notes = [note, note, note, local];
    let start = usize::from(3 - count);
    let text = Text {
        grid,
        body: &body,
        notes: &notes,
    };
    let result = text.fill(Progress {
        body: 1,
        notes: start,
    });
    kani::assert(
        result.is_some_and(|end| end.body == 2 && end.notes == if count == 3 { 3 } else { 4 }),
        "jlreq-law-assertion:the-pending-prefix-consumes-capacity-first",
    );
    kani::cover!(count == 0, "jlreq-law-branch:no-carry");
    kani::cover!(count == 1, "jlreq-law-branch:continued-note");
    kani::cover!(count == 3, "jlreq-law-branch:defer-local-note");
    kani::cover!(true, "jlreq-law-reached");
}
