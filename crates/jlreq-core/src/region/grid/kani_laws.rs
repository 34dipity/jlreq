// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::{InlineOffset, inline_extent};

#[kani::proof]
fn the_last_column_of_the_odd_page_contains_the_sidenotes() {
    let single: bool = kani::any();
    let at: usize = kani::any();
    let grid = super::PageGrid::new(1, 1, 1, if single { 1 } else { 2 }).expect("page");
    let distance = if single {
        at % 2
    } else {
        match at % 4 {
            0 => 1,
            1 => 0,
            2 => 3,
            _ => 2,
        }
    };
    let dest = grid.sidenote_column(at);
    kani::assert(
        dest == at.checked_add(distance),
        "jlreq-law-assertion:checked-distance-to-last-odd-column",
    );
    kani::cover!(
        single && at == 0 && dest == Some(0),
        "jlreq-law-branch:first-page"
    );
    kani::cover!(
        !single && at == 2 && dest == Some(5),
        "jlreq-law-branch:opposite-page"
    );
    kani::cover!(
        !single && at == 4 && dest == Some(5),
        "jlreq-law-branch:same-page"
    );
    kani::cover!(single && dest.is_none(), "jlreq-law-branch:page-overflow");
    kani::cover!(
        !single && dest.is_none(),
        "jlreq-law-branch:column-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn grid_span_agrees_with_the_wide_formula() {
    let body: i32 = kani::any();
    let count: i32 = kani::any();
    let gap: i32 = kani::any();
    let result = inline_extent(body).grid_span(count, inline_extent(gap));
    let valid = body > 0 && count > 0 && gap >= 0;
    let total = if valid {
        i64::from(body) * i64::from(count) + i64::from(gap) * (i64::from(count) - 1)
    } else {
        0
    };
    kani::assert(
        result.is_some() == (valid && total <= i64::from(i32::MAX)),
        "jlreq-law-assertion:grid-admits-exactly-positive-representable-spans",
    );
    if let Some(value) = result {
        kani::assert(
            i32::try_from(total).map(inline_extent) == Ok(value),
            "jlreq-law-assertion:grid-counts-every-intervening-gap-once",
        );
    }
    kani::cover!(!valid, "jlreq-law-branch:invalid-grid");
    kani::cover!(
        count == 1 && gap == i32::MAX && total > 0,
        "jlreq-law-branch:no-outer-gap"
    );
    kani::cover!(
        total > i64::from(i32::MAX),
        "jlreq-law-branch:oversize-grid"
    );
    kani::cover!(
        total == 320 && count == 2 && gap == 16,
        "jlreq-law-branch:horizontal-grid"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn spanning_start_uses_the_strict_midpoint_and_never_exceeds_the_grid() {
    use super::{BlockHeading, PageGrid, SpanningHeading};

    let columns: i32 = kani::any();
    let lines: i32 = kani::any();
    let span_count: i32 = kani::any();
    let column: i32 = kani::any();
    let line: i32 = kani::any();
    kani::assume(columns > 0 && lines > 0 && span_count > 1);
    let page = PageGrid::new(1, 1, lines, columns).expect("positive grid");
    let block = BlockHeading::new(1).expect("one line");
    let heading = SpanningHeading::new(block, span_count).expect("multiple columns");
    let at = heading.first_column(page, column, line);
    let valid =
        span_count <= columns && 0 <= column && column < columns && 0 <= line && line < lines;
    kani::assert(
        at.is_some() == valid,
        "jlreq-law-assertion:heading-needs-an-interior-occurrence-and-room-for-all-columns",
    );
    if let Some(start) = at {
        let earlier = i64::from(line) * 2 < i64::from(lines);
        let expected = (column - i32::from(column != 0 && earlier)).min(columns - span_count);
        kani::assert(
            start == expected,
            "jlreq-law-assertion:prefer-the-previous-column-only-before-the-midpoint",
        );
        kani::assert(
            start >= 0 && i64::from(start) + i64::from(span_count) <= i64::from(columns),
            "jlreq-law-assertion:heading-stays-inside-the-grid",
        );
        kani::cover!(
            column > 0 && i64::from(line) * 2 == i64::from(lines) && start == column,
            "jlreq-law-branch:exact-midpoint"
        );
        kani::cover!(
            earlier && column == 1 && start == 0,
            "jlreq-law-branch:before-midpoint"
        );
        kani::cover!(
            column > start + 1,
            "jlreq-law-branch:move-back-multiple-columns"
        );
        kani::cover!(line == i32::MAX - 1, "jlreq-law-branch:wide-midpoint");
    }
    kani::cover!(
        span_count > columns && at.is_none(),
        "jlreq-law-branch:span-too-wide"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn a_valid_cell_remainder_keeps_the_whole_measure_representable() {
    let count: i32 = kani::any();
    let size: i32 = kani::any();
    let remainder: i32 = kani::any();
    kani::assume(0 <= remainder && remainder < size && size <= count);
    let column = inline_extent(count);
    let spare = inline_extent(remainder);
    let result = column.checked_sub(spare);
    kani::assert(
        result.is_some_and(|body| body.is_positive() && column.checked_sub(body) == Some(spare)),
        "jlreq-law-assertion:the-fitted-run-preserves-the-exact-measure",
    );
    kani::cover!(
        size == i32::MAX && remainder == 0,
        "jlreq-law-branch:one-cell"
    );
    kani::cover!(
        size == 7 && remainder == 5 && count == 306,
        "jlreq-law-branch:five-points"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_seven_point_footnote_and_all_invalid_sizes() {
    let count: i32 = kani::any();
    let size: i32 = kani::any();
    kani::assume(size == 7 || size <= 0 || count < size);
    let result = match super::PageGrid::new(1, count, 1, 1) {
        Ok(grid) => grid.footnote_measure(inline_extent(size)),
        Err(_) => None,
    };
    let exact = if size > 0 && count >= size {
        let gap = count % 7;
        match count.checked_sub(gap) {
            Some(used) => {
                used == count / 7 * 7 && result == Some((inline_extent(used), inline_extent(gap)))
            },
            None => false,
        }
    } else {
        result.is_none()
    };
    kani::assert(exact, "jlreq-law-assertion:only-whole-cells-fit-the-column");
    kani::cover!(
        count == 306 && size == 7,
        "jlreq-law-branch:five-point-inset"
    );
    kani::cover!(count == 315 && size == 7, "jlreq-law-branch:no-inset");
    kani::cover!(count == 6 && size == 7, "jlreq-law-branch:too-narrow");
    kani::cover!(size < 0, "jlreq-law-branch:negative-size");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn two_columns_group_into_recto_and_verso_pairs() {
    use super::{PageGrid, WritingMode};
    let ordinal: usize = kani::any();
    let vertical: bool = kani::any();
    let mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let result = PageGrid::new(8, 3, 2, 2)
        .expect("fixed grid")
        .position(mode, ordinal, 1);
    let expected_page = (ordinal >> 1) + 1;
    let odd = ordinal & 2 == 0;
    kani::assert(
        result.is_some_and(|p| {
            p.page() == expected_page
                && p.is_left() == (odd == vertical)
                && p.column() == i32::from(ordinal & 1 == 1)
                && p.spread() == expected_page >> 1
        }),
        "jlreq-law-assertion:pair-pages-after-the-recto",
    );
    let single = PageGrid::new(1, 1, 1, 1).expect("single cell");
    kani::assert(
        single.position(mode, ordinal, 0).is_none() == (ordinal == usize::MAX),
        "jlreq-law-assertion:no-page-number-wrap",
    );
    kani::cover!(ordinal == 0 && vertical, "jlreq-law-branch:first-left");
    kani::cover!(ordinal == 3 && !vertical, "jlreq-law-branch:second-left");
    kani::cover!(
        ordinal == usize::MAX,
        "jlreq-law-branch:unrepresentable-page"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn grid_origin_uses_the_end_of_the_indexed_cell() {
    let body = inline_extent(kani::any());
    let gap = inline_extent(kani::any());
    let index: i32 = kani::any();
    let count: i32 = kani::any();
    let origin = body.grid_origin(index, count, gap);
    let target = if index >= 0 && index < count {
        body.grid_span(index + 1, gap)
            .and_then(|end| end.checked_sub(body))
    } else {
        None
    };
    kani::assert(
        origin.map(|start| InlineOffset::zero().extent_to(start)) == target,
        "jlreq-law-assertion:origin-is-the-end-less-one-cell",
    );
    kani::cover!(
        index == 0 && origin == Some(InlineOffset::zero()) && gap == inline_extent(i32::MAX),
        "jlreq-law-branch:no-leading-gap"
    );
    kani::cover!(index == count && index > 0, "jlreq-law-branch:past-the-end");
    kani::cover!(
        target == Some(inline_extent(40)) && index == 1,
        "jlreq-law-branch:second-column"
    );
    kani::cover!(true, "jlreq-law-reached");
}
