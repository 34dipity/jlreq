// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Margins, PageLabels, PagePoint, Size, block_extent, inline_extent};

#[kani::proof]
fn outer_edges_use_exact_checked_coordinates() {
    let w: i32 = kani::any();
    let h: i32 = kani::any();
    let margin: i32 = kani::any();
    let inset: i32 = kani::any();
    let advance: i32 = kani::any();
    let depth: i32 = kani::any();
    let top: bool = kani::any();
    let left: bool = kani::any();
    kani::assume(w > 0 && h > 0 && margin > 0 && inset >= 0 && advance > 0 && depth > 0);
    let margins = Margins {
        inline: inline_extent(w),
        block: block_extent(h),
        gap: block_extent(margin),
        inset: inline_extent(inset),
        left,
    };
    let size = Size::new(inline_extent(advance), block_extent(depth)).expect("positive size");
    let placed = margins.horizontal(size, top).map(PagePoint::coordinates);
    let other = i64::from(w) - i64::from(inset) - i64::from(advance);
    let across = if left { i64::from(inset) } else { other };
    let down = if top {
        -i64::from(margin) - i64::from(depth)
    } else {
        i64::from(h) + i64::from(margin)
    };
    let fits =
        other >= 0 && down >= i64::from(i32::MIN) && down + i64::from(depth) <= i64::from(i32::MAX);
    kani::assert(
        placed.is_some() == fits,
        "jlreq-law-assertion:both-label-edges-representable",
    );
    kani::assert(
        placed.is_none_or(|(a, b)| i64::from(a) == across && i64::from(b) == down),
        "jlreq-law-assertion:physical-outer-edge",
    );
    kani::cover!(fits && top && left, "jlreq-law-branch:left-head");
    kani::cover!(fits && !top && !left, "jlreq-law-branch:right-number");
    kani::cover!(
        fits && down == i64::from(i32::MIN),
        "jlreq-law-branch:negative-bound"
    );
    kani::cover!(other < 0, "jlreq-law-branch:too-wide");
    kani::cover!(
        other >= 0 && down + i64::from(depth) > i64::from(i32::MAX),
        "jlreq-law-branch:bottom-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn clearance_meets_the_writing_mode_minimum() {
    let em: i32 = kani::any();
    kani::assume(em > 0);
    let vertical: bool = kani::any();
    let gap: i32 = kani::any();
    let labels = PageLabels::new(None, None);
    let default = labels.clearance(vertical, block_extent(em));
    let amount = if vertical {
        i64::from(em)
    } else {
        (3 * i64::from(em) + 1) / 2
    };
    let expected = i32::try_from(amount).map(block_extent);
    kani::assert(
        matches!((default, expected), (None, Err(_)))
            || matches!((default,expected),(Some(a),Ok(b)) if a==b),
        "jlreq-law-assertion:default-clearance-rounds-up",
    );
    let custom = labels
        .with_gap(block_extent(gap))
        .clearance(vertical, block_extent(em));
    kani::assert(
        custom == (if vertical { gap >= em } else { gap > em }).then_some(block_extent(gap)),
        "jlreq-law-assertion:minimum-clearance",
    );
    kani::cover!(vertical && gap == em, "jlreq-law-branch:one-em");
    kani::cover!(!vertical && gap == em, "jlreq-law-branch:parallel-modes");
    kani::cover!(
        !vertical && gap > em && em % 2 == 1,
        "jlreq-law-branch:odd-em"
    );
    kani::cover!(default.is_none(), "jlreq-law-branch:large-em");
    kani::cover!(true, "jlreq-law-reached");
}
