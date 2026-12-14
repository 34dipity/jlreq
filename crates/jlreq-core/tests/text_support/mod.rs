// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

/// Pair each fixture scalar with its original UTF-8 byte range.
pub(crate) fn characters(source: &str) -> impl Iterator<Item = (Range<usize>, char)> + '_ {
    let mut scalars = source.char_indices();
    std::iter::from_fn(move || {
        let (start, scalar) = scalars.next()?;
        Some((start..scalars.offset(), scalar))
    })
}
