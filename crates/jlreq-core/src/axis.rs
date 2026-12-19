// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::fmt::{self, Debug};
use core::marker::PhantomData;

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

mod sealed {
    pub(crate) trait Sealed {}
}

/// A logical layout axis.
pub trait Axis: sealed::Sealed + Copy + Eq + Ord + Debug {}

/// The inline axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub struct Inline;

impl sealed::Sealed for Inline {}
impl Axis for Inline {}

/// The block axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub struct Block;

impl sealed::Sealed for Block {}
impl Axis for Block {}

/// A signed position on one logical axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Offset<A: Axis> {
    units: i32,
    axis: PhantomData<A>,
}

impl<A: Axis> Offset<A> {
    /// Build an offset from caller units.
    #[must_use]
    pub const fn from_units(units: i32) -> Self {
        Self {
            units,
            axis: PhantomData,
        }
    }

    /// Read the caller units.
    #[must_use]
    pub const fn units(self) -> i32 {
        self.units
    }

    /// The origin.
    #[must_use]
    pub const fn zero() -> Self {
        Self::from_units(0)
    }

    /// Advance by an extent, saturating at the integer boundary.
    #[must_use]
    pub const fn advanced_by(self, extent: Extent<A>) -> Self {
        Self::from_units(self.units.saturating_add(extent.units))
    }

    /// Retreat by an extent, saturating at the integer boundary.
    #[must_use]
    pub const fn retreated_by(self, extent: Extent<A>) -> Self {
        Self::from_units(self.units.saturating_sub(extent.units))
    }

    /// Translate by another offset, saturating at the integer boundary.
    #[must_use]
    pub const fn translated_by(self, offset: Self) -> Self {
        Self::from_units(self.units.saturating_add(offset.units))
    }

    /// Measure from this offset to another.
    #[must_use]
    pub const fn extent_to(self, other: Self) -> Extent<A> {
        Extent::from_units(other.units.saturating_sub(self.units))
    }
}

impl<A: Axis> fmt::Display for Offset<A> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.units, formatter)
    }
}

/// A signed length on one logical axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Extent<A: Axis> {
    units: i32,
    axis: PhantomData<A>,
}

impl<A: Axis> Extent<A> {
    /// Build an extent from caller units.
    #[must_use]
    pub const fn from_units(units: i32) -> Self {
        Self {
            units,
            axis: PhantomData,
        }
    }

    /// Read the caller units.
    #[must_use]
    pub const fn units(self) -> i32 {
        self.units
    }

    /// A zero extent.
    #[must_use]
    pub const fn zero() -> Self {
        Self::from_units(0)
    }

    /// Whether the extent is positive.
    #[must_use]
    pub const fn is_positive(self) -> bool {
        self.units > 0
    }

