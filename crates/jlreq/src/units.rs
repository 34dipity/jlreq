// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::num::NonZeroI32;

use crate::{LayoutError, OptionKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub(crate) struct Fixed26_6(i32);

impl Fixed26_6 {
    pub(crate) const ZERO: Self = Self(0_i32);
    pub(crate) const ONE: Self = Self(1_i32);

    pub(crate) const fn from_raw(value: i32) -> Self {
        Self(value)
    }

    pub(crate) const fn raw(self) -> i32 {
        self.0
    }

    pub(crate) fn from_f32(value: f32) -> Self {
        Self(quantize(value))
    }

    pub(crate) fn to_f32(self) -> f32 {
        to_f32(self.0)
    }

    pub(crate) const fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }

    pub(crate) const fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }

    pub(crate) const fn min(self, other: Self) -> Self {
        if self.0 <= other.0 { self } else { other }
    }

    pub(crate) const fn max(self, other: Self) -> Self {
        if self.0 >= other.0 { self } else { other }
    }

    pub(crate) const fn half(self) -> Self {
        const HALVES_PER_WHOLE: i32 = 2;
        match self.0.checked_div(HALVES_PER_WHOLE) {
            Some(value) => Self(value),
            None => Self::ZERO,
        }
    }

    pub(crate) const fn abs_diff(self, other: Self) -> u32 {
        self.0.abs_diff(other.0)
    }
}

/// Scale a shaping metric by the ratio of the two ems and clamp only the quotient.
pub(crate) fn scaled_metric(
    value: i32,
    inline: jlreq_core::InlineExtent,
    block: jlreq_core::BlockExtent,
) -> i32 {
    clamp_metric(metric_quotient(metric_product(value, inline), block))
}

/// The product of two signed 32-bit values fits a signed 64-bit integer.
fn metric_product(value: i32, inline: jlreq_core::InlineExtent) -> i64 {
    i64::from(value)
        .checked_mul(i64::from(raw_inline_extent(inline)))
        .unwrap_or_default()
}

/// The positive block em prevents both exceptional divisions.
fn metric_quotient(product: i64, block: jlreq_core::BlockExtent) -> i64 {
    product
        .checked_div(i64::from(raw_block_extent(block)))
        .unwrap_or_default()
}

/// Keep the near edge of the signed 26.6 range on overflow.
fn clamp_metric(scaled: i64) -> i32 {
    match i32::try_from(scaled) {
        Ok(metric) => metric,
        Err(_) if scaled.is_negative() => i32::MIN,
        Err(_) => i32::MAX,
    }
}

/// Clamp the unsigned distance of a signed advance to the largest positive 26.6 value.
pub(crate) const fn advance_magnitude(amount: i32) -> i32 {
    amount.saturating_abs()
}

/// Add two fixed-point coordinates and clamp the result to the signed 26.6 range.
pub(crate) const fn fixed_sum(left: Fixed26_6, right: Fixed26_6) -> Fixed26_6 {
    left.saturating_add(right)
}

/// Subtract fixed-point coordinates and clamp the result to the signed 26.6 range.
pub(crate) const fn fixed_difference(left: Fixed26_6, right: Fixed26_6) -> Fixed26_6 {
    left.saturating_sub(right)
}

/// Translate a raw glyph coordinate and clamp it to the signed 26.6 range.
pub(crate) const fn raw_sum(origin: i32, offset: i32) -> i32 {
    fixed_sum(Fixed26_6::from_raw(origin), Fixed26_6::from_raw(offset)).raw()
}

/// Move back from a raw cell edge and clamp it to the signed 26.6 range.
pub(crate) const fn raw_difference(edge: i32, extent: i32) -> i32 {
    fixed_difference(Fixed26_6::from_raw(edge), Fixed26_6::from_raw(extent)).raw()
}

