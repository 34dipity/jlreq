// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::ops::Range;

use super::validate_clusters;
use crate::model::{Cluster, Frame, ShapedText, Size};

const SOURCE_CHOICE_MASK: u8 = 7;
const TWO_ASCII_SOURCE: u8 = 2;
const THREE_ASCII_SOURCE: u8 = 3;
const FOUR_ASCII_SOURCE: u8 = 4;
const ONE_MULTIBYTE_SOURCE: u8 = 5;
const ASCII_THEN_MULTIBYTE_SOURCE: u8 = 6;
const MAX_CLUSTER_COUNT: usize = 3;
const TWO_CLUSTER_COUNT: usize = 2;
const CLUSTER_COUNT_MASK: u8 = 3;
const OFFSET_MASK: u8 = 7;

fn source(choice: u8) -> &'static str {
    match choice & SOURCE_CHOICE_MASK {
        0 => "",
        1 => "a",
        TWO_ASCII_SOURCE => "aa",
        THREE_ASCII_SOURCE => "aaa",
        FOUR_ASCII_SOURCE => "aaaa",
        ONE_MULTIBYTE_SOURCE => "あ",
        ASCII_THEN_MULTIBYTE_SOURCE => "aあ",
        _ => "あa",
    }
}

fn next_boundary(source: &str, cursor: usize, range: &Range<usize>) -> Option<usize> {
    if range.start == cursor
        && range.start < range.end
        && range.end <= source.len()
        && source.is_char_boundary(range.start)
        && source.is_char_boundary(range.end)
    {
        Some(range.end)
    } else {
        None
    }
}

fn partitions(
    source: &str,
    first: &Range<usize>,
    second: &Range<usize>,
    third: &Range<usize>,
    count: usize,
) -> bool {
    let end = match count {
        0 => Some(0),
        1 => next_boundary(source, 0, first),
        TWO_CLUSTER_COUNT => {
            next_boundary(source, 0, first).and_then(|cursor| next_boundary(source, cursor, second))
        },
        MAX_CLUSTER_COUNT => next_boundary(source, 0, first)
            .and_then(|cursor| next_boundary(source, cursor, second))
            .and_then(|cursor| next_boundary(source, cursor, third)),
        _ => None,
    };
    end == Some(source.len())
}

#[kani::proof]
#[kani::unwind(6)]
fn shaped_text_validation_accepts_exactly_ordered_utf8_partitions() {
    let source_choice = kani::any::<u8>();
    let source = source(source_choice);
    let count = usize::from(kani::any::<u8>() & CLUSTER_COUNT_MASK);
    let first_start = usize::from(kani::any::<u8>() & OFFSET_MASK);
    let first_end = usize::from(kani::any::<u8>() & OFFSET_MASK);
    let second_start = usize::from(kani::any::<u8>() & OFFSET_MASK);
    let second_end = usize::from(kani::any::<u8>() & OFFSET_MASK);
    let third_start = usize::from(kani::any::<u8>() & OFFSET_MASK);
    let third_end = usize::from(kani::any::<u8>() & OFFSET_MASK);
    let first = first_start..first_end;
    let second = second_start..second_end;
    let third = third_start..third_end;
    let expected = partitions(source, &first, &second, &third, count);
    let clusters = [
        Cluster::new(first, crate::axis::inline_extent(0)),
        Cluster::new(second, crate::axis::inline_extent(0)),
        Cluster::new(third, crate::axis::inline_extent(0)),
    ];
    let accepted = validate_clusters(source, Frame::Proportional, &clusters[..count]).is_ok();

    kani::assert(
        accepted == expected,
        "jlreq-law-assertion:shaped-text-validates-exactly-utf8-partitions",
    );
    kani::cover!(accepted, "jlreq-law-branch:shaped-text-validation-accepted");
    kani::cover!(
        !accepted,
        "jlreq-law-branch:shaped-text-validation-rejected"
    );
    kani::cover!(
        source_choice & SOURCE_CHOICE_MASK == 0 && count == 0 && accepted,
        "jlreq-law-branch:empty-source-partition"
    );
    kani::cover!(
        source_choice & SOURCE_CHOICE_MASK == THREE_ASCII_SOURCE
            && count == MAX_CLUSTER_COUNT
            && first_start == 0
            && first_end == 1
            && second_start == 1
            && second_end == 2
            && third_start == 2
            && third_end == 3
            && accepted,
        "jlreq-law-branch:three-cluster-partition"
    );
    kani::cover!(
        source_choice & 7 == 5 && count == 1 && first_start == 0 && first_end == 1 && !accepted,
        "jlreq-law-branch:split-utf8-code-point"
    );
    kani::cover!(
        source_choice & 7 == 2
            && count == 2
            && first_start == 0
            && first_end == 2
            && second_start == 1
            && second_end == 2
            && !accepted,
        "jlreq-law-branch:overlapping-clusters"
    );
    kani::cover!(
        source_choice & 7 == 3
            && count == 2
            && first_start == 0
            && first_end == 1
            && second_start == 2
            && second_end == 3
            && !accepted,
        "jlreq-law-branch:uncovered-text"
    );
    kani::cover!(
        source_choice & 7 == 1 && count == 1 && first_start == 0 && first_end == 2 && !accepted,
        "jlreq-law-branch:cluster-past-source"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn shaped_text_constructor_owns_validated_parts() {
    let Ok(size) = Size::square(1) else {
        return;
    };
    let empty = ShapedText::new("", size, Frame::Proportional, []).is_ok();
    let accepted = ShapedText::new(
        "aaaa",
        size,
        Frame::Proportional,
        [
            Cluster::new(0..2, crate::axis::inline_extent(0)),
            Cluster::new(2..3, crate::axis::inline_extent(0)),
            Cluster::new(3..4, crate::axis::inline_extent(0)),
        ],
    )
    .is_ok();
    let rejected = ShapedText::new(
        "あ",
        size,
        Frame::Proportional,
        [
            Cluster::new(0..1, crate::axis::inline_extent(0)),
            Cluster::new(1..2, crate::axis::inline_extent(0)),
            Cluster::new(2..3, crate::axis::inline_extent(0)),
        ],
    )
    .is_err();

    kani::assert(
        empty && accepted && rejected,
        "jlreq-law-assertion:shaped-text-constructor-owns-validation-outcomes",
    );
    kani::cover!(empty && accepted, "jlreq-law-branch:constructor-accepts");
    kani::cover!(rejected, "jlreq-law-branch:constructor-rejects");
    kani::cover!(true, "jlreq-law-reached");
}
