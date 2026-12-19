// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[kani::proof]
#[kani::unwind(5)]
fn a_prefix_adds_two_unrestricted_partition_sizes() {
    let a: u64 = kani::any();
    let b: u64 = kani::any();
    let n: usize = kani::any();
    let partition = super::Milestones {
        counts: vec![a, b],
        current: 2,
    };
    let count = partition.through(n);
    let expected = match n {
        0 => 0,
        1 => u128::from(a),
        _ => u128::from(a) + u128::from(b),
    };
    kani::assert(count == expected, "jlreq-law-assertion:prefix-count");
    kani::cover!(n == 0 && a != 0, "jlreq-law-branch:empty");
    kani::cover!(n == 1 && b != 0, "jlreq-law-branch:first");
    kani::cover!(
        n == 2 && count > u128::from(u64::MAX),
        "jlreq-law-branch:wide-total"
    );
    kani::cover!(n == usize::MAX && b != 0, "jlreq-law-branch:whole");
    kani::cover!(true, "jlreq-law-reached");
}
