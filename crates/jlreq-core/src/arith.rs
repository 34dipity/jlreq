// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bounded integer arithmetic.

use core::num::{NonZeroI64, NonZeroU64};

#[cfg(kani)]
mod kani_laws;

/// Exact weighted levels used to distribute an integer spacing budget.
pub(crate) mod allocation {
    #[derive(Clone, Copy)]
    /// The exact common level of a weighted distribution, together with the amount its sites can take.
    pub(crate) struct WeightedLevel {
        /// The amount to distribute, no more than the capacities hold.
        pub(crate) target: i128,
        /// The numerator of the common level after every reached capacity is removed.
        numerator: i128,
        /// The denominator of the common level, the weights of the sites still below capacity.
        denominator: i128,
    }

    impl WeightedLevel {
        /// Settle the common level for `amount` over matching positive `weights` and non-negative `capacities`.
        pub(crate) fn for_weights(amount: i64, weights: &[i32], capacities: &[i64]) -> Self {
            let held = capacities
                .iter()
                .map(|capacity| i128::from(*capacity))
                .sum();
            let target = i128::from(amount.max(0_i64)).min(held);
            let mut level = Self {
                target,
                numerator: target,
                denominator: weights
                    .iter()
                    .map(|weight| i128::from((*weight).max(1_i32)))
                    .sum(),
            };
            for _ in 0..=weights.len() {
                let (full, open) = weights.iter().zip(capacities).fold(
                    (0_i128, 0_i128),
                    |(full, open), (weight, capacity)| {
                        if level.holds_ceiling(*weight, *capacity) {
                            (full.saturating_add(i128::from(*capacity)), open)
                        } else {
                            (full, open.saturating_add(i128::from((*weight).max(1_i32))))
                        }
                    },
                );
                let settled = Self {
                    target,
                    numerator: target.saturating_sub(full),
                    denominator: open,
                };
                if settled.numerator == level.numerator && settled.denominator == level.denominator
                {
                    break;
                }
                level = settled;
            }
            level
        }

        /// Whether a site of `weight` takes all of `capacity` at this level.
        fn holds_ceiling(self, weight: i32, capacity: i64) -> bool {
            i128::from(capacity).saturating_mul(self.denominator)
                <= self.numerator.saturating_mul(i128::from(weight.max(1_i32)))
        }

        /// The site's exact share rounded down, and whether that share has a nonzero fractional part.
        pub(crate) fn floor_share(self, weight: i32, capacity: i64) -> (i64, bool) {
            if self.holds_ceiling(weight, capacity) {
                return (capacity, false);
            }
            let scaled = self.numerator.saturating_mul(i128::from(weight.max(1_i32)));
            let share = match scaled.checked_div(self.denominator) {
                Some(share) => share,
                None => 0_i128,
            };
            let share = match i64::try_from(share) {
                Ok(share) => share,
                Err(_) => i64::MAX,
            };
            let fractional = match scaled.checked_rem(self.denominator) {
                Some(remainder) => remainder != 0_i128,
                None => false,
            };
            (share, fractional)
        }
    }
}

/// Combine signed layout metrics, clamping at the 32-bit reporting bounds.
pub(crate) const fn clamped_metric_sum(left: i32, right: i32) -> i32 {
    left.saturating_add(right)
}

/// Subtract signed layout metrics, clamping at the 32-bit reporting bounds.
pub(crate) const fn clamped_metric_difference(left: i32, right: i32) -> i32 {
    left.saturating_sub(right)
}

/// Accumulate signed distances, clamping at the 64-bit working bounds.
pub(crate) const fn clamped_wide_sum(left: i64, right: i64) -> i64 {
    left.saturating_add(right)
}

/// Subtract signed distances, clamping at the 64-bit working bounds.
pub(crate) const fn clamped_wide_difference(left: i64, right: i64) -> i64 {
    left.saturating_sub(right)
}

/// A product of signed 32-bit operands fits in the wide metric without clamping.
pub(crate) fn wide_product(value: i32, factor: i32) -> i64 {
    i64::from(value).saturating_mul(i64::from(factor))
}

pub(crate) fn ceil_div_nonneg(numerator: u64, denominator: NonZeroU64) -> u64 {
    let denominator = denominator.get();
    let quotient = match numerator.checked_div(denominator) {
        Some(value) => value,
        None => return 0_u64,
    };
    let remainder = match numerator.checked_rem(denominator) {
        Some(value) => value,
        None => return 0_u64,
    };
    match quotient.checked_add(u64::from(remainder != 0_u64)) {
        Some(value) => value,
        None => u64::MAX,
    }
}

pub(crate) const fn div_trunc(dividend: i64, divisor: NonZeroI64) -> Option<i64> {
    dividend.checked_div(divisor.get())
}

