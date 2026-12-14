// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BlockHeading, PageCursor, PageGrid, WritingMode, block_extent};
use crate::axis::InlineExtent;

#[kani::proof]
fn only_the_single_vertical_verso_can_end_with_a_heading() {
    let vertical: bool = kani::any();
    let mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let multiple: bool = kani::any();
    let grid = PageGrid::new(8, 4, 5, if multiple { 2 } else { 1 }).expect("fixed grid");
    let slot: i32 = kani::any();
    let span: i32 = kani::any();
    let ordinal: usize = kani::any();
    let move_even: bool = kani::any();
    kani::assume((0..5).contains(&slot) && span > 0);
    let cursor = PageCursor {
        grid,
        mode,
        ordinal,
        slot,
    };
    let heading = BlockHeading {
        span,
        move_even,
        start: super::HeadingStart::Auto,
    };
    let end = i64::from(slot) + i64::from(span);
    let exception = vertical && !multiple && ordinal & 1 != 0 && !move_even;
    kani::assert(
        heading.fits(cursor) == (end < 5 || (end == 5 && exception)),
        "jlreq-law-assertion:only-a-vertical-verso-can-end-with-the-heading",
    );
    kani::cover!(
        slot == 2 && span == 3 && vertical && ordinal == 0,
        "jlreq-law-branch:odd-foot"
    );
    kani::cover!(
        slot == 2 && span == 3 && exception,
        "jlreq-law-branch:even-foot"
    );
    kani::cover!(
        end == 5 && move_even && vertical && ordinal == 1,
        "jlreq-law-branch:even-alternative"
    );
    kani::cover!(end > 5 && exception, "jlreq-law-branch:insufficient-space");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn forced_starts_choose_the_first_permitted_boundary() {
    use super::HeadingStart;
    let ordinal: u32 = kani::any();
    let slot: i32 = kani::any();
    kani::assume((0..=4).contains(&slot));
    let cursor = PageCursor {
        grid: PageGrid::new(8, 4, 4, 2).expect("two columns"),
        mode: if kani::any() {
            WritingMode::VerticalRl
        } else {
            WritingMode::HorizontalTb
        },
        ordinal: usize::try_from(ordinal).expect("wide index"),
        slot,
    };
    let first = cursor.ordinal + usize::from(slot > 0);
    let page = first + first % 2;
    let recto = if page % 4 == 0 { page } else { page + 2 };
    let verso = if page % 4 == 2 { page } else { page + 2 };
    let actual = |start| cursor.heading_start(start).map(|at| (at.ordinal, at.slot));
    kani::assert(
        actual(HeadingStart::Column) == Some((first, 0))
            && actual(HeadingStart::Page) == Some((page, 0))
            && actual(HeadingStart::Recto) == Some((recto, 0))
            && actual(HeadingStart::Verso) == Some((verso, 0))
            && actual(HeadingStart::Auto)
                == Some(if slot == 4 {
                    (first, 0)
                } else {
                    (cursor.ordinal, slot)
                }),
        "jlreq-law-assertion:each-start-selects-the-earliest-allowed-column",
    );
    kani::cover!(slot == 4 && ordinal == 1, "jlreq-law-branch:full-recto");
    kani::cover!(slot == 0 && ordinal == 2, "jlreq-law-branch:fresh-verso");
    kani::cover!(
        slot == 1 && ordinal == 0,
        "jlreq-law-branch:partial-first-column"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn a_heading_reservation_centers_both_measured_lines() {
    let a: i32 = kani::any();
    let b: i32 = kani::any();
    let actual = PageGrid::new(8, 4, 5, 1)
        .and_then(|grid| grid.with_gaps(block_extent(4), InlineExtent::zero()))
        .and_then(|grid| {
            BlockHeading::new(3)
                .map(|heading| heading.leading(grid, &[block_extent(a), block_extent(b)]))
        });
    let free = 32_i64 - i64::from(a) - i64::from(b) - 4;
    let valid = a > 0 && b > 0 && free >= 0;
    let agrees = match actual {
        Ok(Some(leading)) => valid && i32::try_from(free >> 1).map(block_extent) == Ok(leading),
        Ok(None) => !valid,
        Err(_) => false,
    };
    kani::assert(
        agrees,
        "jlreq-law-assertion:only-the-spare-half-precedes-both-lines",
    );
    kani::cover!(a == 8 && b == 11, "jlreq-law-branch:odd-spare-unit");
    kani::cover!(
        a == i32::MAX && b == i32::MAX,
        "jlreq-law-branch:oversized-heading"
    );
    kani::cover!(true, "jlreq-law-reached");
}
