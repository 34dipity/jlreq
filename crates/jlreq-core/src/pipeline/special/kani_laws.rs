// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::WarichuDivision;

fn division() -> WarichuDivision {
    let first = kani::any::<i32>();
    let second = kani::any::<i32>();
    kani::assume(first >= 0 && second >= 0);
    WarichuDivision {
        permitted: kani::any(),
        first,
        second,
    }
}

// Use the tiers of Jlreq.LineComposition and an exact difference in wider units.
fn tier(d: WarichuDivision) -> u8 {
    match (d.permitted, d.second <= d.first) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (false, false) => 3,
    }
}

fn gap(d: WarichuDivision) -> u64 {
    i64::from(d.first).abs_diff(i64::from(d.second))
}

#[kani::proof]
#[kani::unwind(4)]
fn warichu_split_matches_legal_ordered_nearest_choice() {
    let earlier = division();
    let later = division();
    let take = later.improves(earlier);
    let equal_tier = tier(later) == tier(earlier);
    kani::assert(
        earlier.permitted == later.permitted || take == later.permitted,
        "jlreq-law-assertion:warichu-legality",
    );
    let ordered = later.second <= later.first;
    kani::assert(
        earlier.permitted != later.permitted
            || ordered == (earlier.second <= earlier.first)
            || take == ordered,
        "jlreq-law-assertion:warichu-length",
    );
    kani::assert(
        !equal_tier || take == (gap(later) < gap(earlier)),
        "jlreq-law-assertion:warichu-nearest",
    );
    kani::cover!(
        !earlier.permitted && later.permitted && gap(earlier) == 0 && take,
        "jlreq-law-branch:warichu-reject-prohibited-midpoint"
    );
    kani::cover!(
        tier(earlier) == 1 && tier(later) == 0 && gap(later) > gap(earlier) && take,
        "jlreq-law-branch:warichu-no-longer-second-line"
    );
    kani::cover!(
        equal_tier && earlier.first == i32::MAX && earlier.second == 0 && take,
        "jlreq-law-branch:warichu-largest-gap"
    );
    kani::cover!(
        equal_tier && gap(earlier) == gap(later) && !take,
        "jlreq-law-branch:warichu-earliest-tie"
    );
    kani::cover!(true, "jlreq-law-reached");
}
