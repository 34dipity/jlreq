// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Kani proofs of the 26.6 conversions every length a caller passes goes through, and of the one a synthetic skew angle a system font match reports goes through.
//!
//! Compiled only by `cargo kani`, which sets `cfg(kani)`, so nothing here reaches a build, a test run or a mutant.
//! `xtask kani` reads every harness in this file from the source, runs them, and holds each labeled assertion and cover to what Kani reports for it.

use super::{
    Fixed26_6, MAX_ABS_UNITS, MAX_UNITS_26_6, Positive26_6, RIGHT_ANGLE_26_6,
    RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL, finite, fixed_difference, fixed_sum, nearest_720th,
    non_negative, positive, quantize, resolve_720th, rounded_f32_to_i32, skew_angle, to_f32,
};
use crate::{LayoutError, OptionKind};

/// `2^31`, the first magnitude past the `i32` range, exactly as an `f32`.
const TWO_TO_THE_31: f32 = 2_147_483_648.0;

/// Half a subpixel, `1/128`: the smallest value that rounds to a whole subpixel.
const HALF_A_SUBPIXEL: f32 = 0.007_812_5;

/// The largest `f32` below `1/128`.
const JUST_BELOW_HALF_A_SUBPIXEL: f32 = 0.007_812_499_5;

/// The largest `f32` below `90 - 1/128`: the last angle whose nearest subpixel is short of a right angle.
const JUST_BELOW_A_RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL: f32 = 89.992_18;

/// The largest skew angle fontique can report, the most an `i8` holds.
const FONTIQUE_LARGEST_SKEW: f32 = 127.0;