/// Clamp the squared distance to the largest signed 64-bit value.
/// Two nonnegative 26.6 deltas always fit exactly.
pub(crate) const fn squared_distance(dx: i64, dy: i64) -> i64 {
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

pub(crate) fn partition_fixed_interval(
    start: Fixed26_6,
    extent: Fixed26_6,
    ordinal: usize,
    count: usize,
) -> Option<(Fixed26_6, Fixed26_6)> {
    if ordinal >= count || extent < Fixed26_6::ZERO {
        return None;
    }
    let Ok(count) = i128::try_from(count) else {
        return None;
    };
    let boundary = |position: usize| {
        let Ok(position) = i128::try_from(position) else {
            return None;
        };
        let scaled = i128::from(extent.raw())
            .checked_mul(position)?
            .checked_div(count)?;
        let Ok(scaled) = i32::try_from(scaled) else {
            return None;
        };
        Some(Fixed26_6::from_raw(scaled))
    };
    let first = boundary(ordinal)?;
    let last = boundary(ordinal.checked_add(1_usize)?)?;
    Some((start.saturating_add(first), last.saturating_sub(first)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Positive26_6(NonZeroI32);

impl Positive26_6 {
    pub(crate) const fn from_core_block(value: jlreq_core::BlockExtent) -> Option<Self> {
        Self::from_raw(value.units())
    }

    pub(crate) const fn from_raw(value: i32) -> Option<Self> {
        match NonZeroI32::new(value) {
            Some(value) if value.get() > 0_i32 => Some(Self(value)),
            _ => None,
        }
    }

    pub(crate) const fn raw(self) -> i32 {
        self.0.get()
    }

    pub(crate) const fn inline_extent(self) -> jlreq_core::InlineExtent {
        jlreq_core::InlineExtent::from_units(self.raw())
    }

    pub(crate) const fn block_extent(self) -> jlreq_core::BlockExtent {
        jlreq_core::BlockExtent::from_units(self.raw())
    }

    pub(crate) const fn square_size(self) -> Result<jlreq_core::Size, jlreq_core::InputError> {
        jlreq_core::Size::new(self.inline_extent(), self.block_extent())
    }

    pub(crate) fn to_f32(self) -> f32 {
        to_f32(self.raw())
    }
}

pub(crate) const fn raw_inline_offset(value: jlreq_core::InlineOffset) -> i32 {
    value.units()
}

pub(crate) const fn raw_block_offset(value: jlreq_core::BlockOffset) -> i32 {
    value.units()
}

pub(crate) const fn raw_inline_extent(value: jlreq_core::InlineExtent) -> i32 {
    value.units()
}

pub(crate) const fn raw_block_extent(value: jlreq_core::BlockExtent) -> i32 {
    value.units()
}

pub(crate) const fn inline_extent(value: i32) -> jlreq_core::InlineExtent {
    jlreq_core::InlineExtent::from_units(value)
}

pub(crate) const fn block_offset(value: i32) -> jlreq_core::BlockOffset {
    jlreq_core::BlockOffset::from_units(value)
}

pub(crate) const fn block_extent(value: i32) -> jlreq_core::BlockExtent {
    jlreq_core::BlockExtent::from_units(value)
}

/// Clamp the signed gap between two inline advances to the 26.6 range.
pub(crate) const fn inline_gap(
    step: jlreq_core::InlineExtent,
    advance: jlreq_core::InlineExtent,
) -> jlreq_core::InlineExtent {
    step.saturating_sub(advance)
}

/// Accumulate the extra space before a line and clamp the distance to the block axis.
pub(crate) fn preceding_gaps(gap: i32, line: usize) -> jlreq_core::BlockExtent {
    jlreq_core::ExactBlockExtent::from_extent(block_extent(gap))
        .saturating_mul_usize(line)
        .narrow()
}

pub(crate) const fn inline_from_block(value: jlreq_core::BlockExtent) -> jlreq_core::InlineExtent {
    jlreq_core::InlineExtent::from_units(value.units())
}

pub(crate) const fn half_extent<A: jlreq_core::Axis>(
    value: jlreq_core::Extent<A>,
) -> jlreq_core::Extent<A> {
    const HALVES_PER_WHOLE: i32 = 2;
    let units = match value.units().checked_div(HALVES_PER_WHOLE) {
        Some(units) => units,
        None => 0_i32,
    };
    jlreq_core::Extent::from_units(units)
}

pub(crate) fn positive_extent<A: jlreq_core::Axis>(
    value: jlreq_core::Extent<A>,
) -> jlreq_core::Extent<A> {
    jlreq_core::Extent::from_units(value.units().max(1_i32))
}

pub(crate) const fn multiply_extent<A: jlreq_core::Axis>(
    value: jlreq_core::Extent<A>,
    factor: i32,
) -> jlreq_core::Extent<A> {
    jlreq_core::Extent::from_units(value.units().saturating_mul(factor))
}

pub(crate) fn resolve_extent_720th<A: jlreq_core::Axis>(
    base: jlreq_core::Extent<A>,
    fraction: u16,
) -> jlreq_core::Extent<A> {
    jlreq_core::Extent::from_units(resolve_720th(base.units(), fraction))
}

pub(crate) const SUBPIXELS_PER_UNIT: f32 = 64.0;
const MAX_ABS_UNITS: f32 = 8_388_607.0;

pub(crate) const MAX_UNITS_26_6: i32 = 8_388_607 * 64;

pub(crate) const fn zero() -> f32 {
    0.0
}

#[cfg(feature = "system-fonts")]
pub(crate) fn whole_u16(value: u16) -> f32 {
    f32::from(value)
}

pub(crate) fn ratio_i16_u16(numerator: i16, denominator: u16) -> f32 {
    f32::from(numerator) / f32::from(denominator)
}

pub(crate) fn fraction_720(value: u16) -> f32 {
    f32::from(value) / f32::from(EM_720)
}

pub(crate) fn held_fraction(
    value: f32,
    option: OptionKind,
    message: &'static str,
) -> Result<u16, LayoutError> {
    const WHOLE_FRACTION: f32 = 1.0;
    if !value.is_finite() || value <= zero() || value > WHOLE_FRACTION {
        return Err(LayoutError::invalid_option(option, message));
    }
    let units = nearest_720th(value).clamp(1_i32, i32::from(EM_720));
    match u16::try_from(units) {
        Ok(units) => Ok(units),
        Err(_) => Err(LayoutError::invalid_option(option, message)),
    }
}

pub(crate) fn positive(value: f32, option: OptionKind) -> Result<Positive26_6, LayoutError> {
    let refused = || {
        LayoutError::invalid_option(
            option,
            "value must be finite, positive, and representable in 26.6 fixed point",
        )
    };
    if !value.is_finite() || value > MAX_ABS_UNITS {
        return Err(refused());
    }
    Positive26_6::from_raw(quantize(value)).ok_or_else(refused)
}

pub(crate) fn non_negative(value: f32, option: OptionKind) -> Result<i32, LayoutError> {
    if !value.is_finite() || value < zero() || value > MAX_ABS_UNITS {
        return Err(LayoutError::invalid_option(
            option,
            "value must be finite, non-negative, and representable in 26.6 fixed point",
        ));
    }
    Ok(quantize(value))
}

pub(crate) fn finite(value: f32, option: OptionKind) -> Result<f32, LayoutError> {
    if !value.is_finite() || value.abs() > MAX_ABS_UNITS {
        return Err(LayoutError::invalid_option(
            option,
            "value must be finite and representable",
        ));
    }
    Ok(to_f32(quantize(value)))
}

#[cfg(feature = "system-fonts")]
pub(crate) const fn opentype_slant_from_css(degrees: f32) -> f32 {
    -degrees
}

/// A right angle in 26.6 degrees, `90 * 64`: the first skew magnitude no renderer can draw, which every angle `skew_angle` accepts is held strictly inside.
#[cfg(kani)]
const RIGHT_ANGLE_26_6: i32 = 5_760;

/// The least skew magnitude, in degrees, whose nearest 26.6 subpixel is a right angle: `90 - 1/128`, the half between `5_759` and `5_760` subpixels, which rounds away from zero onto the right angle.
///
/// It is `89.992_187_5` exactly, since `90`, `1/128` and their difference are all `f32` values, and scaling by `64` is exact in `f32` too, so a value is below this exactly when it quantizes to at most `5_759` subpixels in magnitude.
const RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL: f32 = 90.0 - 1.0 / 128.0;

/// A synthetic skew angle in degrees, validated and quantized to 26.6 degrees.
///
/// A renderer draws a skew of `angle` degrees as a shear of the glyph by `tan(angle)`, which names one distinct slant for every angle strictly between `-90` and `90`, has no value at a right angle, and past one repeats an angle inside the interval, `100` degrees drawing as `-80`.
/// So the angle held, the nearest 26.6 subpixel with a half rounding away from zero as `quantize` gives it, must be less than a right angle in magnitude: at most `5_759` subpixels, `89.984_375` degrees.
/// Refused: a value that is not finite, and every value whose magnitude is `RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL` or more, because its nearest subpixel is a right angle or beyond.
/// A value below half a subpixel in magnitude is held as `0`, no skew at all; unlike a positive length, zero is inside this domain, and upright is the nearest slant a renderer can draw to it.
/// `docs/decisions/synthetic-skew.md` publishes the domain, and `kani_laws::a_held_skew_is_strictly_inside_a_right_angle` proves for every `f32` that exactly these values are accepted and that every accepted one is held inside a right angle.
pub(crate) fn skew_angle(value: f32) -> Result<i32, LayoutError> {
    if !(..RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL).contains(&value.abs()) {
        return Err(LayoutError::invalid_option(
            OptionKind::SyntheticSkew,
            SKEW_REFUSAL,
        ));
    }
    Ok(quantize(value))
}

/// The stable text `skew_angle` refuses with.
const SKEW_REFUSAL: &str = "a synthetic skew must be finite and quantize to strictly less than a right angle, 90 degrees, either way";

/// The nearest 26.6 subpixel to `value`, a half rounding away from zero.
///
/// Exact over the domain `positive`, `non_negative` and `finite` validate: for every finite `value` no larger than `MAX_ABS_UNITS` in magnitude, the result is `(value * 64).round() as i32`, it is at most `MAX_UNITS_26_6` in magnitude, and `to_f32` reads it back as a value that quantizes to it again.
/// `kani_laws::quantize_round_trips_over_the_validated_domain` proves that for every such `f32`.
pub(crate) fn quantize(value: f32) -> i32 {
    rounded_f32_to_i32((value * SUBPIXELS_PER_UNIT).round())
}

/// One em in the unit a fraction of the em is held in, 1/720 of it: ADR 0007's unit, in which every fraction JLReq names is exact.
pub(crate) const EM_720: u16 = 720;

/// `fraction` of an em as the whole number of 1/720 em units nearest it, the larger of the two at a tie.
///
/// The rule is `floor(720 * fraction + 1/2)` over the exact value of `fraction`, as `docs/decisions/em-fraction-rounding.md` publishes it.
/// Rounding the `f32` product instead would be one 720th too large wherever that product rounds onto a half the exact value lies below: `0.553_472_2` is `398.499_999_05` units, and its `f32` product is `398.5`.
/// So the `f32` product only proposes the answer and the product in `f64` decides it.
/// That product is exact, because an `f32` significand has 24 bits and 720 needs 6, and the proposal is lowered by one exactly when the exact product lies below the proposal's own lower half.
/// For every finite `fraction` above zero and at most one, which is what `RubyScale::try_new` and `GlyphScale::try_new` accept, the result is that rule's and lies from `0` to `720`, which `kani_laws::nearest_720th_rounds_the_exact_value_half_up` proves.
/// Outside that domain nothing is promised, and no caller passes such a value.
pub(crate) fn nearest_720th(fraction: f32) -> i32 {
    const HALF_ROUNDING_UNIT: f64 = 0.5;
    let proposed = rounded_f32_to_i32((fraction * f32::from(EM_720)).round());
    let exact = f64::from(fraction) * f64::from(EM_720);
    if exact < f64::from(proposed) - HALF_ROUNDING_UNIT {
        proposed.saturating_sub(1)
    } else {
        proposed
    }
}

/// Resolve `units` counts of 1/720 of a positive `base` length to its nearest whole unit, the larger at a tie.
///
/// The rule is `max(1, floor((base * units) / 720 + 1/2))`, computed on the exact integer product, as `docs/decisions/em-fraction-rounding.md` publishes it.
/// Every public caller supplies `base` in `1..=MAX_UNITS_26_6` and `units` in `1..=720`, so the product fits `i64`, the result fits `i32`, and a scale no larger than one never enlarges the base.
/// The wider input types keep replay parsing total too: an out-of-contract scale still cannot overflow this arithmetic, and the result is clamped at the largest reported length as it was before.
/// `kani_laws::a_held_em_fraction_resolves_to_its_nearest_integer_length` proves the public domain and its bounds.
pub(crate) fn resolve_720th(base: i32, units: u16) -> i32 {
    const HALF_EM_720: i64 = 360;
    let denominator = i64::from(EM_720);
    let product = i64::from(base)
        .checked_mul(i64::from(units))
        .unwrap_or(i64::MAX);
    let quotient = product.checked_div(denominator).unwrap_or_default();
    let remainder = product.checked_rem(denominator).unwrap_or_default();
    let rounded = quotient
        .checked_add(i64::from(remainder >= HALF_EM_720))
        .unwrap_or(i64::MAX);
    match i32::try_from(rounded.max(1_i64)) {
        Ok(value) => value,
        Err(_) => i32::MAX,
    }
}

pub(crate) fn to_f32(value: i32) -> f32 {
    const HIGH_WORD_RADIX: f32 = 65_536.0;
    let [low_0, low_1, high_0, high_1] = value.to_le_bytes();
    let high = i16::from_le_bytes([high_0, high_1]);
    let low = u16::from_le_bytes([low_0, low_1]);
    f32::from(high).mul_add(HIGH_WORD_RADIX, f32::from(low)) / SUBPIXELS_PER_UNIT
}

pub(crate) fn rounded_f32_to_i32(value: f32) -> i32 {
    const SIGN_MASK: u32 = 0x8000_0000;
    const EXPONENT_SHIFT: u32 = 23;
    const EXPONENT_MASK: u32 = 0xff;
    const FRACTION_MASK: u32 = 0x007f_ffff;
    const SATURATING_EXPONENT: u32 = 158;
    const IMPLICIT_SIGNIFICAND_BIT: u32 = 0x0080_0000;
    const INTEGER_SIGNIFICAND_EXPONENT: u32 = 150;
    let bits = value.to_bits();
    let negative = bits & SIGN_MASK != 0;
    let exponent = (bits >> EXPONENT_SHIFT) & EXPONENT_MASK;
    let fraction = bits & FRACTION_MASK;
    if exponent == EXPONENT_MASK && fraction != 0_u32 {
        return 0_i32;
    }
    if exponent >= SATURATING_EXPONENT {
        return if negative { i32::MIN } else { i32::MAX };
    }
    let significand = IMPLICIT_SIGNIFICAND_BIT.saturating_add(fraction);
    let magnitude = match exponent.cmp(&INTEGER_SIGNIFICAND_EXPONENT) {
        core::cmp::Ordering::Less => significand
            .checked_shr(INTEGER_SIGNIFICAND_EXPONENT.saturating_sub(exponent))
            .unwrap_or_default(),
        core::cmp::Ordering::Equal => significand,
        core::cmp::Ordering::Greater => significand
            .checked_shl(exponent.saturating_sub(INTEGER_SIGNIFICAND_EXPONENT))
            .unwrap_or_default(),
    };
    let signed = match i32::try_from(magnitude) {
        Ok(signed) => signed,
        Err(_) => i32::MAX,
    };
    if negative {
        signed.saturating_neg()
    } else {
        signed
    }
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
mod tests {
    use super::{
        LayoutError, MAX_ABS_UNITS, MAX_UNITS_26_6, Positive26_6, RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL,
        SKEW_REFUSAL, finite, nearest_720th, non_negative, positive, quantize, resolve_720th,
        rounded_f32_to_i32, skew_angle, to_f32,
    };
    use crate::OptionKind;

    #[test]
    fn fixed_point_conversion_rounds_to_the_nearest_subpixel() {
        for (value, expected) in [
            (1.0_f32, 64_i32),
            (-1.0_f32, -64_i32),
            (1.007_812_5_f32, 65_i32),
        ] {
            assert_eq!(quantize(value), expected);
        }
        for (value, expected) in [
            (1.0_f32, 1_i32),
            (-1.0_f32, -1_i32),
            (0.0_f32, 0_i32),
            (-0.0_f32, 0_i32),
            (0.5_f32, 0_i32),
            (-0.5_f32, 0_i32),
            (8_388_608.0_f32, 8_388_608_i32),
            (-8_388_608.0_f32, -8_388_608_i32),
            (f32::from_bits(0x4f00_0000_u32), i32::MAX),
            (f32::from_bits(0xcf00_0000_u32), i32::MIN),
            (f32::MAX, i32::MAX),
            (f32::MIN, i32::MIN),
            (f32::INFINITY, i32::MAX),
            (f32::NEG_INFINITY, i32::MIN),
            (f32::NAN, 0_i32),
        ] {
            assert_eq!(rounded_f32_to_i32(value), expected);
        }
        for (value, expected) in [
            (65_535_i32, 1_023.984_4_f32),
            (65_536_i32, 1_024.0_f32),
            (-65_536_i32, -1_024.0_f32),
            (i32::MAX, 33_554_432.0_f32),
            (i32::MIN, -33_554_432.0_f32),
        ] {
            assert_eq!(to_f32(value).to_bits(), expected.to_bits());
        }
        assert_eq!(quantize(to_f32(65_i32)), 65_i32);
        assert_eq!(quantize(to_f32(-65_i32)), -65_i32);
        assert_eq!(quantize(to_f32(MAX_UNITS_26_6)), MAX_UNITS_26_6);
        assert_eq!(quantize(to_f32(-MAX_UNITS_26_6)), -MAX_UNITS_26_6);
    }

    /// A fraction of an em is held as the nearest 720th of its exact value, and a tie takes the larger.
    ///
    /// Each row is a boundary the rule has to get right: the named sizes from both sides, the ties at odd thirty-seconds, the two `f32` products that round onto a half the exact value lies below, and the halves around `0`, `1` and `2`.
    #[test]
    fn a_fraction_of_the_em_is_its_nearest_720th_and_a_tie_rounds_up() {
        for (fraction, held, why) in [
            (0.5_f32, 360_i32, "a half is exact"),
            (
                0.333_333_34,
                240_i32,
                "the f32 nearest a third lies above it",
            ),
            (
                0.333_333_3,
                240_i32,
                "a third written to seven places lies below it, by less than half a 720th",
            ),
            (
                0.999_999_94,
                720_i32,
                "the largest f32 below one lies nearer the whole em than the 720th below it",
            ),
            (1.0, 720_i32, "the whole em is exact"),
            (0.031_25, 23_i32, "a thirty-second is 22.5 units, a tie"),
            (
                0.968_75,
                698_i32,
                "thirty-one thirty-seconds are 697.5 units, a tie",
            ),
            (
                0.553_472_2,
                398_i32,
                "398.499_999_05 units, whose f32 product rounds onto 398.5",
            ),
            (
                0.513_194_44,
                369_i32,
                "369.499_998_09 units, whose f32 product rounds onto 369.5",
            ),
            (0.000_694_444_4, 0_i32, "just below 1/1440, half a 720th"),
            (0.000_694_444_46, 1_i32, "just above 1/1440, half a 720th"),
            (0.002_083_333_2, 1_i32, "just below 1.5 units"),
            (0.002_083_333_4, 2_i32, "just above 1.5 units"),
        ] {
            assert_eq!(nearest_720th(fraction), held, "{fraction}: {why}");
        }
    }

    /// Applying a held fraction to an integer em chooses the nearest representable length rather than always choosing the smaller one.
    #[test]
    fn a_held_em_fraction_resolves_to_its_nearest_integer_length() {
        let cases: [(i32, u16, i32, &str); 10] = [
            (1_024, 240, 341, "a third below the half stays below"),
            (1_025, 240, 342, "a third above the half rounds up"),
            (1_025, 360, 513, "an exact half rounds up"),
            (720, 1, 1, "one 720th is exact"),
            (1, 1, 1, "a positive size is never resolved as zero"),
            (
                i32::MAX,
                360,
                1_073_741_824,
                "the widest i32 base fits and rounds without saturation",
            ),
            (0, 1, 1, "zero resolves to the minimum"),
            (-1, 720, 1, "a negative base resolves to the minimum"),
            (1, 0, 1, "a zero scale resolves to the minimum"),
            (
                i32::MAX,
                u16::MAX,
                i32::MAX,
                "an out-of-contract scale saturates",
            ),
        ];
        for (base, units, resolved, why) in cases {
            assert_eq!(resolve_720th(base, units), resolved, "{why}");
        }
    }

    #[test]
    fn validated_numeric_domains_include_their_exact_finite_ceiling() {
        positive(MAX_ABS_UNITS, OptionKind::FontSize).unwrap();
        positive(MAX_ABS_UNITS + 1.0, OptionKind::FontSize).unwrap_err();
        positive(0.0, OptionKind::FontSize).unwrap_err();
        positive(f32::NAN, OptionKind::FontSize).unwrap_err();

        non_negative(MAX_ABS_UNITS, OptionKind::LineGap).unwrap();
        non_negative(MAX_ABS_UNITS + 1.0, OptionKind::LineGap).unwrap_err();
        non_negative(0.0, OptionKind::LineGap).unwrap();
        non_negative(-1.0, OptionKind::LineGap).unwrap_err();

        finite(MAX_ABS_UNITS, OptionKind::Variation).unwrap();
        finite(-MAX_ABS_UNITS, OptionKind::Variation).unwrap();
        finite(MAX_ABS_UNITS + 1.0, OptionKind::Variation).unwrap_err();
        finite(-(MAX_ABS_UNITS + 1.0), OptionKind::Variation).unwrap_err();
        finite(f32::INFINITY, OptionKind::Variation).unwrap_err();
    }

    #[test]
    fn a_positive_value_below_half_a_subpixel_is_refused_rather_than_quantized_to_zero() {
        assert!(
            positive(7.812_499_5e-3, OptionKind::FontSize).is_err(),
            "the largest f32 below 1/128 rounds to no subpixel"
        );
        assert_eq!(
            match positive(7.812_5e-3, OptionKind::FontSize) {
                Ok(quantized) => Some(Positive26_6::raw(quantized)),
                Err(_) => None,
            },
            Some(1_i32),
            "1/128 is half a subpixel, and the half rounds up to one"
        );
        assert!(
            positive(1e-45, OptionKind::FontSize).is_err(),
            "the smallest subnormal is positive and rounds to no subpixel"
        );
        let refused = crate::LayoutOptions::try_new(200.0, 0.001)
            .expect_err("a font size of a thousandth of a unit is below half a subpixel");
        assert!(
            matches!(
                refused,
                LayoutError::InvalidOption {
                    option: OptionKind::FontSize,
                    ..
                }
            ),
            "refused as the option that caused it: {refused:?}"
        );
    }

    #[test]
    fn a_synthetic_skew_short_of_a_right_angle_is_held_at_its_nearest_subpixel() {
        let held: [(f32, i32, &str); 9] = [
            (
                14.0_f32,
                896_i32,
                "fontique's synthetic italic is held as 14 * 64 subpixels",
            ),
            (-14.0_f32, -896_i32, "a backward slant keeps its sign"),
            (
                89.984_375_f32,
                5_759_i32,
                "the largest angle held is one subpixel short of a right angle",
            ),
            (
                89.992_18_f32,
                5_759_i32,
                "the largest f32 below 90 - 1/128 still rounds down onto 5_759 subpixels",
            ),
            (-89.992_18_f32, -5_759_i32, "and so does its negation"),
            (
                0.007_812_499_5_f32,
                0_i32,
                "an angle below half a subpixel is held as upright, which is inside the domain",
            ),
            (
                0.007_812_5_f32,
                1_i32,
                "half a subpixel rounds away from zero onto one",
            ),
            (-0.007_812_5_f32, -1_i32, "and so does its negation"),
            (-0.0_f32, 0_i32, "negative zero is upright"),
        ];
        for (angle, subpixels, why) in held {
            assert_eq!(skew_angle(angle), Ok(subpixels), "{angle}: {why}");
        }
    }

    #[test]
    fn a_synthetic_skew_at_or_past_a_right_angle_is_refused() {
        let refused = Err(LayoutError::invalid_option(
            OptionKind::SyntheticSkew,
            SKEW_REFUSAL,
        ));
        let past: [(f32, &str); 12] = [
            (
                RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL,
                "90 - 1/128 is the half between 5_759 and 5_760 subpixels, and the half rounds away onto a right angle",
            ),
            (
                -RIGHT_ANGLE_LESS_HALF_A_SUBPIXEL,
                "the refusal is symmetric",
            ),
            (90.0_f32, "a right angle is a shear with no value"),
            (-90.0_f32, "either way"),
            (
                100.0_f32,
                "100 degrees would draw as -80, a different slant from the one asked for",
            ),
            (
                127.0_f32,
                "the largest skew fontique can report is past a right angle",
            ),
            (-128.0_f32, "and so is the smallest"),
            (
                67_108_864.0_f32,
                "2^26 scales to 2^32, which the conversion alone would hold as 0",
            ),
            (f32::MAX, "the largest finite value names no drawable angle"),
            (f32::NAN, "NaN names no angle"),
            (f32::INFINITY, "nor does infinity"),
            (f32::NEG_INFINITY, "nor its negation"),
        ];
        for (angle, why) in past {
            assert_eq!(skew_angle(angle), refused, "{angle}: {why}");
        }
    }
}