    /// Whether the extent is negative.
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.units < 0
    }

    /// The sign of the extent.
    #[must_use]
    pub const fn signum(self) -> i32 {
        self.units.signum()
    }

    /// Smallest cell count whose interior gaps and bodies cover a positive band.
    pub(crate) fn covering_cells(self, cell: Self, gap: Self) -> Option<i32> {
        if !self.is_positive() || !cell.is_positive() || gap.is_negative() {
            return None;
        }
        let spacing = i64::from(gap.units);
        let last = i64::from(self.units).checked_add(spacing)?.checked_sub(1)?;
        let step = i64::from(cell.units).checked_add(spacing)?;
        let Ok(cells) = i32::try_from(last.checked_div(step)?.checked_add(1)?) else {
            return None;
        };
        Some(cells)
    }

    /// A 16-bit cell count times a signed 32-bit metric fits in 64 bits.
    pub(crate) fn repeated(self, cells: u16) -> WideExtent<A> {
        WideExtent::from_wide(i64::from(self.units).saturating_mul(i64::from(cells)))
    }

    /// Compare weighted lengths without narrowing either product.
    pub(crate) fn weighted(self, factor: i32) -> Option<WideExtent<A>> {
        i64::from(self.units)
            .checked_mul(i64::from(factor))
            .map(WideExtent::from_wide)
    }

    /// Divide the available span into whole cells and a trailing remainder.
    pub(crate) fn whole_cells(self, cell: Self) -> Option<(Self, Self)> {
        if !cell.is_positive() || cell > self {
            return None;
        }
        let spare = Self::from_units(self.units.checked_rem(cell.units)?);
        Some((self.checked_sub(spare)?, spare))
    }

    /// Fit equal cells with a gap only between adjacent cells.
    pub(crate) fn grid_span(self, count: i32, gap: Self) -> Option<Self> {
        if !self.is_positive() || !count.is_positive() || gap.is_negative() {
            return None;
        }
        let cells = self.units.checked_mul(count)?;
        let intervals = count.checked_sub(1)?;
        let spaces = gap.units.checked_mul(intervals)?;
        cells.checked_add(spaces).map(Self::from_units)
    }

    /// Locate the leading edge without constructing an unused trailing gap.
    pub(crate) fn grid_origin(self, index: i32, count: i32, gap: Self) -> Option<Offset<A>> {
        if !(0_i32..count).contains(&index) {
            return None;
        }
        let end = self.grid_span(index.checked_add(1)?, gap)?;
        end.units.checked_sub(self.units).map(Offset::from_units)
    }

    /// Add two extents if the coordinate can represent their sum.
    pub(crate) fn checked_add(self, other: Self) -> Option<Self> {
        self.units.checked_add(other.units).map(Self::from_units)
    }

    /// Add two extents, saturating at the integer boundary.
    #[must_use]
    pub const fn clamped_add(self, other: Self) -> Self {
        Self::from_units(self.units.saturating_add(other.units))
    }

    /// Subtract two extents, saturating at the integer boundary.
    #[must_use]
    pub const fn saturating_sub(self, other: Self) -> Self {
        Self::from_units(self.units.saturating_sub(other.units))
    }

    /// Subtract two extents when the result fits.
    #[must_use]
    pub const fn checked_sub(self, other: Self) -> Option<Self> {
        match self.units.checked_sub(other.units) {
            Some(units) => Some(Self::from_units(units)),
            None => None,
        }
    }

    /// Return the greater extent.
    #[must_use]
    pub const fn max(self, other: Self) -> Self {
        if self.units >= other.units {
            self
        } else {
            other
        }
    }

    /// Return the lesser extent.
    #[must_use]
    pub const fn min(self, other: Self) -> Self {
        if self.units <= other.units {
            self
        } else {
            other
        }
    }

    /// Halve a non-negative extent, rounding upward.
    #[must_use]
    pub const fn half_rounded_up(self) -> Self {
        const HALVES_PER_WHOLE: i32 = 2;
        let half = match self.units.checked_div(HALVES_PER_WHOLE) {
            Some(value) => value,
            None => 0_i32,
        };
        let remainder = match self.units.checked_rem(HALVES_PER_WHOLE) {
            Some(value) => value,
            None => 0_i32,
        };
        Self::from_units(half.saturating_add(remainder))
    }

    /// Quarter a non-negative extent, rounding upward.
    #[must_use]
    pub const fn quarter_rounded_up(self) -> Self {
        const QUARTERS_PER_WHOLE: i32 = 4;
        let quarter = match self.units.checked_div(QUARTERS_PER_WHOLE) {
            Some(value) => value,
            None => 0_i32,
        };
        let remainder = match self.units.checked_rem(QUARTERS_PER_WHOLE) {
            Some(value) => value,
            None => 0_i32,
        };
        let rounded = if remainder == 0_i32 { 0_i32 } else { 1_i32 };
        Self::from_units(quarter.saturating_add(rounded))
    }
}

