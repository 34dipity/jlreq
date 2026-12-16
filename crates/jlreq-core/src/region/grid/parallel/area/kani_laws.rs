// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{ParallelNoteArea, ParallelNoteEdge};
use crate::axis::{block_extent, inline_extent};

#[kani::proof]
fn measure_uses_whole_cells_and_rounds_only_the_gap() {
    let cell: i32 = kani::any();
    let actual = ParallelNoteArea::new(ParallelNoteEdge::Foot, cell, 15);
    let extent = i64::from(cell) * 15;
    let expected = i32::try_from(extent).map(inline_extent);
    let half = i32::try_from((i64::from(cell) + 1) / 2).map(block_extent);
    match actual {
        Ok(area) => {
            kani::assert(
                cell > 0 && expected == Ok(area.line_extent()),
                "jlreq-law-assertion:integral-measure",
            );
            kani::assert(
                half == Ok(area.line_gap()) && area.note_gap() == area.line_gap(),
                "jlreq-law-assertion:half-cell",
            );
            kani::cover!(cell == 7, "jlreq-law-branch:odd");
            kani::cover!(cell == 8, "jlreq-law-branch:even");
        },
        Err(_) => {
            kani::assert(
                cell <= 0 || expected.is_err(),
                "jlreq-law-assertion:refusal",
            );
            kani::cover!(cell == 0, "jlreq-law-branch:zero");
            kani::cover!(cell > 0, "jlreq-law-branch:overflow");
        },
    }
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn clearance_uses_the_body_cell_or_the_explicit_gap() {
    let cell: i32 = kani::any();
    let body: i32 = kani::any();
    let custom: bool = kani::any();
    let gap: i32 = kani::any();
    kani::assume(cell > 0 && gap >= 0);
    let area = ParallelNoteArea::new(ParallelNoteEdge::Right, cell, 1).expect("one cell");
    let reserved = if custom {
        area.with_clearance(inline_extent(gap))
            .expect("nonnegative gap")
    } else {
        area
    };
    let space = if custom {
        i64::from(gap)
    } else {
        2 * i64::from(body)
    };
    let total = i64::from(cell) + space;
    let expected = if cell < body {
        match i32::try_from(total) {
            Ok(units) => Some(inline_extent(units)),
            Err(_) => None,
        }
    } else {
        None
    };
    kani::assert(
        reserved.reservation(body) == expected,
        "jlreq-law-assertion:body-clearance",
    );
    kani::cover!(cell == body, "jlreq-law-branch:equal");
    kani::cover!(
        cell < body && total > i64::from(i32::MAX) && !custom,
        "jlreq-law-branch:overflow"
    );
    kani::cover!(
        custom && body == i32::MAX && expected.is_some(),
        "jlreq-law-branch:override"
    );
    kani::cover!(
        !custom && cell < body && total == i64::from(i32::MAX),
        "jlreq-law-branch:exact"
    );
    kani::cover!(true, "jlreq-law-reached");
}
