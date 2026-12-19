// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Point, Rect, nearest_rect_index};
use crate::units::Fixed26_6;

const LIMIT: i32 = 1_i32 << 29_u32;
const COLUMN_LIMIT: i32 = 1_i32 << 28_u32;

fn bounded_rect() -> Rect {
    let [x, y, width, height]: [i32; 4] = kani::any();
    kani::assume((-LIMIT..=LIMIT).contains(&x));
    kani::assume((-LIMIT..=LIMIT).contains(&y));
    kani::assume((0_i32..=LIMIT).contains(&width));
    kani::assume((0_i32..=LIMIT).contains(&height));
    Rect::from_fixed(x, y, width, height)
}

fn add(left: Fixed26_6, right: Fixed26_6) -> Fixed26_6 {
    Fixed26_6::from_raw(left.raw() + right.raw())
}

fn sub(left: Fixed26_6, right: Fixed26_6) -> Fixed26_6 {
    Fixed26_6::from_raw(left.raw() - right.raw())
}

fn contains_rect(outer: Rect, inner: Rect) -> bool {
    let right = add(inner.x, inner.width);
    let bottom = add(inner.y, inner.height);
    [
        Point::from_components(inner.x, inner.y),
        Point::from_components(right, inner.y),
        Point::from_components(inner.x, bottom),
        Point::from_components(right, bottom),
    ]
    .into_iter()
    .all(|point| outer.contains(point))
}

#[kani::proof]
fn bounded_rect_union_is_a_join() {
    let left = bounded_rect();
    let right = bounded_rect();
    let union = left.union(right);

    kani::assert(
        union == right.union(left),
        "jlreq-law-assertion:rect-union-is-commutative",
    );
    kani::assert(
        left.union(left) == left,
        "jlreq-law-assertion:rect-union-is-idempotent",
    );
    kani::assert(
        contains_rect(union, left) && contains_rect(union, right),
        "jlreq-law-assertion:rect-union-contains-both-inputs",
    );
    kani::assert(
        union.width.raw() >= 0_i32 && union.height.raw() >= 0_i32,
        "jlreq-law-assertion:rect-union-has-non-negative-extents",
    );

    let left_right = add(left.x, left.width);
    let left_bottom = add(left.y, left.height);
    kani::assert(
        left.contains(Point::from_components(left.x, left.y))
            && left.contains(Point::from_components(left_right, left.y))
            && left.contains(Point::from_components(left.x, left_bottom))
            && left.contains(Point::from_components(left_right, left_bottom)),
        "jlreq-law-assertion:rect-contains-every-edge",
    );
    kani::assert(
        !left.contains(Point::from_components(sub(left.x, Fixed26_6::ONE), left.y))
            && !left.contains(Point::from_components(
                add(left_right, Fixed26_6::ONE),
                left.y,
            ))
            && !left.contains(Point::from_components(left.x, sub(left.y, Fixed26_6::ONE)))
            && !left.contains(Point::from_components(
                left.x,
                add(left_bottom, Fixed26_6::ONE),
            )),
        "jlreq-law-assertion:rect-excludes-the-first-subpixel-past-each-edge",
    );

    kani::cover!(
        left_right < right.x,
        "jlreq-law-branch:disjoint-rectangles-unite"
    );
    kani::cover!(
        left.width == Fixed26_6::ZERO && left.height == Fixed26_6::ZERO,
        "jlreq-law-branch:a-point-rectangle-unites"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn bounded_rect_union_is_associative() {
    let first = bounded_rect();
    let second = bounded_rect();
    let third = bounded_rect();

    kani::assert(
        first.union(second).union(third) == first.union(second.union(third)),
        "jlreq-law-assertion:rect-union-is-associative",
    );

    kani::cover!(
        first != second && second != third && first != third,
        "jlreq-law-branch:three-distinct-rectangles-unite"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn a_neighbor_column_uses_its_midpoint() {
    let [first_width, second_width, third_width]: [i32; 3] = kani::any();
    kani::assume((1_i32..=COLUMN_LIMIT).contains(&first_width));
    kani::assume((1_i32..=COLUMN_LIMIT).contains(&second_width));
    kani::assume((1_i32..=COLUMN_LIMIT).contains(&third_width));
    let second_right = -first_width;
    let third_right = second_right - second_width;
    let columns = [
        Rect::from_fixed(-first_width, 0_i32, first_width, 1_i32),
        Rect::from_fixed(second_right - second_width, 0_i32, second_width, 1_i32),
        Rect::from_fixed(third_right - third_width, 0_i32, third_width, 1_i32),
    ];
    let target: u8 = kani::any();
    kani::assume(target < 3_u8);
    let target_index = usize::from(target);
    let bounds = match target {
        0_u8 => columns[0],
        1_u8 => columns[1],
        _ => columns[2],
    };
    let midpoint = Point::from_components(add(bounds.x, bounds.width.half()), bounds.y);
    let remainder = Point::from_components(
        add(bounds.x, Fixed26_6::from_raw(bounds.width.raw() % 2_i32)),
        bounds.y,
    );
    let midpoint_line = nearest_rect_index(midpoint, columns);
    let remainder_line = nearest_rect_index(remainder, columns);

    kani::assert(
        midpoint_line == Some(target_index),
        "jlreq-law-assertion:the-midpoint-selects-the-target-column",
    );
    kani::assert(
        (remainder_line == Some(target_index)) == (bounds.width.raw() != 1_i32 || target == 0_u8),
        "jlreq-law-assertion:the-remainder-substitution-differs-exactly-at-a-one-subpixel-later-column",
    );

    kani::cover!(
        remainder_line != midpoint_line,
        "jlreq-law-branch:the-remainder-substitution-returns-to-the-previous-column"
    );
    kani::cover!(
        bounds.width.raw() > 1_i32 && remainder_line == midpoint_line,
        "jlreq-law-branch:wider-columns-hide-the-substitution"
    );
    kani::cover!(true, "jlreq-law-reached");
}
