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

#[kani::proof]
fn a_note_line_and_its_reference_share_one_block_coordinate() {
    use crate::axis::BlockOffset;
    use crate::region::PageGrid;

    let limit: i32 = kani::any();
    let start: i32 = kani::any();
    let depth: i32 = kani::any();
    let vertical: bool = kani::any();
    let page: usize = kani::any();
    kani::assume(limit > 1 && limit < i32::MAX);
    let edge = if vertical {
        ParallelNoteEdge::Foot
    } else {
        ParallelNoteEdge::Right
    };
    let area = ParallelNoteArea::new(edge, 1, 1)
        .expect("one cell")
        .with_clearance(inline_extent(0))
        .expect("no gap");
    let grid = PageGrid::new(limit, 1, 1, 1)
        .expect("body cell")
        .with_parallel_area(area)
        .expect("room for one more unit");
    let offset = BlockOffset::zero().advanced_by(block_extent(start));
    let placed = grid.parallel_position(page, offset, block_extent(depth));
    let sum = i64::from(start) + i64::from(depth);
    let fits = page > 0 && start >= 0 && depth > 0 && sum <= i64::from(limit);
    kani::assert(placed.is_some() == fits, "jlreq-law-assertion:fits-block");
    if let Some(line) = placed {
        kani::assert(
            grid.parallel_target(line) == Some(offset),
            "jlreq-law-assertion:round-trip",
        );
        let point = line.origin().coordinates();
        let aligned = if vertical {
            point.1 == limit && i64::from(point.0) + sum == i64::from(limit)
        } else {
            point == (limit, start)
        };
        kani::assert(
            aligned && line.page() == page,
            "jlreq-law-assertion:physical-edge",
        );
    }
    kani::cover!(
        fits && vertical && sum == i64::from(limit),
        "jlreq-law-branch:left"
    );
    kani::cover!(fits && !vertical && start == 0, "jlreq-law-branch:top");
    kani::cover!(
        page == 0 && start == 0 && depth == 1,
        "jlreq-law-branch:no-page"
    );
    kani::cover!(
        start == i32::MAX && depth == i32::MAX,
        "jlreq-law-branch:oversize"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_fore_edge_moves_body_columns_by_the_full_reservation() {
    use crate::region::PageGrid;
    let even: bool = kani::any();
    let fore: bool = kani::any();
    let second: bool = kani::any();
    let base = PageGrid::new(8, 3, 2, 2).expect("body");
    let edge = if fore {
        ParallelNoteEdge::ForeEdge
    } else {
        ParallelNoteEdge::Right
    };
    let area = ParallelNoteArea::new(edge, 5, 3).expect("area");
    let grid = base.with_parallel_area(area).expect("reserve");
    let column = usize::from(second);
    let ordinal = if even { 2 + column } else { column };
    let mode = area.writing_mode();
    let mark = grid.position(mode, ordinal, 1).expect("second line");
    let offset = grid.parallel_target(mark).expect("reference");
    let note = grid
        .parallel_position(mark.page(), offset, block_extent(5))
        .expect("note");
    let shifted = even && fore;
    let first = if shifted { 31 } else { 0 };
    let indent = if second { 24 } else { 0 };
    let side = if shifted { 0 } else { 64 };
    kani::assert(
        mark.origin().coordinates() == (first + indent, 8),
        "jlreq-law-assertion:body-start",
    );
    kani::assert(
        note.origin().coordinates() == (side, 8),
        "jlreq-law-assertion:note-start",
    );
    kani::cover!(even && fore && second, "jlreq-law-branch:left");
    kani::cover!(even && !fore && !second, "jlreq-law-branch:right");
    kani::cover!(!even && fore, "jlreq-law-branch:recto");
    kani::cover!(true, "jlreq-law-reached");
}
