// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    ClusterPlacement, Inline, InlineExtent, PlacementOrigin, Range, RubyBodyInterval, RubyLineView,
    RubySpanContext, WideExtent, WideOffset, cluster_index_at_or_after, ranges_overlap,
    ruby_body_context,
};

pub(super) fn body_interval(start: WideOffset<Inline>, advance: InlineExtent) -> RubyBodyInterval {
    RubyBodyInterval {
        start,
        end: start.advanced_by(WideExtent::from_extent(advance)),
    }
}

/// Measure the interval enclosing the base characters at their exact inline positions.
pub(super) fn bounds_for_ruby_view(
    context: &RubySpanContext<'_>,
    line: &RubyLineView<'_>,
    range: &Range<usize>,
) -> Result<Option<RubyBodyInterval>, crate::ComposeError> {
    let paragraph = context.paragraph;
    let mut matching = line
        .clusters
        .iter()
        .zip(line.exact_inline.iter().copied())
        .filter(|(placement, _)| ranges_overlap(&placement.range, range));
    let Some((first, first_start)) = matching.next() else {
        return Ok(None);
    };
    let body = ruby_body_context(
        paragraph,
        context.style,
        cluster_index_at_or_after(paragraph, range.start)
            ..cluster_index_at_or_after(paragraph, range.end),
        context.line.start..context.line.end,
    )?;
    let advance = |placement: &ClusterPlacement| match placement.origin {
        PlacementOrigin::Cluster(ordinal) => body.body(ordinal),
        PlacementOrigin::Construct(_) => Ok(placement.advance),
    };
    let mut bounds = body_interval(first_start, advance(first)?);
    for (placement, start) in matching {
        bounds = bounds.include(body_interval(start, advance(placement)?));
    }
    Ok(Some(bounds))
}
