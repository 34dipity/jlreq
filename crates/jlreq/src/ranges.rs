// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

pub(crate) const fn ranges_overlap(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

pub(crate) fn style_insertion_point<T>(styles: &[(Range<usize>, T)], start: usize) -> usize {
    styles.partition_point(|(other, _)| other.start < start)
}
