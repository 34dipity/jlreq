// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BlockExtent, Inline, InlineExtent, InlineOffset, WideExtent, WideOffset, narrow};

#[kani::proof]
fn turned_members_and_cell_runs_preserve_their_declared_measures() {
    let length: i32 = kani::any();
    let cells: u16 = kani::any();
    let source = BlockExtent::from_units(length);
    let inline: InlineExtent = source.turned();
    let projected = super::segment_units(inline);
    let run: WideExtent<Inline> = inline.repeated(cells);
    let expected = i128::from(length) * i128::from(cells);
    kani::assert(projected == length, "jlreq-law-assertion:turn-keeps-value");
    kani::assert(
        i128::from(run.units()) == expected,
        "jlreq-law-assertion:wide-target",
    );
    kani::cover!(cells == 0 && run.units() == 0, "jlreq-law-branch:no-cells");
    kani::cover!(
        length == i32::MAX && cells == u16::MAX,
        "jlreq-law-branch:largest-target"
    );
    kani::cover!(
        length == i32::MIN && cells == u16::MAX,
        "jlreq-law-branch:least-target"
    );
    kani::cover!(
        cells == 1 && length > 0,
        "jlreq-law-branch:one-turned-member"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn wide_extent_clamps_match_exact_integer_arithmetic() {
    let first = kani::any::<i64>();
    let second = kani::any::<i64>();
    let left = WideExtent::<Inline>::from_wide(first);
    let right = WideExtent::<Inline>::from_wide(second);
    let exact_sum = i128::from(first) + i128::from(second);
    let exact_difference = i128::from(first) - i128::from(second);
    let lower = i128::from(i64::MIN);
    let upper = i128::from(i64::MAX);
    kani::assert(
        i128::from(left.clamped_add(right).units()) == exact_sum.clamp(lower, upper),
        "jlreq-law-assertion:wide-clamped-add-is-exact-bounded-sum",
    );
    kani::assert(
        i128::from(left.clamped_sub(right).units()) == exact_difference.clamp(lower, upper),
        "jlreq-law-assertion:wide-clamped-sub-is-exact-bounded-difference",
    );
    kani::cover!(exact_sum > upper, "jlreq-law-branch:wide-add-overflow");
    kani::cover!(exact_sum < lower, "jlreq-law-branch:wide-add-underflow");
    kani::cover!(
        exact_difference > upper,
        "jlreq-law-branch:wide-sub-overflow"
    );
    kani::cover!(
        exact_difference < lower,
        "jlreq-law-branch:wide-sub-underflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn is_ceiling_of_half(value: i32, half: i32) -> bool {
    const HALVES_PER_WHOLE: i64 = 2;
    let doubled = HALVES_PER_WHOLE * i64::from(half);
    let value = i64::from(value);
    doubled == value || doubled == value + 1_i64
}

#[kani::proof]
fn rounded_fractions_are_ceilings_for_non_negative_units() {
    let inline: i32 = kani::any();
    let block: i32 = kani::any();
    kani::assume(inline >= 0_i32 && block >= 0_i32);

    let inline_half = InlineExtent::from_units(inline).half_rounded_up();
    let block_half = BlockExtent::from_units(block).half_rounded_up();
    let inline_quarter = InlineExtent::from_units(inline).quarter_rounded_up();

    kani::assert(
        is_ceiling_of_half(inline, inline_half.units()),
        "jlreq-law-assertion:the-inline-half-is-the-ceiling",
    );
    kani::assert(
        is_ceiling_of_half(block, block_half.units()),
        "jlreq-law-assertion:the-block-half-is-the-ceiling",
    );
    let quarter = i64::from(inline_quarter.units()) * 4_i64;
    kani::assert(
        quarter >= i64::from(inline) && quarter - 4_i64 < i64::from(inline),
        "jlreq-law-assertion:the-inline-quarter-is-the-ceiling",
    );
    kani::cover!(inline == 0_i32, "jlreq-law-branch:zero-halves-to-zero");
    kani::cover!(
        inline.checked_rem(2_i32) == Some(1_i32),
        "jlreq-law-branch:an-odd-unit-rounds-up"
    );
    kani::cover!(
        inline.checked_rem(2_i32) == Some(0_i32) && inline > 0_i32,
        "jlreq-law-branch:an-even-unit-halves-exactly"
    );
    kani::cover!(
        inline == i32::MAX,
        "jlreq-law-branch:the-largest-unit-does-not-saturate"
    );
    kani::cover!(
        inline != block && inline_half.units() != block_half.units(),
        "jlreq-law-branch:the-axes-halve-independently"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn narrow_saturates_exactly_at_i32_boundaries() {
    let value = kani::any::<i64>();
    let narrowed = narrow(value);
    let expected = if value < i64::from(i32::MIN) {
        i32::MIN
    } else if value > i64::from(i32::MAX) {
        i32::MAX
    } else {
        match i32::try_from(value) {
            Ok(value) => value,
            Err(_) => return,
        }
    };
    kani::assert(
        narrowed == expected,
        "jlreq-law-assertion:narrow-saturates-exactly",
    );
    kani::cover!(value < i64::from(i32::MIN), "jlreq-law-branch:narrow-min");
    kani::cover!(value > i64::from(i32::MAX), "jlreq-law-branch:narrow-max");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn bounded_extent_addition_is_exact() {
    let left = kani::any::<i32>();
    let right = kani::any::<i32>();
    let bound = (1_i32 << 30) - 1_i32;
    kani::assume(i64::from(left).abs() <= i64::from(bound));
    kani::assume(i64::from(right).abs() <= i64::from(bound));
    let sum = InlineExtent::clamped_add(
        InlineExtent::from_units(left),
        InlineExtent::from_units(right),
    )
    .units();
    kani::assert(
        i64::from(sum) == i64::from(left) + i64::from(right),
        "jlreq-law-assertion:bounded-extent-addition-is-exact",
    );
    kani::cover!(
        left == bound && right == bound,
        "jlreq-law-branch:positive-bound"
    );
    kani::cover!(
        left == -bound && right == -bound,
        "jlreq-law-branch:negative-bound"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn offsets_obey_affine_round_trips_without_saturation() {
    let start = kani::any::<i32>();
    let end = kani::any::<i32>();
    let difference = i64::from(end) - i64::from(start);
    kani::assume(i64::from(i32::MIN) <= difference && difference <= i64::from(i32::MAX));
    let start = InlineOffset::from_units(start);
    let end = InlineOffset::from_units(end);
    let extent = start.extent_to(end);
    kani::assert(
        start.advanced_by(extent) == end,
        "jlreq-law-assertion:affine-round-trip",
    );
    kani::assert(
        start.extent_to(start).units() == 0_i32,
        "jlreq-law-assertion:self-extent-is-zero",
    );
    kani::cover!(
        extent.is_negative(),
        "jlreq-law-branch:negative-affine-extent"
    );
    kani::cover!(
        extent.is_positive(),
        "jlreq-law-branch:positive-affine-extent"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn wide_offsets_obey_affine_round_trips_without_saturation() {
    let start = kani::any::<i64>();
    let end = kani::any::<i64>();
    let difference = end.checked_sub(start);
    kani::assume(difference.is_some());
    let start = WideOffset::<Inline>::from_wide(start);
    let end = WideOffset::<Inline>::from_wide(end);
    let extent = start.extent_to(end);
    kani::assert(
        start.advanced_by(extent) == end,
        "jlreq-law-assertion:wide-affine-round-trip",
    );
    kani::assert(
        start.extent_to(start) == WideExtent::zero(),
        "jlreq-law-assertion:wide-self-extent-is-zero",
    );
    kani::cover!(difference == Some(i64::MIN), "jlreq-law-branch:wide-min");
    kani::cover!(difference == Some(i64::MAX), "jlreq-law-branch:wide-max");
    kani::cover!(true, "jlreq-law-reached");
}
