// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The two lengths that every layout needs, as types that can't stand in for each other.

use crate::units::{Positive26_6, positive};
use crate::{LayoutError, OptionKind};

/// The length that a line may fill along its writing direction.
///
/// It shares its unit with [`FontSize`], so a line extent of 240 holds fifteen characters of size 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineExtent(pub(crate) Positive26_6);

impl LineExtent {
    /// Validate a length and quantize it to 26.6 fixed point.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] with [`OptionKind::LineExtent`] when `value` is not a positive 26.6 fixed-point value.
    pub fn try_new(value: f32) -> Result<Self, LayoutError> {
        positive(value, OptionKind::LineExtent).map(Self)
    }

    /// The length after 26.6 quantization.
    #[must_use]
    pub fn value(self) -> f32 {
        self.0.to_f32()
    }

    /// The length in 26.6 fixed point.
    #[must_use]
    pub const fn value_26_6(self) -> i32 {
        self.0.raw()
    }
}

/// The size of a character, which is the side of its em square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontSize(pub(crate) Positive26_6);

impl FontSize {
    /// Validate a size and quantize it to 26.6 fixed point.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] with [`OptionKind::FontSize`] when `value` is not a positive 26.6 fixed-point value.
    pub fn try_new(value: f32) -> Result<Self, LayoutError> {
        positive(value, OptionKind::FontSize).map(Self)
    }

    /// The size after 26.6 quantization.
    #[must_use]
    pub fn value(self) -> f32 {
        self.0.to_f32()
    }

    /// The size in 26.6 fixed point.
    #[must_use]
    pub const fn value_26_6(self) -> i32 {
        self.0.raw()
    }
}

/// Layout options from two lengths that a test writes as numbers.
#[cfg(test)]
pub(crate) fn layout_options(
    line_extent: f32,
    font_size: f32,
) -> Result<crate::LayoutOptions, LayoutError> {
    let extent = LineExtent::try_new(line_extent)?;
    Ok(crate::LayoutOptions::new(
        extent,
        FontSize::try_new(font_size)?,
    ))
}
