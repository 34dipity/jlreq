// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Layout options from two plain numbers.

use jlreq::{FontSize, LayoutError, LayoutOptions, LineExtent};

pub(crate) fn layout_options(
    line_extent: f32,
    font_size: f32,
) -> Result<LayoutOptions, LayoutError> {
    Ok(LayoutOptions::new(
        LineExtent::try_new(line_extent)?,
        FontSize::try_new(font_size)?,
    ))
}