impl<A: Axis> fmt::Display for Extent<A> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.units, formatter)
    }
}

/// An exact length on one logical axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExactExtent<A: Axis> {
    units: i128,
    axis: PhantomData<A>,
}

impl<A: Axis> ExactExtent<A> {
    /// Build an exact extent from caller units.
    #[must_use]
    pub const fn from_units(units: i128) -> Self {
        Self {
            units,
            axis: PhantomData,
        }
    }

    /// Read the caller units.
    #[must_use]
    pub const fn units(self) -> i128 {
        self.units
    }

    /// Widen an ordinary extent without losing units.
    #[must_use]
    pub fn from_extent(extent: Extent<A>) -> Self {
        Self::from_units(i128::from(extent.units))
    }

    pub(crate) fn from_wide(extent: WideExtent<A>) -> Self {
        Self::from_units(i128::from(extent.units))
    }

    pub(crate) const fn zero() -> Self {
        Self::from_units(0_i128)
    }

    /// Add extents on the same axis, clamping at the signed 128-bit bounds.
    pub(crate) const fn clamped_add(self, other: Self) -> Self {
        Self::from_units(self.units.saturating_add(other.units))
    }

    /// Subtract extents on the same axis, clamping at the signed 128-bit bounds.
    pub(crate) const fn clamped_sub(self, other: Self) -> Self {
        Self::from_units(self.units.saturating_sub(other.units))
    }

    /// Multiply by a count, saturating at the exact integer boundary.
    #[must_use]
    pub fn saturating_mul_usize(self, factor: usize) -> Self {
        let factor = match i128::try_from(factor) {
            Ok(factor) => factor,
            Err(_) => i128::MAX,
        };
        Self::from_units(self.units.saturating_mul(factor))
    }

    /// Add the requested number of gaps, clamping the product and sum at the signed 128-bit bounds.
    pub(crate) fn with_gaps(self, gap: Extent<A>, count: usize) -> Self {
        self.clamped_add(Self::from_extent(gap).saturating_mul_usize(count))
    }

    pub(crate) fn squared_nonnegative_difference(self, other: Self) -> u128 {
        let difference = self.units.saturating_sub(other.units).max(0_i128);
        let difference = difference.unsigned_abs();
        difference.saturating_mul(difference)
    }

    /// Clamp to the ordinary extent representation.
    #[must_use]
    pub fn narrow(self) -> Extent<A> {
        let units = match i32::try_from(self.units) {
            Ok(units) => units,
            Err(_) if self.units.is_negative() => i32::MIN,
            Err(_) => i32::MAX,
        };
        Extent::from_units(units)
    }
}

impl<A: Axis> fmt::Display for ExactExtent<A> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.units, formatter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WideOffset<A: Axis> {
    units: i64,
    axis: PhantomData<A>,
}

impl<A: Axis> WideOffset<A> {
    pub(crate) const fn from_wide(units: i64) -> Self {
        Self {
            units,
            axis: PhantomData,
        }
    }

    pub(crate) fn from_offset(offset: Offset<A>) -> Self {
        Self::from_wide(i64::from(offset.units))
    }

    pub(crate) const fn zero() -> Self {
        Self::from_wide(0_i64)
    }

    pub(crate) const fn advanced_by(self, extent: WideExtent<A>) -> Self {
        Self::from_wide(self.units.saturating_add(extent.units))
    }

    pub(crate) const fn retreated_by(self, extent: WideExtent<A>) -> Self {
        Self::from_wide(self.units.saturating_sub(extent.units))
    }

    pub(crate) fn translated_by(self, offset: Offset<A>) -> Self {
        Self::from_wide(self.units.saturating_add(i64::from(offset.units)))
    }

    /// Reverse the axis, clamping the reflection of the least value at the greatest value.
    pub(crate) const fn reflected(self) -> Self {
        Self::from_wide(self.units.saturating_neg())
    }