pub(crate) const fn rem_trunc(dividend: i64, divisor: NonZeroI64) -> Option<i64> {
    dividend.checked_rem(divisor.get())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ByteOffset(usize);

impl ByteOffset {
    pub(crate) const fn new(value: usize) -> Self {
        Self(value)
    }

    pub(crate) const fn get(self) -> usize {
        self.0
    }

    pub(crate) const fn distance_from(self, earlier: Self) -> usize {
        self.0.saturating_sub(earlier.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Em720(u16);

impl Em720 {
    pub(crate) const PER_EM: u16 = 720_u16;

    pub(crate) const fn new(units: u16) -> Self {
        Self(units)
    }

    pub(crate) fn from_i32(units: i32) -> Option<Self> {
        match u16::try_from(units) {
            Ok(units) => Some(Self::new(units)),
            Err(_) => None,
        }
    }

    pub(crate) fn resolve_units(self, size: i32) -> i32 {
        resolve_720_units(size, self.0)
    }
}

pub(crate) fn resolve_720_units(size: i32, units: u16) -> i32 {
    let size = match u64::try_from(size) {
        Ok(value) => value,
        Err(_) => return 0_i32,
    };
    let product = match size.checked_mul(u64::from(units)) {
        Some(value) => value,
        None => u64::MAX,
    };
    let denominator = match NonZeroU64::new(u64::from(Em720::PER_EM)) {
        Some(value) => value,
        None => return 0_i32,
    };
    match i32::try_from(ceil_div_nonneg(product, denominator)) {
        Ok(value) => value,
        Err(_) => i32::MAX,
    }
}

/// `first + second`, or `ceiling` where the sum is greater.
///
/// Over non-negative operands the result is the exact sum clamped once, so a chain of these reaches `min(total, ceiling)` whatever order it adds in.
pub(crate) fn add_up_to(first: u64, second: u64, ceiling: u64) -> u64 {
    first.saturating_add(second).min(ceiling)
}

/// `first × second`, or `ceiling` where the product is greater.
pub(crate) fn multiply_up_to(first: u64, second: u64, ceiling: u64) -> u64 {
    first.saturating_mul(second).min(ceiling)
}

/// `amount` taken `count` times, or `ceiling` where the product is greater.
///
/// A count too large for 64 bits is already past any ceiling a `u64` can state, so it gives the ceiling.
pub(crate) fn repeat_up_to(count: usize, amount: u64, ceiling: u64) -> u64 {
    match u64::try_from(count) {
        Ok(count) => multiply_up_to(count, amount, ceiling),
        Err(_) if amount == 0 => 0,
        Err(_) => ceiling,
    }
}

#[cfg(test)]
mod tests {
    use core::num::{NonZeroI64, NonZeroU64};

    use super::{
        ByteOffset, Em720, add_up_to, ceil_div_nonneg, div_trunc, multiply_up_to, rem_trunc,
        repeat_up_to,
    };
    /// Each operation is exact below its ceiling, gives the ceiling above it, and gives the ceiling where 64 bits would have overflowed.
    #[test]
    fn every_operation_is_exact_below_its_ceiling_and_stops_at_it() {
        assert_eq!(add_up_to(3, 4, 10), 7);
        assert_eq!(add_up_to(6, 4, 10), 10);
        assert_eq!(add_up_to(6, 5, 10), 10);
        assert_eq!(add_up_to(u64::MAX, u64::MAX, 10), 10);
        assert_eq!(multiply_up_to(3, 3, 10), 9);
        assert_eq!(multiply_up_to(2, 5, 10), 10);
        assert_eq!(multiply_up_to(11, 1, 10), 10);
        assert_eq!(multiply_up_to(u64::MAX, 2, 10), 10);
        assert_eq!(repeat_up_to(3, 3, 10), 9);
        assert_eq!(repeat_up_to(4, 3, 10), 10);
        assert_eq!(repeat_up_to(usize::MAX, 0, 10), 0);
        assert_eq!(repeat_up_to(0, u64::MAX, 10), 0);
    }

    #[test]
    fn division_and_spec_units_preserve_their_boundaries() {
        let two = NonZeroI64::new(2).expect("two is nonzero");
        let three = NonZeroU64::new(3).expect("three is nonzero");
        assert_eq!(ceil_div_nonneg(0, three), 0);
        assert_eq!(ceil_div_nonneg(7, three), 3);
        assert_eq!(div_trunc(-7, two), Some(-3));
        assert_eq!(rem_trunc(-7, two), Some(-1));

        let half = Em720::new(360);
        assert_eq!(half.resolve_units(1_001), 501_i32);
        assert_eq!(half.resolve_units(2_001), 1_001_i32);
        assert_eq!(Em720::from_i32(-1), None);
        assert_eq!(Em720::from_i32(i32::from(u16::MAX) + 1), None);
    }

    #[test]
    fn byte_distance_stops_at_zero() {
        let start = ByteOffset::new(3);
        let end = ByteOffset::new(8);
        assert_eq!(end.distance_from(start), 5);
        assert_eq!(start.distance_from(end), 0);
        assert_eq!(start.get(), 3);
    }
}
