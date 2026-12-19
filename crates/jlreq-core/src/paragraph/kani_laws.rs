// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::vec;

use super::{BoundaryRule, Break, automatic_boundary_allowed, merge_automatic_breaks};

#[kani::proof]
#[kani::unwind(5)]
fn tab_eligibility_requires_every_started_lane_to_have_ended() {
    let [first, second, third]: [usize; 3] = kani::any();
    let ends = [first, second, third];
    let mut outside = super::outside_lanes(&ends);
    let at_start = outside.next();
    let at_middle = outside.next();
    let at_end = outside.next();
    kani::assert(at_start == Some(first == 0), "jlreq-law-assertion:start");
    kani::assert(
        at_middle == Some(first <= 1 && second <= 1),
        "jlreq-law-assertion:middle",
    );
    kani::assert(
        at_end == Some(first <= 2 && second <= 2 && third <= 2),
        "jlreq-law-assertion:end",
    );
    kani::assert(outside.next().is_none(), "jlreq-law-assertion:count");
    kani::cover!(
        first == 3 && second == 2 && third == 0 && at_end == Some(false),
        "jlreq-law-branch:nested"
    );
    kani::cover!(
        first == 1 && second == 2 && third == 0 && at_end == Some(true),
        "jlreq-law-branch:adjacent"
    );
    kani::cover!(
        first == 0 && second == 0 && third == 0 && at_start == Some(true),
        "jlreq-law-branch:empty"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(5)]
fn stop_bounds_precede_repeated_positions() {
    use super::{InputErrorCode, TabAlignment, TabStop, validate_tab_stops};

    let [measure, left, right]: [i32; 3] = kani::any();
    kani::assume(measure > 0 && left > 0 && right > 0);
    let mut stops = [left, right].map(|value| TabStop {
        position: crate::axis::inline_extent(value),
        alignment: TabAlignment::Start,
    });
    let actual = validate_tab_stops(crate::axis::inline_extent(measure), &mut stops)
        .map_err(|error| error.code());
    let expected = if left.max(right) >= measure {
        Err(InputErrorCode::TabStopOutsideLine)
    } else if left == right {
        Err(InputErrorCode::DuplicateTabStop)
    } else {
        Ok(())
    };
    kani::assert(actual == expected, "jlreq-law-assertion:first-error");
    kani::cover!(left == right && left == measure, "jlreq-law-branch:both");
    kani::cover!(left == right && left < measure, "jlreq-law-branch:equal");
    kani::cover!(
        right < left && left < measure,
        "jlreq-law-branch:descending"
    );
    kani::cover!(
        left < measure && right > measure,
        "jlreq-law-branch:outside"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn automatic_candidates_require_a_noninitial_unblocked_nonlane_boundary() {
    let offset: usize = kani::any();
    let blocked_index: Option<usize> = kani::any();
    let declared_index: Option<usize> = kani::any();
    let blocked_value: bool = kani::any();
    let declared_value: bool = kani::any();
    let blocked = BoundaryRule::at(&[blocked_value], blocked_index);
    let declared_split = BoundaryRule::at(&[declared_value], declared_index);
    let admitted = automatic_boundary_allowed(offset, blocked, declared_split);
    let expected = offset != 0
        && blocked_index == Some(0)
        && declared_index == Some(0)
        && !blocked_value
        && !declared_value;
    kani::assert(
        admitted == expected,
        "jlreq-law-assertion:automatic-candidate-eligibility",
    );
    kani::cover!(admitted, "jlreq-law-branch:admitted");
    kani::cover!(offset == 0, "jlreq-law-branch:initial-boundary");
    kani::cover!(
        blocked == BoundaryRule::Blocked,
        "jlreq-law-branch:indivisible-boundary"
    );
    kani::cover!(
        declared_split == BoundaryRule::Blocked,
        "jlreq-law-branch:declared-lane-boundary"
    );
    kani::cover!(
        blocked == BoundaryRule::Missing,
        "jlreq-law-branch:absent-boundary"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(5)]
fn automatic_merge_preserves_explicit_strength_and_unique_order() {
    let stated: usize = kani::any();
    let first: usize = kani::any();
    let second: usize = kani::any();
    let explicit = if kani::any() {
        Break::mandatory(stated)
    } else {
        Break::discretionary(stated)
    };
    let mut breaks = vec![explicit];
    merge_automatic_breaks(&mut breaks, vec![first, second]);
    kani::assert(
        breaks.contains(&explicit),
        "jlreq-law-assertion:explicit-strength-survives",
    );
    kani::assert(
        breaks.iter().any(|entry| entry.offset() == first)
            && breaks.iter().any(|entry| entry.offset() == second),
        "jlreq-law-assertion:automatic-offsets-survive",
    );
    kani::assert(
        breaks
            .windows(2)
            .all(|pair| pair[0].offset() < pair[1].offset()),
        "jlreq-law-assertion:merged-offsets-are-unique-and-ordered",
    );
    kani::assert(
        breaks.iter().all(|entry| {
            entry.offset() == stated || entry.offset() == first || entry.offset() == second
        }),
        "jlreq-law-assertion:no-invented-offset",
    );
    kani::cover!(
        first == stated && second == stated,
        "jlreq-law-branch:all-duplicate"
    );
    kani::cover!(
        first < stated && stated < second,
        "jlreq-law-branch:explicit-between-automatic"
    );
    kani::cover!(
        explicit.is_discretionary(),
        "jlreq-law-branch:explicit-discretionary"
    );
    kani::cover!(
        explicit.is_mandatory(),
        "jlreq-law-branch:explicit-mandatory"
    );
    kani::cover!(true, "jlreq-law-reached");
}
