// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Endnote, PageGrid, inline_extent};

#[kani::proof]
fn endnote_measures_respect_the_selected_count_and_indent() {
    let Ok(grid) = PageGrid::new(9, 43, 1, 1) else {
        return;
    };
    let count: i32 = kani::any();
    let single: bool = kani::any();
    let continuation: bool = kani::any();
    let explicit: bool = kani::any();
    let format = if single {
        Endnote::new().with_single_cell_indent()
    } else {
        Endnote::new()
    };
    let chosen = if explicit {
        match format.with_first_line_characters(count) {
            Ok(note) => Some(note),
            Err(error) => {
                kani::assert(
                    count <= 0 && error.code() == crate::model::InputErrorCode::InvalidSize,
                    "jlreq-law-assertion:endnote-invalid-count",
                );
                None
            },
        }
    } else {
        Some(format)
    };
    let actual = chosen.and_then(|note| note.measure(grid, inline_extent(7), continuation));
    let first = if explicit { count } else { 53 };
    let extra = if !continuation {
        0
    } else if single {
        1
    } else {
        2
    };
    let expected = if first > extra && first <= 387 / 7 {
        let length = (first - extra) * 7;
        Some((inline_extent(length), inline_extent(387 - length)))
    } else {
        None
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:endnote-keeps-the-last-cell-at-the-edge",
    );
    kani::cover!(
        !explicit && !continuation && actual.is_some(),
        "jlreq-law-branch:endnote-default"
    );
    kani::cover!(
        explicit && count == 52 && continuation && !single && actual.is_some(),
        "jlreq-law-branch:endnote-two-cells"
    );
    kani::cover!(
        explicit && count == 52 && continuation && single && actual.is_some(),
        "jlreq-law-branch:endnote-one-cell"
    );
    kani::cover!(
        explicit && count == i32::MAX && actual.is_none(),
        "jlreq-law-branch:endnote-overflow"
    );
    kani::cover!(
        explicit && count == 2 && continuation && !single && actual.is_none(),
        "jlreq-law-branch:endnote-no-cell"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn endnote_slack_precedes_only_the_last_fragment_in_a_full_column() {
    use super::{BlockOffset, ColumnMeasure, PageSlot, block_extent};
    let Ok(grid) =
        PageGrid::new(9, 43, 4, 1).and_then(|g| g.with_gaps(block_extent(8), inline_extent(0)))
    else {
        return;
    };
    let restricted: bool = kani::any();
    let narrow: bool = restricted && kani::any();
    let band = super::super::Band {
        ordinal: 0,
        slots: 0..4,
        measure: inline_extent(if narrow { 386 } else { 387 }),
    };
    let plan = ColumnMeasure {
        grid,
        bands: restricted.then_some(&band),
    };
    let used: i32 = kani::any();
    let previous: i32 = kani::any();
    let depth: i32 = kani::any();
    kani::assume((0..4).contains(&used) && (0..=60).contains(&previous) && depth > 0);
    let slot = PageSlot { ordinal: 0, used };
    let start = used * 17;
    let total = i64::from(previous) + i64::from(depth) + if previous > 0 { 4 } else { 0 };
    let edge = i64::from(start) + total;
    let placed = plan.endnote_space(
        Endnote::new(),
        (slot, block_extent(previous)),
        (inline_extent(371), inline_extent(16), block_extent(depth)),
    );
    kani::assert(
        placed.is_some() == (edge <= 60 && !narrow),
        "jlreq-law-assertion:endnote-fits-the-remaining-depth",
    );
    if let Some((after, occupied)) = placed {
        let origin = plan.note_origin(slot, occupied);
        let aligned = if edge > 43 {
            60 - previous - depth - if previous > 0 { 4 } else { 0 }
        } else {
            start
        };
        kani::assert(
            origin == Some(BlockOffset::zero().advanced_by(block_extent(aligned)))
                && (after.used == 4) == (edge > 43),
            "jlreq-law-assertion:endnote-absorbs-only-the-spare-space",
        );
    }
    kani::cover!(
        !restricted && edge == 43 && placed.is_some(),
        "jlreq-law-branch:endnote-no-band"
    );
    kani::cover!(
        edge == 43 && narrow && placed.is_none(),
        "jlreq-law-branch:endnote-crosses-band"
    );
    kani::cover!(
        edge == 43 && !narrow,
        "jlreq-law-branch:endnote-before-last-slot"
    );
    kani::cover!(
        edge == 44 && !narrow,
        "jlreq-law-branch:endnote-in-last-slot"
    );
    kani::cover!(
        edge == 60 && !narrow,
        "jlreq-law-branch:endnote-fills-last-slot"
    );
    kani::cover!(edge == 61 && !narrow, "jlreq-law-branch:endnote-displaced");
    kani::cover!(
        previous > 0 && total > i64::from(i32::MAX),
        "jlreq-law-branch:endnote-group-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}
