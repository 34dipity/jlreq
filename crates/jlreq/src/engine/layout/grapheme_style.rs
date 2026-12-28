// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

use jlreq_core::InlineExtent;

pub(super) struct AnnotationMetrics {
    pub(super) source: Range<usize>,
    pub(super) inline: InlineExtent,
}

/// Prepared clusters and reading metrics cover disjoint ranges in source order.
pub(super) fn annotation_at<T>(
    items: &[T],
    offset: usize,
    mut range: impl FnMut(&T) -> &Range<usize>,
) -> Option<&T> {
    let index = items.partition_point(|item| range(item).end <= offset);
    items
        .get(index)
        .filter(|item| range(item).contains(&offset))
}

pub(super) fn annotation_for_grapheme(
    sizes: &[AnnotationMetrics],
    grapheme: &Range<usize>,
) -> Option<InlineExtent> {
    let metrics = annotation_at(sizes, grapheme.start, |metrics| &metrics.source)?;
    (grapheme.end <= metrics.source.end).then_some(metrics.inline)
}
