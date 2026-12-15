// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BodyFold, PageSlot};

#[kani::proof]
fn the_fold_before_a_heading_covers_each_source_line_once() {
    let count = usize::from(kani::any::<u8>());
    let index = usize::from(kani::any::<u8>());
    let fold = BodyFold {
        first: PageSlot {
            ordinal: 2,
            used: 3,
        },
        through: 5,
        count,
        rows: count.div_ceil(3),
    };
    let at = fold.line(index);
    kani::assert(
        at.is_some() == (index < count),
        "jlreq-law-assertion:fold-retains-exactly-the-prefix",
    );
    let heading = fold.heading().expect("at most 85 lines");
    kani::assert(
        heading.ordinal == 2 && usize::try_from(heading.used) == Ok(3 + (count + 2) / 3),
        "jlreq-law-assertion:heading-follows-the-longest-column",
    );
    if let Some(p) = at {
        let row = usize::try_from(p.used - 3).expect("nonnegative row");
        kani::assert(
            p.ordinal >= 2 && p.ordinal < 5 && p.used < heading.used,
            "jlreq-law-assertion:fold-stays-before-the-heading",
        );
        kani::assert(
            (p.ordinal - 2) * fold.rows + row == index,
            "jlreq-law-assertion:fold-recovers-source-order",
        );
        kani::cover!(
            count == 7 && index == 6 && p.ordinal == 4 && p.used == 3,
            "jlreq-law-branch:short-last-column"
        );
        kani::cover!(
            count == 255 && index == 254 && p.used == 87,
            "jlreq-law-branch:full-last-column"
        );
    }
    kani::cover!(count == 0 && at.is_none(), "jlreq-law-branch:empty-prefix");
    kani::cover!(true, "jlreq-law-reached");
}
