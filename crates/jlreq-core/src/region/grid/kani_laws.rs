// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::{InlineOffset, inline_extent};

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
