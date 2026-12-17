// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check membership and effective metrics for equal, nested and crossing ranges.

use std::ops::Range;

type Member = (Range<usize>, i32);

fn same_members(expected: &[Member], actual: &[Member]) -> bool {
    expected.len() == actual.len()
        && expected
            .iter()
            .zip(actual)
            .all(|(left, right)| left.1 == right.1)
}

#[test]
fn duplicate_members_cannot_hide_omissions_at_equal_width() {
    let expected = [(0..1, 8), (1..2, 8)];
    let repeated = [(0..1, 8), (0..1, 8)];
    assert!(!same_members(&expected, &repeated), "duplicated 0..1");
    assert!(!same_members(&[(0..1, 8)], &[(0..1, 17)]), "lost formula");
    assert!(
        !same_members(&[(0..1, 17)], &[(0..1, 8)]),
        "invented formula"
    );
}
