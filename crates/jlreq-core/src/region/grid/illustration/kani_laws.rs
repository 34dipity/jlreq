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
fn the_wrapped_strip_holds_whole_cells_and_preserves_the_gap() {
    let units: i32 = kani::any();
    let inline = inline_extent(units);
    let gap: i32 = kani::any();
    let count: i32 = kani::any();
    kani::assume(inline.is_positive() && count > 0);
    let grid = PageGrid::new(9, 32, 20, 1).expect("positive");
    let item = Illustration::new(Size::new(inline, block_extent(36)).expect("positive"));
    let result = item.wrap_with(grid, inline_extent(gap), count);
    let available = 288_i64 - i64::from(units) - i64::from(gap);
    let n = available / 9;
    let exact = match result {
        Some((text, space)) => {
            gap >= 0
                && n >= i64::from(count)
                && n > 8
                && i32::try_from(9 * n).is_ok_and(|m| text == inline_extent(m))
                && i32::try_from(288 - i64::from(units) - 9 * n)
                    .is_ok_and(|r| space == inline_extent(r))
        },
        None => gap < 0 || n < i64::from(count) || n <= 8,
    };
    kani::assert(
        exact,
        "jlreq-law-assertion:fit-whole-text-cells-beside-a-figure",
    );
    kani::cover!(
        gap == 9 && inline == inline_extent(198) && count == 9 && result.is_some(),
        "jlreq-law-branch:nine-cells"
    );
    kani::cover!(
        gap == 9 && inline == inline_extent(199) && count == 1 && result.is_none(),
        "jlreq-law-branch:one-quarter"
    );
    kani::cover!(
        gap == 8 && inline == inline_extent(198) && count == 9 && result.is_some(),
        "jlreq-law-branch:extra-gap"
    );
    kani::cover!(
        gap == 9 && inline == inline_extent(198) && count == 10 && result.is_none(),
        "jlreq-law-branch:ten-needed"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn relative_bands_cover_their_space_and_displace_the_anchor_only_on_overflow() {
    let depth: u8 = kani::any();
    let mark: u8 = kani::any();
    kani::assume((1..=116).contains(&depth) && mark < 10);
    let n = usize::from(mark);
    let units = i32::from(depth);
    let page = PageGrid::new(8, 4, 10, 1)
        .expect("grid")
        .with_gaps(block_extent(4), inline_extent(0))
        .expect("gaps");
    let size = Size::new(inline_extent(16), block_extent(units)).expect("illustration");
    let band = super::Band::reserve(page, Illustration::new(size), n, 0).expect("fits");
    let room = if mark == 9 {
        0
    } else {
        104 - i32::from(mark) * 12
    };
    let cells = band.end - band.first;
    let fits = cells * 12 >= usize::from(depth) + 4 && (cells - 1) * 12 < usize::from(depth) + 4;
    let correct = match band.placement {
        IllustrationPosition::AfterReference => {
            units <= room && band.first == n + 1 && band.end <= 10
        },
        IllustrationPosition::ColumnFoot => {
            units > room && room >= 2 * (units - room) && band.end == 10 && band.first <= n
        },
        IllustrationPosition::NextColumn => {
            room < 2 * (units - room) && band.first == 10 && band.end <= 20
        },
    };
    kani::assert(
        fits && correct,
        "jlreq-law-assertion:one-reservation-preserves-the-physical-order",
    );
    kani::cover!(depth == 66 && mark == 5, "jlreq-law-branch:exact-ratio");
    kani::cover!(depth == 67 && mark == 5, "jlreq-law-branch:move");
    kani::cover!(depth == 44 && mark == 5, "jlreq-law-branch:just-fits");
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
