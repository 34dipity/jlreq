// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Illustration, IllustrationPosition, PageGrid, Size};
use crate::axis::{block_extent, inline_extent};

#[kani::proof]
fn column_foot_includes_twice_the_overflow() {
    let depth: i32 = kani::any();
    let room: i32 = kani::any();
    kani::assume(depth > 0);
    let size = Size::new(inline_extent(1), block_extent(depth)).expect("positive depth");
    let page = PageGrid::new(i32::MAX, 1, 1, 1).expect("largest column");
    let result = Illustration::new(size).position(page, block_extent(room));
    let excess = i64::from(depth) - i64::from(room);
    let fit = i64::from(room) >= 2 * excess;
    let correct = match result {
        None => room < 0,
        Some(IllustrationPosition::AfterReference) => room >= depth,
        Some(IllustrationPosition::ColumnFoot) => room < depth && fit,
        Some(IllustrationPosition::NextColumn) => room >= 0 && room < depth && !fit,
    };
    kani::assert(
        correct,
        "jlreq-law-assertion:relative-placement-respects-both-sides-of-the-threshold",
    );
    kani::cover!(room < 0, "jlreq-law-branch:negative");
    kani::cover!(room == depth, "jlreq-law-branch:exact");
    kani::cover!(i64::from(room) == 2 * excess, "jlreq-law-branch:equal");
    kani::cover!(i64::from(room) + 1 == 2 * excess, "jlreq-law-branch:defer");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn a_weighted_length_is_the_exact_wide_product() {
    let length: i32 = kani::any();
    let factor: i32 = kani::any();
    let result = block_extent(length).weighted(factor);
    let expected = i64::from(length) * i64::from(factor);
    kani::assert(
        result == Some(crate::axis::WideExtent::from_wide(expected)),
        "jlreq-law-assertion:each-product-fits",
    );
    kani::cover!(
        length == i32::MAX && factor == i32::MAX,
        "jlreq-law-branch:largest"
    );
    kani::cover!(
        length == i32::MIN && factor == i32::MIN,
        "jlreq-law-branch:smallest"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn positive_weights_compare_without_narrowing() {
    let inside: i32 = kani::any();
    let outside: i32 = kani::any();
    let room: i32 = kani::any();
    let size = Size::new(inline_extent(1), block_extent(i32::MAX)).expect("full column");
    let page = PageGrid::new(i32::MAX, 1, 1, 1).expect("largest column");
    let model = Illustration::new(size).with_weight(inside, outside);
    kani::assume((0..i32::MAX).contains(&room));
    let correct = match model {
        Err(_) => inside <= 0 || outside <= 0,
        Ok(item) => {
            let a = i64::from(room) * i64::from(outside);
            let b = i64::from(i32::MAX - room) * i64::from(inside);
            let expected = if a >= b {
                IllustrationPosition::ColumnFoot
            } else {
                IllustrationPosition::NextColumn
            };
            inside > 0 && outside > 0 && item.position(page, block_extent(room)) == Some(expected)
        },
    };
    kani::assert(
        correct,
        "jlreq-law-assertion:weighted-comparison-fits-a-signed-wide-product",
    );
    kani::cover!(inside <= 0, "jlreq-law-branch:invalid-inside");
    kani::cover!(
        inside > 0 && outside == 0,
        "jlreq-law-branch:invalid-outside"
    );
    kani::cover!(
        inside == i32::MAX && outside == i32::MAX && room > 1,
        "jlreq-law-branch:wide"
    );
    kani::cover!(true, "jlreq-law-reached");
}