    pub(crate) const fn extent_to(self, other: Self) -> WideExtent<A> {
        WideExtent::from_wide(other.units.saturating_sub(self.units))
    }

    pub(crate) fn narrow(self) -> Offset<A> {
        Offset::from_units(narrow(self.units))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WideExtent<A: Axis> {
    units: i64,
    axis: PhantomData<A>,
}

impl<A: Axis> WideExtent<A> {
    pub(crate) const fn from_wide(units: i64) -> Self {
        Self {
            units,
            axis: PhantomData,
        }
    }

    pub(crate) fn from_extent(extent: Extent<A>) -> Self {
        Self::from_wide(i64::from(extent.units))
    }

    pub(crate) const fn zero() -> Self {
        Self::from_wide(0_i64)
    }

    pub(crate) const fn units(self) -> i64 {
        self.units
    }

    pub(crate) const fn clamped_add(self, other: Self) -> Self {
        Self::from_wide(self.units.saturating_add(other.units))
    }

    pub(crate) const fn checked_add(self, other: Self) -> Option<Self> {
        match self.units.checked_add(other.units) {
            Some(units) => Some(Self::from_wide(units)),
            None => None,
        }
    }

    pub(crate) const fn clamped_sub(self, other: Self) -> Self {
        Self::from_wide(self.units.saturating_sub(other.units))
    }

    /// Reverse the axis, clamping the reflection of the least value at the greatest value.
    pub(crate) const fn reflected(self) -> Self {
        Self::from_wide(self.units.saturating_neg())
    }

    pub(crate) const fn max(self, other: Self) -> Self {
        if self.units >= other.units {
            self
        } else {
            other
        }
    }

    pub(crate) fn half_trunc(self) -> Self {
        const HALVES_PER_WHOLE: i64 = 2;
        Self::from_wide(self.units.checked_div(HALVES_PER_WHOLE).unwrap_or_default())
    }

    pub(crate) fn narrow(self) -> Extent<A> {
        Extent::from_units(narrow(self.units))
    }
}

/// Accumulate region demerits, clamping the total at the largest unsigned 128-bit cost.
pub(crate) const fn clamped_demerits(total: u128, charge: u128) -> u128 {
    total.saturating_add(charge)
}

pub(crate) fn narrow(value: i64) -> i32 {
    match i32::try_from(value) {
        Ok(narrowed) => narrowed,
        Err(_) if value.is_negative() => i32::MIN,
        Err(_) => i32::MAX,
    }
}

/// An inline-axis offset.
pub type InlineOffset = Offset<Inline>;

/// A block-axis offset.
pub type BlockOffset = Offset<Block>;

/// An inline-axis extent.
pub type InlineExtent = Extent<Inline>;

/// A block-axis extent.
pub type BlockExtent = Extent<Block>;

/// An exact block-axis extent.
pub type ExactBlockExtent = ExactExtent<Block>;

impl Extent<Block> {
    /// A tate-chu-yoko run turns its block extent onto the enclosing inline axis.
    pub(crate) const fn turned(self) -> InlineExtent {
        InlineExtent::from_units(self.units)
    }
}

/// Project a typed inline segment at an integer spacing, cost, or trace boundary.
pub(crate) const fn segment_units(extent: InlineExtent) -> i32 {
    extent.units()
}

pub(crate) const fn inline_extent(units: i32) -> InlineExtent {
    InlineExtent::from_units(units)
}

/// A physical position relative to the top left of the page grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PagePoint {
    coordinates: (i32, i32),
}

impl PagePoint {
    pub(crate) const fn horizontal(inline: InlineOffset, block: BlockOffset) -> Self {
        Self {
            coordinates: (inline.units(), block.units()),
        }
    }

    pub(crate) const fn vertical(block: BlockOffset, inline: InlineOffset) -> Self {
        Self {
            coordinates: (block.units(), inline.units()),
        }
    }