#[kani::proof]
fn core_block_sizes_enter_native_shaping_without_rounding() {
    let raw = kani::any::<i32>();
    let converted = Positive26_6::from_core_block(jlreq_core::BlockExtent::from_units(raw));
    kani::assert(
        converted.is_some() == (raw > 0),
        "jlreq-law-assertion:core-block-bridge-accepts-exactly-positive-units",
    );
    match converted {
        Some(value) => kani::assert(
            value.raw() == raw,
            "jlreq-law-assertion:core-block-bridge-preserves-every-unit",
        ),
        None => kani::assert(
            raw <= 0,
            "jlreq-law-assertion:core-block-bridge-refuses-nonpositive-units",
        ),
    }
    kani::cover!(raw == 1, "jlreq-law-branch:minimum-core-block-size");
    kani::cover!(raw == i32::MAX, "jlreq-law-branch:maximum-core-block-size");
    kani::cover!(raw == 0, "jlreq-law-branch:zero-core-block-size");
    kani::cover!(raw < 0, "jlreq-law-branch:negative-core-block-size");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_shaping_product_fits_across_the_signed_domain() {
    let value = kani::any::<i32>();
    let scale = kani::any::<i32>();
    let product = super::metric_product(value, super::inline_extent(scale));
    let exact = i64::from(value) * i64::from(scale);
    kani::assert(product == exact, "jlreq-law-assertion:exact-wide-product");
    kani::assert(
        product >= -(1_i64 << 62) && product <= (1_i64 << 62),
        "jlreq-law-assertion:wide-product-bound",
    );
    kani::cover!(
        value == i32::MIN && scale == i32::MAX,
        "jlreq-law-branch:lowest-negative-metric"
    );
    kani::cover!(
        value == i32::MIN && scale == i32::MIN,
        "jlreq-law-branch:highest-positive-product"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn the_block_em_gives_an_exact_truncated_quotient() {
    let product = kani::any::<i64>();
    let block = kani::any::<i32>();
    kani::assume(block > 0);
    let divided = super::metric_quotient(product, super::block_extent(block));
    let rest = i128::from(product) - i128::from(divided) * i128::from(block);
    kani::assert(
        rest.abs() < i128::from(block),
        "jlreq-law-assertion:the-rest-is-smaller-than-the-block-em",
    );
    kani::assert(
        rest == 0 || (rest < 0) == (product < 0),
        "jlreq-law-assertion:the-rest-keeps-the-sign-of-the-product",
    );
    kani::cover!(
        product == i64::MIN && block == 1 && divided == i64::MIN,
        "jlreq-law-branch:lowest-quotient"
    );
    kani::cover!(
        product == i64::MAX && block == i32::MAX && divided > i64::from(i32::MAX),
        "jlreq-law-branch:still-too-wide"
    );
    kani::cover!(
        product == -17 && block == 2 && divided == -8,
        "jlreq-law-branch:negative-towards-zero"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn metric_quotients_obey_both_signed_bounds() {
    let exact = kani::any::<i64>();
    let observed = super::clamp_metric(exact);
    kani::assert(
        i64::from(observed) == exact.clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        "jlreq-law-assertion:metric-clamps-after-scaling",
    );
    kani::cover!(
        exact < i64::from(i32::MIN) && observed == i32::MIN,
        "jlreq-law-branch:negative-limit"
    );
    kani::cover!(
        exact > i64::from(i32::MAX) && observed == i32::MAX,
        "jlreq-law-branch:positive-limit"
    );
    kani::cover!(
        exact < 0 && exact > i64::from(i32::MIN) && i64::from(observed) == exact,
        "jlreq-law-branch:narrow-negative"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn signed_advances_have_the_nearest_representable_magnitude() {
    let amount = kani::any::<i32>();
    let exact = i64::from(amount).abs();
    let reported = super::advance_magnitude(amount);
    kani::assert(
        i64::from(reported) == exact.min(i64::from(i32::MAX)),
        "jlreq-law-assertion:advance-is-clamped-magnitude",
    );
    kani::cover!(
        amount == i32::MIN && reported == i32::MAX,
        "jlreq-law-branch:minimum-advance-clamped"
    );
    kani::cover!(
        amount < 0 && reported < i32::MAX,
        "jlreq-law-branch:exact-negative-advance"
    );
    kani::cover!(
        amount > 0 && reported == amount,
        "jlreq-law-branch:positive-advance"
    );
    kani::cover!(true, "jlreq-law-reached");
}

/// A value `positive` accepts is at least one subpixel, and it accepts exactly the values from half a subpixel up to `MAX_ABS_UNITS`.
///
/// The second statement is the whole acceptance set, so the first cannot hold by refusing everything: NaN and the infinities fail both comparisons, and every value below `1/128` is refused.
#[kani::proof]
fn an_accepted_positive_value_quantizes_above_zero() {
    let value: f32 = kani::any();
    let accepted = positive(value, OptionKind::FontSize);

    match &accepted {
        Ok(quantized) => {
            kani::assert(
                quantized.raw() > 0,
                "jlreq-law-assertion:an-accepted-value-is-at-least-one-subpixel",
            );
            kani::cover!(
                quantized.raw() == 1,
                "jlreq-law-branch:the-smallest-accepted-value-is-one-subpixel"
            );
        },
        Err(error) => kani::assert(
            matches!(
                error,
                LayoutError::InvalidOption {
                    option: OptionKind::FontSize,
                    ..
                }
            ),
            "jlreq-law-assertion:invalid-quantized-size-keeps-its-option",
        ),
    }
    kani::assert(
        accepted.is_ok() == (HALF_A_SUBPIXEL..=MAX_ABS_UNITS).contains(&value),
        "jlreq-law-assertion:accepted-exactly-from-half-a-subpixel-to-the-ceiling",
    );

    kani::cover!(
        value == HALF_A_SUBPIXEL && accepted.is_ok(),
        "jlreq-law-branch:half-a-subpixel-is-accepted"
    );
    kani::cover!(
        value == JUST_BELOW_HALF_A_SUBPIXEL && accepted.is_err(),
        "jlreq-law-branch:just-below-half-a-subpixel-is-refused"
    );
    kani::cover!(
        value == f32::from_bits(1) && accepted.is_err(),
        "jlreq-law-branch:the-smallest-subnormal-is-refused"
    );
    kani::cover!(
        value == MAX_ABS_UNITS && accepted.is_ok(),
        "jlreq-law-branch:the-ceiling-is-accepted"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn rounded_f32_to_i32_has_the_saturating_truncation_contract() {
    let value: f32 = kani::any();
    let converted = rounded_f32_to_i32(value);

    if value.is_nan() {
        kani::assert(converted == 0_i32, "jlreq-law-assertion:nan-becomes-zero");
    } else if value >= TWO_TO_THE_31 {
        kani::assert(
            converted == i32::MAX,
            "jlreq-law-assertion:positive-overflow-saturates",
        );
    } else if value <= -TWO_TO_THE_31 {
        kani::assert(
            converted == i32::MIN,
            "jlreq-law-assertion:negative-overflow-saturates",
        );
    } else {
        kani::assert(
            to_f32(converted) * 64.0 == value.trunc(),
            "jlreq-law-assertion:finite-in-range-values-truncate",
        );
    }

    kani::cover!(
        value == 2_147_483_520.0,
        "jlreq-law-branch:the-largest-f32-below-2^31"
    );
    kani::cover!(
        value == -2_147_483_520.0,
        "jlreq-law-branch:the-smallest-f32-above-minus-2^31"
    );
    kani::cover!(
        value == TWO_TO_THE_31 && rounded_f32_to_i32(value) == i32::MAX,
        "jlreq-law-branch:positive-overflow-saturates"
    );
    kani::cover!(
        value == -TWO_TO_THE_31 && rounded_f32_to_i32(value) == i32::MIN,
        "jlreq-law-branch:the-negative-bound-is-exact"
    );
    kani::cover!(
        value.is_nan() && rounded_f32_to_i32(value) == 0_i32,
        "jlreq-law-branch:nan-becomes-zero"
    );
    kani::cover!(
        value == f32::INFINITY && rounded_f32_to_i32(value) == i32::MAX,
        "jlreq-law-branch:positive-infinity-saturates"
    );
    kani::cover!(
        value == f32::NEG_INFINITY && rounded_f32_to_i32(value) == i32::MIN,
        "jlreq-law-branch:negative-infinity-saturates"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn fixed_values_inside_f32_subpixel_precision_round_trip() {
    const EXACT_LIMIT: i32 = 262_144_i32 * 64_i32;
    let raw: i32 = kani::any();
    kani::assume((-EXACT_LIMIT..=EXACT_LIMIT).contains(&raw));

    let fixed = Fixed26_6::from_raw(raw);
    kani::assert(
        Fixed26_6::from_f32(fixed.to_f32()) == fixed,
        "jlreq-law-assertion:fixed-values-inside-f32-subpixel-precision-round-trip",
    );

    kani::cover!(
        raw == EXACT_LIMIT,
        "jlreq-law-branch:the-positive-ceiling-round-trips"
    );
    kani::cover!(
        raw == -EXACT_LIMIT,
        "jlreq-law-branch:the-negative-ceiling-round-trips"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn validated_values_stay_in_range() {
    let value: f32 = kani::any();
    let held_finite = finite(value, OptionKind::Variation);
    let held_non_negative = non_negative(value, OptionKind::LineGap);
    let finite_ok = held_finite.is_ok();
    let non_negative_ok = held_non_negative.is_ok();
    let non_negative_zero = held_non_negative == Ok(0_i32);

    match held_finite {
        Ok(held) => {
            kani::assert(
                held.is_finite() && held.abs() <= MAX_ABS_UNITS,
                "jlreq-law-assertion:a-finite-result-stays-in-range",
            );
            kani::assert(
                quantize(held).abs() <= MAX_UNITS_26_6,
                "jlreq-law-assertion:a-finite-result-stays-in-the-fixed-range",
            );
        },
        Err(_) => {},
    }
    match held_non_negative {
        Ok(held) => {
            kani::assert(
                (0_i32..=MAX_UNITS_26_6).contains(&held),
                "jlreq-law-assertion:a-non-negative-result-stays-in-range",
            );
        },
        Err(_) => {},
    }
    kani::assert(
        finite_ok == (value.is_finite() && value.abs() <= MAX_ABS_UNITS),
        "jlreq-law-assertion:finite-accepts-exactly-its-domain",
    );
    kani::assert(
        non_negative_ok == (value.is_finite() && (0.0_f32..=MAX_ABS_UNITS).contains(&value)),
        "jlreq-law-assertion:non-negative-accepts-exactly-its-domain",
    );

    kani::cover!(
        value == -MAX_ABS_UNITS && finite_ok,
        "jlreq-law-branch:finite-accepts-the-negative-ceiling"
    );
    kani::cover!(
        value == 0.0_f32 && non_negative_zero,
        "jlreq-law-branch:non-negative-accepts-zero"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn fixed_operations_follow_their_integer_models() {
    let left_raw: i32 = kani::any();
    let right_raw: i32 = kani::any();
    let left = Fixed26_6::from_raw(left_raw);
    let right = Fixed26_6::from_raw(right_raw);
    let sum = i64::from(left_raw) + i64::from(right_raw);
    let difference = i64::from(left_raw) - i64::from(right_raw);

    kani::assert(
        i64::from(fixed_sum(left, right).raw())
            == sum.clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        "jlreq-law-assertion:fixed-addition-saturates-at-the-i32-bounds",
    );
    kani::assert(
        i64::from(fixed_difference(left, right).raw())
            == difference.clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        "jlreq-law-assertion:fixed-subtraction-saturates-at-the-i32-bounds",
    );
    kani::assert(
        left.min(right).raw() == left_raw.min(right_raw),
        "jlreq-law-assertion:fixed-minimum-is-the-integer-minimum",
    );
    kani::assert(
        left.max(right).raw() == left_raw.max(right_raw),
        "jlreq-law-assertion:fixed-maximum-is-the-integer-maximum",
    );
    kani::assert(
        i64::from(left.half().raw()) == i64::from(left_raw) / 2_i64,
        "jlreq-law-assertion:fixed-halving-truncates-toward-zero",
    );
    kani::assert(
        u64::from(left.abs_diff(right)) == i64::from(left_raw).abs_diff(i64::from(right_raw)),
        "jlreq-law-assertion:fixed-absolute-difference-is-exact",
    );
    kani::assert(
        Positive26_6::from_raw(left_raw).is_some() == (left_raw > 0_i32),
        "jlreq-law-assertion:positive-fixed-values-exist-exactly-above-zero",
    );
    if let Some(positive) = Positive26_6::from_raw(left_raw) {
        kani::assert(
            positive.raw() == left_raw,
            "jlreq-law-assertion:a-positive-fixed-value-preserves-its-integer",
        );
    }

    kani::cover!(
        sum > i64::from(i32::MAX),
        "jlreq-law-branch:fixed-addition-saturates-high"
    );
    kani::cover!(
        difference < i64::from(i32::MIN),
        "jlreq-law-branch:fixed-subtraction-saturates-low"
    );
    kani::cover!(
        left_raw == i32::MIN && left.half().raw() == -1_073_741_824_i32,
        "jlreq-law-branch:the-smallest-integer-halves"
    );
    kani::cover!(true, "jlreq-law-reached");
}

/// Over the domain `positive`, `non_negative` and `finite` validate, `quantize` rounds to the nearest subpixel and reads back exactly.
///
/// For every finite `value` no larger than `MAX_ABS_UNITS` in magnitude, the scaled value stays strictly inside the `i32` range, the result is its integral value and at most `MAX_UNITS_26_6` in magnitude, and `to_f32` gives back a value `quantize` maps to the same subpixel.
#[kani::proof]
fn quantize_round_trips_over_the_validated_domain() {
    let value: f32 = kani::any();
    kani::assume(value.is_finite() && value.abs() <= MAX_ABS_UNITS);

    let scaled = (value * 64.0).round();
    let quantized = quantize(value);

    kani::assert(
        scaled > -TWO_TO_THE_31 && scaled < TWO_TO_THE_31,
        "jlreq-law-assertion:the-scaled-value-is-inside-the-i32-range",
    );
    kani::assert(
        to_f32(quantized) * 64.0 == scaled,
        "jlreq-law-assertion:the-subpixel-is-the-nearest-one",
    );
    kani::assert(
        quantized.abs() <= MAX_UNITS_26_6,
        "jlreq-law-assertion:the-subpixel-is-inside-the-26.6-ceiling",
    );
    kani::assert(
        quantize(to_f32(quantized)) == quantized,
        "jlreq-law-assertion:the-subpixel-reads-back-to-itself",
    );

    kani::cover!(
        quantized == MAX_UNITS_26_6,
        "jlreq-law-branch:the-ceiling-is-reached"
    );
    kani::cover!(
        quantized == -MAX_UNITS_26_6,
        "jlreq-law-branch:the-floor-is-reached"
    );
    kani::cover!(
        value != to_f32(quantized),
        "jlreq-law-branch:a-value-off-the-grid-moves-to-it"
    );
    kani::cover!(true, "jlreq-law-reached");
}

/// A synthetic skew `skew_angle` accepts is held strictly inside a right angle, and it accepts exactly the angles whose nearest subpixel is.
///
/// The acceptance set is stated twice, once as the comparison the function makes and once as the reason for it, and the second is what makes the first the right comparison: over the domain `quantize` is exact on, a value is accepted exactly when the subpixel it rounds to is less than a right angle in magnitude.
/// Neither can hold by refusing everything, since fontique's synthetic italic, a subpixel short of the right angle, and upright are each covered as accepted.
#[kani::proof]
fn a_held_skew_is_strictly_inside_a_right_angle() {
    let value: f32 = kani::any();
    let accepted = skew_angle(value);

    match &accepted {
        Ok(held) => {
            kani::assert(
                *held > -RIGHT_ANGLE_26_6 && *held < RIGHT_ANGLE_26_6,
                "jlreq-law-assertion:a-held-skew-is-strictly-inside-a-right-angle",
            );
            kani::assert(
                *held == quantize(value),
                "jlreq-law-assertion:a-held-skew-is-the-nearest-subpixel",
            );
            kani::cover!(
                *held == 896,
                "jlreq-law-branch:fontique-s-synthetic-italic-is-held"
            );
            kani::cover!(
                *held == RIGHT_ANGLE_26_6 - 1,
                "jlreq-law-branch:one-subpixel-short-of-a-right-angle-is-held"
            );
            kani::cover!(
                *held == 1 - RIGHT_ANGLE_26_6,
                "jlreq-law-branch:one-subpixel-short-of-a-right-angle-backward-is-held"
            );
            kani::cover!(
                *held == 0 && value != 0.0,
                "jlreq-law-branch:an-angle-below-half-a-subpixel-is-held-upright"
            );
        },
        Err(refused) => {
            kani::assert(
                matches!(
                    refused,
                    LayoutError::InvalidOption {
                        option: OptionKind::SyntheticSkew,
                        ..
                    }
                ),
                "jlreq-law-assertion:a-refused-skew-names-the-synthetic-skew",
            );
        },
    }
    kani::assert(
        accepted.is_ok() == (value.abs() < RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL),
        "jlreq-law-assertion:accepted-exactly-below-a-right-angle-less-half-a-subpixel",
    );
    if value.is_finite() && value.abs() <= MAX_ABS_UNITS {
        kani::assert(
            accepted.is_ok() == (quantize(value).abs() < RIGHT_ANGLE_26_6),
            "jlreq-law-assertion:accepted-exactly-when-the-nearest-subpixel-is-inside-a-right-angle",
        );
    }

    kani::cover!(
        value == RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL && accepted.is_err(),
        "jlreq-law-branch:a-right-angle-less-half-a-subpixel-is-refused"
    );
    kani::cover!(
        value == JUST_BELOW_A_RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL && accepted.is_ok(),
        "jlreq-law-branch:just-below-a-right-angle-less-half-a-subpixel-is-accepted"
    );
    kani::cover!(
        value == FONTIQUE_LARGEST_SKEW && accepted.is_err(),
        "jlreq-law-branch:fontique-s-largest-skew-is-refused"
    );
    kani::cover!(
        value.is_nan() && accepted.is_err(),
        "jlreq-law-branch:nan-is-refused"
    );
    kani::cover!(true, "jlreq-law-reached");
}

/// Over the fractions of an em `RubyScale::try_new` and `GlyphScale::try_new` accept, `nearest_720th` is the nearest 720th of the exact value, the larger at a tie.
///
/// For every finite `fraction` above zero and at most one, the result `n` satisfies `n - 1/2 <= 720 * fraction < n + 1/2`, which is `n = floor(720 * fraction + 1/2)`, the rule `docs/decisions/em-fraction-rounding.md` publishes.
/// Both sides are compared in `f64`, where they are exact: the product of a 24-bit significand and 720, which needs 6 bits, fits in 53, and so does an integer of at most 720 and a half added to it.
/// The covers hold the proof to the inputs it is about: a tie, a proposal the `f32` product made one too large and the exact product corrected, and both ends of the range.
#[kani::proof]
fn nearest_720th_rounds_the_exact_value_half_up() {
    let fraction: f32 = kani::any();
    kani::assume(fraction.is_finite() && fraction > 0.0 && fraction <= 1.0);

    let held = nearest_720th(fraction);
    let exact = f64::from(fraction) * 720.0;
    let lower_half = f64::from(held) - 0.5;
    let upper_half = f64::from(held) + 0.5;
    let proposed = rounded_f32_to_i32((fraction * 720.0).round());

    kani::assert(
        lower_half <= exact && exact < upper_half,
        "jlreq-law-assertion:the-720th-is-the-nearest-and-a-tie-rounds-up",
    );
    kani::assert(
        (0..=720).contains(&held),
        "jlreq-law-assertion:the-720th-is-inside-the-em",
    );

    kani::cover!(exact == lower_half, "jlreq-law-branch:a-tie-rounds-up");
    kani::cover!(
        proposed > held,
        "jlreq-law-branch:an-f32-product-rounded-onto-a-half-is-corrected"
    );
    kani::cover!(
        held == 0,
        "jlreq-law-branch:below-half-a-720th-the-nearest-is-none"
    );
    kani::cover!(held == 720, "jlreq-law-branch:the-whole-em-is-reached");
    kani::cover!(true, "jlreq-law-reached");
}

/// A held fraction resolves against a positive 26.6 em as the nearest whole subpixel, with a half rounded up and a positive result never rounded to zero.
///
/// The exact product is at most `MAX_UNITS_26_6 * 720`, so every operation below fits `i64` and the expected result fits `i32`.
/// The covers reach the two rounding sides, a tie, the positive floor and both ends of the result range.
#[kani::proof]
fn a_held_em_fraction_resolves_to_its_nearest_integer_length() {
    let base: i32 = kani::any();
    let units: u16 = kani::any();
    kani::assume((1..=MAX_UNITS_26_6).contains(&base));
    kani::assume((1..=720).contains(&units));

    let product = i64::from(base) * i64::from(units);
    let quotient = product / 720;
    let remainder = product % 720;
    let expected = (quotient + i64::from(remainder >= 360)).max(1);
    let resolved = resolve_720th(base, units);

    kani::assert(
        i64::from(resolved) == expected,
        "jlreq-law-assertion:a-held-fraction-resolves-to-the-nearest-integer-half-up",
    );
    kani::assert(
        (1..=base).contains(&resolved),
        "jlreq-law-assertion:a-positive-scale-no-larger-than-one-resolves-inside-its-base",
    );

    kani::cover!(remainder < 360, "jlreq-law-branch:a-remainder-rounds-down");
    kani::cover!(remainder == 360, "jlreq-law-branch:a-tie-rounds-up");
    kani::cover!(remainder > 360, "jlreq-law-branch:a-remainder-rounds-up");
    kani::cover!(
        resolved == 1,
        "jlreq-law-branch:a-positive-result-is-at-least-one"
    );
    kani::cover!(
        resolved == base,
        "jlreq-law-branch:the-whole-base-is-reached"
    );
    kani::cover!(true, "jlreq-law-reached");
}
