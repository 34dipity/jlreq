// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::moved;

#[kani::proof]
fn deleting_source_preserves_the_width_of_every_surviving_range() {
    let a = kani::any::<usize>();
    let b = kani::any::<usize>();
    let start = kani::any::<usize>();
    let end = kani::any::<usize>();
    kani::assume(a < b && start < end);
    let source = a..b;
    let cut = start..end;
    let result = moved(&source, &cut);
    kani::assert(
        result.is_some() == (b <= start || a >= end),
        "jlreq-law-assertion:only-disjoint-ranges-survive",
    );
    if let Some(kept) = result {
        kani::assert(
            kept.len() == source.len(),
            "jlreq-law-assertion:survivor-keeps-width",
        );
        kani::assert(
            if b <= start {
                kept == source
            } else {
                kept.start + (end - start) == a && kept.end + (end - start) == b
            },
            "jlreq-law-assertion:recover-both-original-offsets",
        );
    }
    kani::cover!(b == start, "jlreq-law-branch:before-cut");
    kani::cover!(a == end && b == usize::MAX, "jlreq-law-branch:after-cut");
    kani::cover!(a < start && b > end, "jlreq-law-branch:spans-cut");
    kani::cover!(start <= a && b <= end, "jlreq-law-branch:inside-cut");
    kani::cover!(true, "jlreq-law-reached");
}
