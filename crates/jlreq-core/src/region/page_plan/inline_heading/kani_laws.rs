// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{InlineHeading, inline_extent};

#[kani::proof]
fn run_in_clearance_leaves_positive_body_space_without_overflow() {
    let span: i32 = kani::any();
    let em: i32 = kani::any();
    let title: i32 = kani::any();
    let gap: i32 = kani::any();
    let explicit: bool = kani::any();
    kani::assume(span > 0 && em > 0 && title >= 0);
    let choice = InlineHeading::run_in();
    let configured = if explicit {
        choice.with_gap(inline_extent(gap))
    } else {
        Ok(choice)
    };
    let space = if explicit { gap } else { em };
    let occupied = i64::from(title) + i64::from(space);
    kani::assert(
        configured.is_ok() == (space >= 0),
        "jlreq-law-assertion:nonnegative-inline-gap",
    );
    let offset = match configured {
        Ok(h) => h.prefix(inline_extent(em), inline_extent(title), inline_extent(span)),
        Err(_) => None,
    };
    kani::assert(
        offset.is_some() == (space >= 0 && occupied < i64::from(span)),
        "jlreq-law-assertion:positive-run-in-remainder",
    );
    kani::assert(
        offset.is_none_or(|n| i32::try_from(occupied).is_ok_and(|total| inline_extent(total) == n)),
        "jlreq-law-assertion:checked-run-in-advance",
    );
    kani::cover!(explicit && space < 0, "jlreq-law-branch:negative-gap");
    kani::cover!(
        explicit && gap == 0 && offset.is_some(),
        "jlreq-law-branch:flush"
    );
    kani::cover!(
        !explicit && occupied + 1 == i64::from(span),
        "jlreq-law-branch:last-unit"
    );
    kani::cover!(occupied == i64::from(span), "jlreq-law-branch:no-body");
    kani::cover!(
        occupied > i64::from(i32::MAX),
        "jlreq-law-branch:prefix-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn shared_headings_keep_the_reserved_depth_and_checked_end() {
    use crate::axis::{InlineOffset, block_extent};
    let (prefix, title, base) = kani::any::<(i32, i32, i32)>();
    kani::assume(prefix >= 0 && title > 0 && base > 0);
    let start = InlineOffset::zero().advanced_by(inline_extent(prefix));
    let answer = InlineHeading::metrics(start, inline_extent(title), block_extent(base));
    let total = i64::from(prefix) + i64::from(title);
    let expected = match i32::try_from(total) {
        Ok(n) => Some((inline_extent(n), block_extent(base))),
        Err(_) => None,
    };
    kani::assert(
        answer == expected,
        "jlreq-law-assertion:shared-heading-reservation",
    );
    kani::cover!(
        prefix > 0 && answer.is_some(),
        "jlreq-law-branch:inset-title"
    );
    kani::cover!(
        prefix == 0 && answer.is_some(),
        "jlreq-law-branch:flush-title"
    );
    kani::cover!(answer.is_none(), "jlreq-law-branch:overwide-title");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_cut_in_row_count_includes_twenty_one_in_the_last_group() {
    let count: usize = kani::any();
    let rows = InlineHeading::cut_in().row_count(count);
    kani::assert(
        rows == 1 + usize::from(count >= 7) + usize::from(count >= 21),
        "jlreq-law-assertion:cut-in-row-count",
    );
    kani::assert(
        InlineHeading::run_in().row_count(count) == 1,
        "jlreq-law-assertion:single-run-in-row",
    );
    kani::cover!(count == 6, "jlreq-law-branch:six");
    kani::cover!(count == 7, "jlreq-law-branch:seven");
    kani::cover!(count == 20, "jlreq-law-branch:twenty");
    kani::cover!(count == 21, "jlreq-law-branch:twenty-one");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn cut_in_rounding_reserves_the_least_number_of_whole_cells() {
    use crate::axis::block_extent;
    let title: i32 = kani::any();
    kani::assume((0..=252).contains(&title));
    let shape = super::InlineShape {
        heading: InlineHeading::cut_in(),
        cell: block_extent(16),
        rows: 2,
    };
    let actual = shape.clearance(inline_extent(18), inline_extent(title), inline_extent(252));
    let reserved = ((title + 44) / 18) * 18;
    kani::assert(
        actual.is_some() == (reserved < 252),
        "jlreq-law-assertion:cut-in-positive-measure",
    );
    kani::assert(
        actual.is_none_or(|(n, i, g)| {
            n == inline_extent(reserved) && i == inline_extent(9) && g == block_extent(4)
        }),
        "jlreq-law-assertion:cut-in-clearance",
    );
    kani::cover!(
        title == 80 && actual.is_some(),
        "jlreq-law-branch:cut-in-figure"
    );
    kani::cover!(
        title == 81 && actual.is_some(),
        "jlreq-law-branch:cut-in-full-em"
    );
    kani::cover!(
        title == 207 && actual.is_some(),
        "jlreq-law-branch:cut-in-last-cell"
    );
    kani::cover!(
        title == 208 && actual.is_none(),
        "jlreq-law-branch:cut-in-no-room"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_optional_cut_in_exception_uses_exactly_two_free_slots() {
    let rows: usize = kani::any();
    let remaining: i32 = kani::any();
    let short: bool = kani::any();
    let title = InlineHeading::cut_in();
    let configured = if short {
        title.with_compact_foot().expect("cut-in")
    } else {
        title
    };
    let span = configured.slots(rows, remaining);
    kani::assert(
        (span <= remaining)
            == (remaining >= 3 || (remaining == 2 && (rows == 1 || short && rows == 2))),
        "jlreq-law-assertion:cut-in-fit",
    );
    kani::assert(
        (span == 2) == (rows == 1 || (rows == 2 && short && remaining == 2)),
        "jlreq-law-assertion:compact-exception",
    );
    kani::cover!(
        span == 2 && remaining == 2 && rows == 2,
        "jlreq-law-branch:compact"
    );
    kani::cover!(
        span == 3 && remaining == 2 && rows == 2,
        "jlreq-law-branch:move"
    );
    kani::cover!(
        span == 3 && remaining == 3 && rows == 2 && short,
        "jlreq-law-branch:regular"
    );
    kani::cover!(
        span == 3 && remaining == 2 && rows == 3 && short,
        "jlreq-law-branch:too-many-rows"
    );
    kani::cover!(true, "jlreq-law-reached");
}
