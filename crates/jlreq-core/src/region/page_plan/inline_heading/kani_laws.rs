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
