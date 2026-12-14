// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::num::{NonZeroI64, NonZeroU64};

use super::{ByteOffset, Em720, ceil_div_nonneg, div_trunc, rem_trunc};

#[kani::proof]
fn metric_sums_stop_at_their_bounds_and_native_products_are_exact() {
    let a: i32 = kani::any();
    let b: i32 = kani::any();
    let distance: i64 = kani::any();
    let spacing: i64 = kani::any();
    let metric = super::clamped_metric_sum(a, b);
    let wide = super::clamped_wide_sum(distance, spacing);
    let small_sum = i64::from(a) + i64::from(b);
    let difference = i64::from(a) - i64::from(b);
    kani::assert(
        i64::from(super::clamped_metric_difference(a, b))
            == difference.clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        "jlreq-law-assertion:reported-difference",
    );
    kani::cover!(
        difference > i64::from(i32::MAX),
        "jlreq-law-branch:positive-difference"
    );
    kani::cover!(
        difference < i64::from(i32::MIN),
        "jlreq-law-branch:negative-difference"
    );
    let large_sum = i128::from(distance) + i128::from(spacing);
    kani::assert(
        i64::from(metric) == small_sum.clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        "jlreq-law-assertion:reported-sum",
    );
    kani::assert(
        i128::from(wide) == large_sum.clamp(i128::from(i64::MIN), i128::from(i64::MAX)),
        "jlreq-law-assertion:wide-sum",
    );
    kani::assert(
        super::wide_product(a, b) == i64::from(a) * i64::from(b),
        "jlreq-law-assertion:product",
    );
    kani::cover!(small_sum > i64::from(i32::MAX), "jlreq-law-branch:above");
    kani::cover!(small_sum < i64::from(i32::MIN), "jlreq-law-branch:below");
    kani::cover!(
        large_sum > i128::from(i64::MAX),
        "jlreq-law-branch:wide-above"
    );
    kani::cover!(
        large_sum < i128::from(i64::MIN),
        "jlreq-law-branch:wide-below"
    );
    kani::cover!(
        a == i32::MIN && b == i32::MIN,
        "jlreq-law-branch:largest-product"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn wide_differences_clamp_at_both_reporting_bounds() {
    let left = kani::any::<i64>();
    let right = kani::any::<i64>();
    let exact = i128::from(left) - i128::from(right);
    let minimum = i128::from(i64::MIN);
    let maximum = i128::from(i64::MAX);
    let gap = super::clamped_wide_difference(left, right);
    kani::assert(
        i128::from(gap) == exact.clamp(minimum, maximum),
        "jlreq-law-assertion:bounded-difference",
    );
    kani::cover!(exact < minimum, "jlreq-law-branch:below");
    kani::cover!(exact > maximum, "jlreq-law-branch:above");
    kani::cover!(exact == minimum, "jlreq-law-branch:minimum");
    kani::cover!(exact == maximum, "jlreq-law-branch:maximum");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ceil_division_is_the_least_upper_multiple() {
    let numerator = u64::from(kani::any::<u8>());
    let raw_denominator = u64::from(kani::any::<u8>());
    kani::assume(raw_denominator > 0_u64);
    let Some(denominator) = NonZeroU64::new(raw_denominator) else {
        return;
    };
    let quotient = ceil_div_nonneg(numerator, denominator);
    let Some(floor) = numerator.checked_div(raw_denominator) else {
        return;
    };
    let Some(remainder) = numerator.checked_rem(raw_denominator) else {
        return;
    };
    kani::assert(
        quotient == floor + u64::from(remainder != 0_u64),
        "jlreq-law-assertion:ceil-is-floor-plus-a-remainder-bit",
    );
    kani::cover!(numerator == 0_u64, "jlreq-law-branch:ceil-zero");
    kani::cover!(
        numerator > 0_u64 && remainder == 0_u64,
        "jlreq-law-branch:ceil-exact"
    );
    kani::cover!(remainder != 0_u64, "jlreq-law-branch:ceil-rounds-up");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn em720_resolution_matches_the_integer_reference() {
    let inline = kani::any::<i32>();
    let units = kani::any::<u16>();
    kani::assume(inline > 0_i32 && units <= Em720::PER_EM * 8_u16);
    let resolved = Em720::new(units).resolve_units(inline);
    let product = i64::from(inline) * i64::from(units);
    let reference = (product / i64::from(Em720::PER_EM))
        + i64::from(product % i64::from(Em720::PER_EM) != 0_i64);
    let reference = match i32::try_from(reference) {
        Ok(value) => value,
        Err(_) => i32::MAX,
    };
    kani::assert(
        resolved == reference,
        "jlreq-law-assertion:em720-matches-the-reference",
    );
    kani::assert(
        resolved > 0_i32 || units == 0_u16,
        "jlreq-law-assertion:positive-em720-does-not-resolve-to-zero",
    );
    kani::cover!(units == 0_u16, "jlreq-law-branch:zero-em720");
    kani::cover!(units > Em720::PER_EM, "jlreq-law-branch:multiple-ems");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn byte_distance_is_subtraction_with_a_zero_floor() {
    let later = usize::from(kani::any::<u16>());
    let earlier = usize::from(kani::any::<u16>());
    let distance = ByteOffset::new(later).distance_from(ByteOffset::new(earlier));
    let expected = if later >= earlier {
        later - earlier
    } else {
        0_usize
    };
    kani::assert(
        distance == expected,
        "jlreq-law-assertion:byte-distance-has-a-zero-floor",
    );
    kani::cover!(later < earlier, "jlreq-law-branch:byte-distance-floors");
    kani::cover!(later > earlier, "jlreq-law-branch:byte-distance-subtracts");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn truncating_division_reconstructs_the_dividend() {
    let dividend = i64::from(kani::any::<i8>());
    let raw_divisor = i64::from(kani::any::<i8>());
    kani::assume(raw_divisor != 0_i64);
    let Some(divisor) = NonZeroI64::new(raw_divisor) else {
        return;
    };
    let Some(quotient) = div_trunc(dividend, divisor) else {
        return;
    };
    let Some(remainder) = rem_trunc(dividend, divisor) else {
        return;
    };
    kani::assert(
        quotient * raw_divisor + remainder == dividend,
        "jlreq-law-assertion:truncating-division-reconstructs",
    );
    kani::assert(
        remainder.unsigned_abs() < raw_divisor.unsigned_abs(),
        "jlreq-law-assertion:truncating-remainder-is-smaller",
    );
    kani::assert(
        remainder == 0_i64 || remainder.signum() == dividend.signum(),
        "jlreq-law-assertion:truncating-remainder-follows-the-dividend",
    );
    kani::cover!(
        dividend < 0_i64 && raw_divisor > 0_i64 && remainder != 0_i64,
        "jlreq-law-branch:negative-truncation"
    );
    kani::cover!(true, "jlreq-law-reached");
}