    pub(crate) fn margin_offsets(
        (horizontal, vertical): (i32, i32),
        fore: bool,
    ) -> (WideOffset<Inline>, WideOffset<Block>) {
        let (along, across) = if fore {
            (vertical, horizontal)
        } else {
            (horizontal, vertical)
        };
        (
            WideOffset::from_wide(i64::from(along)),
            WideOffset::from_wide(i64::from(across)),
        )
    }

    pub(crate) fn margin_extents(
        dimensions: (i32, i32),
        fore: bool,
    ) -> (WideExtent<Inline>, WideExtent<Block>) {
        let (along, across) = Self::margin_offsets(dimensions, fore);
        (
            WideOffset::zero().extent_to(along),
            WideOffset::zero().extent_to(across),
        )
    }

    /// Horizontal and downward displacements in caller units.
    #[must_use]
    pub const fn coordinates(self) -> (i32, i32) {
        self.coordinates
    }
}

pub(crate) const fn block_extent(units: i32) -> BlockExtent {
    BlockExtent::from_units(units)
}

#[cfg(test)]
mod tests {
    use super::{BlockExtent, BlockOffset, ExactBlockExtent, InlineExtent, InlineOffset};

    #[test]
    fn multiplication_saturates_only_at_the_exact_coordinate_bounds() {
        let exact = ExactBlockExtent::from_extent(BlockExtent::from_units(i32::MIN));
        assert_eq!(exact.units(), -2_147_483_648);
        assert_eq!(exact.saturating_mul_usize(2).units(), -4_294_967_296);
        assert_eq!(exact.saturating_mul_usize(2).narrow().units(), i32::MIN);
        for bound in [i128::MIN, i128::MAX] {
            let value = ExactBlockExtent::from_units(bound);
            assert_eq!(value.saturating_mul_usize(2).units(), bound);
            assert_eq!(value.saturating_mul_usize(0).units(), 0);
        }
    }

    #[test]
    fn signed_coordinates_saturate_at_their_own_precision() {
        for (value, sign) in [
            (i32::MIN, -1_i32),
            (-1_i32, -1_i32),
            (0_i32, 0_i32),
            (1_i32, 1_i32),
            (i32::MAX, 1_i32),
        ] {
            let extent = InlineExtent::from_units(value);
            assert_eq!(extent.min(InlineExtent::zero()).units(), value.min(0_i32));
            assert_eq!(extent.max(InlineExtent::zero()).units(), value.max(0_i32));
            assert_eq!(extent.signum(), sign);
            assert_eq!(extent.is_positive(), sign > 0_i32);
            assert_eq!(extent.is_negative(), sign < 0_i32);
            let offset = InlineOffset::from_units(value);
            for delta in [-1_i32, 1_i32] {
                let difference = extent.saturating_sub(InlineExtent::from_units(delta));
                let translated = offset.translated_by(InlineOffset::from_units(delta));
                assert_eq!(difference.units(), value.saturating_sub(delta));
                assert_eq!(translated.units(), value.saturating_add(delta));
            }
        }
    }

    #[test]
    fn named_operations_preserve_axis_and_units() {
        let start = InlineOffset::from_units(7_i32);
        let end = start.advanced_by(InlineExtent::from_units(5_i32));
        assert_eq!(end.units(), 12_i32);
        assert_eq!(start.extent_to(end).units(), 5_i32);
        assert_eq!(
            end.retreated_by(InlineExtent::from_units(2_i32)).units(),
            10_i32
        );
        assert_eq!(
            InlineExtent::from_units(5_i32).half_rounded_up().units(),
            3_i32
        );
        assert_eq!(
            InlineExtent::from_units(5_i32).quarter_rounded_up().units(),
            2_i32
        );
        assert_eq!(BlockOffset::zero().units(), 0_i32);
        assert_eq!(BlockExtent::zero().units(), 0_i32);
    }
}
