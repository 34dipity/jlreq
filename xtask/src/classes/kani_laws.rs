// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[kani::proof]
fn range_counts_match_wide_inclusive_lengths() {
    let covered: u32 = kani::any();
    let first: u32 = kani::any();
    let last: u32 = kani::any();
    let total = super::include_range(covered, first, last);
    let exact = match total {
        Some(n) => {
            first <= last
                && u64::from(n) + u64::from(first) == u64::from(covered) + u64::from(last) + 1
        },
        None => {
            first > last
                || u64::from(u32::MAX) + u64::from(first) < u64::from(covered) + u64::from(last) + 1
        },
    };
    kani::assert(exact, "jlreq-law-assertion:inclusive-length");
    kani::cover!(total == Some(u32::MAX), "jlreq-law-branch:last-count");
    kani::cover!(
        covered > 0 && first < last && total.is_none(),
        "jlreq-law-branch:overflow"
    );
    kani::cover!(first > last && total.is_none(), "jlreq-law-branch:reversed");
    kani::cover!(true, "jlreq-law-reached");
}
