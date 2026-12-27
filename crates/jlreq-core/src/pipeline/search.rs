// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::ops::Range;

use crate::arith::{clamped_wide_difference, clamped_wide_sum};
use crate::axis::BlockExtent;
use crate::construct::ConstructKind;
use crate::limits::{ComposeError, CompositionResource};
use crate::model::WritingMode;
use crate::paragraph::{Alignment, Paragraph};
use crate::trace::SearchCost;

use super::adjustment::{
    LineMeasure, effective_cluster_body_advance, hanging_amount, line_end_space_after,
};
use super::composition::{LineInput, Node, ParagraphInput, PreparedParagraph};
use super::cost::line_overrun;
use super::placement::line_head_indent;
use super::ruby::{is_western_word_space, sets_nothing_at_a_line_head};

#[cfg(kani)]
mod kani_laws;

pub(super) const fn check_limit(
    resource: CompositionResource,
    limit: usize,
    observed: usize,
) -> Result<(), ComposeError> {
    if observed > limit {
        Err(ComposeError::new(resource, limit, observed))
    } else {
        Ok(())
    }
}

pub(super) fn search_candidate_precedes(cost: SearchCost, start: usize, current: Node) -> bool {
    (cost, start) < (current.cost, current.previous)
}

pub(super) fn search_lower_bound_exceeds(
    minimum_width: i64,
    available: i64,
    best_cost: SearchCost,
) -> bool {
    minimum_width > available
        && line_overrun(clamped_wide_difference(available, minimum_width)) > best_cost.overrun
}

pub(super) fn line_should_justify(
    alignment: Alignment,
    is_last: bool,
    remaining: i64,
    cluster_count: usize,
) -> bool {
    alignment == Alignment::Justify && !is_last && remaining.is_positive() && cluster_count > 1
}

pub(super) const fn line_adjustment_need(remaining: i64, justify: bool) -> i64 {
    if remaining.is_negative() || justify {
        remaining
    } else {
        0
    }
}

pub(super) fn fast_measure_line(prepared: &PreparedParagraph, input: LineInput<'_>) -> i64 {
    let LineInput {
        paragraph,
        style,
        context: line,
    } = input;
    let start = line.start;
    let end = line.end;
    let Some(last) = (start..end).next_back() else {
        return i64::from(line_head_indent(paragraph, style, line));
    };
    let head_sets_nothing = sets_nothing_at_a_line_head(paragraph, style, start);
    let total = range_sum(&prepared.natural_prefix, start, end);
    let last_natural = range_sum(&prepared.natural_prefix, last, end);
    let mut extent = clamped_wide_difference(total, last_natural);
    if !(is_western_word_space(paragraph, last) || (start == last && head_sets_nothing)) {
        extent = clamped_wide_sum(
            extent,
            i64::from(effective_cluster_body_advance(paragraph, last)),
        );
        extent = clamped_wide_sum(
            extent,
            i64::from(line_end_space_after(paragraph, style, last)),
        );
    }
    if let Some(next) = (start..end).nth(1).filter(|_| head_sets_nothing) {
        let head = range_sum(&prepared.natural_prefix, start, next);
        extent = clamped_wide_difference(extent, head);
    }
    let occupied = clamped_wide_sum(extent, i64::from(line_head_indent(paragraph, style, line)));
    super::ruby::width_with_sentence_space(input, occupied).0
}

pub(super) fn fast_width_after_available_reduction(
    prepared: &PreparedParagraph,
    input: LineInput<'_>,
    measure: LineMeasure,
) -> i64 {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let start = context.start;
    let end = context.end;
    let LineMeasure {
        natural: natural_extent,
        available,
    } = measure;
    let need = clamped_wide_difference(natural_extent, available);
    let Some(last) = (start..end).next_back().filter(|_| need > 0) else {
        return natural_extent;
    };
    let head_capacity = prepared
        .line_head_reduction
        .get(start)
        .copied()
        .unwrap_or(0);
    let internal_capacity = clamped_wide_difference(
        range_sum(&prepared.reduction_prefix, start, last),
        head_capacity,
    );
    let line_end_capacity = prepared.line_end_reduction.get(last).copied().unwrap_or(0);
    let capacity = clamped_wide_sum(internal_capacity.max(0), line_end_capacity);
    let reduced = clamped_wide_difference(natural_extent, need.min(capacity));
    clamped_wide_difference(
        reduced,
        hanging_amount(ParagraphInput { paragraph, style }, end, reduced, available),
    )
}

pub(super) struct WidthStep {
    pub(super) own: i64,
    pub(super) natural: i64,
    pub(super) capacity: i64,
}

impl WidthStep {
    pub(super) fn minimum(self, through: i64) -> Option<i64> {
        through.checked_add(i64::from(i32::MAX).checked_mul(3)?)?;
        let net = self.natural.checked_sub(self.capacity)?;
        (self.own >= 0 && self.capacity >= 0 && net >= 0 && through >= self.natural)
            .then_some(self.own.min(net))
    }
}

pub(super) fn fast_minimum_width(prepared: &PreparedParagraph, start: usize, end: usize) -> i64 {
    let Some(last) = end.checked_sub(1) else {
        return 0;
    };
    if start >= last || prepared.minimum_prefix.get(end).is_none() {
        return 0;
    }
    range_sum(&prepared.minimum_prefix, start, last)
}

pub(super) fn range_sum(prefix: &[i64], start: usize, end: usize) -> i64 {
    let end = prefix.get(end).copied().unwrap_or(i64::MAX);
    let start = prefix.get(start).copied().unwrap_or(0);
    clamped_wide_difference(end, start)
}

pub(super) fn cluster_index_at_or_after(paragraph: &Paragraph, offset: usize) -> usize {
    paragraph
        .text
        .clusters()
        .partition_point(|cluster| cluster.range().start < offset)
}

pub(super) fn tate_chu_yoko_cluster_range(
    paragraph: &Paragraph,
    ordinal: usize,
) -> Option<Range<usize>> {
    if paragraph.writing_mode != WritingMode::VerticalRl {
        return None;
    }
    paragraph.text.clusters().get(ordinal)?;
    let (_, construct) = paragraph.find_construct_containing(ordinal, |construct| {
        matches!(construct.structure(), ConstructKind::TateChuYoko(_))
    })?;
    let ConstructKind::TateChuYoko(range) = construct.structure() else {
        return None;
    };
    Some(
        cluster_index_at_or_after(paragraph, range.start)
            ..cluster_index_at_or_after(paragraph, range.end),
    )
}

/// A line consumes the outermost note once, even when a nested note was declared first.
/// The parent chain visits the innermost construct first.
pub(super) fn warichu_cluster_range(paragraph: &Paragraph, ordinal: usize) -> Option<Range<usize>> {
    paragraph.text.clusters().get(ordinal)?;
    let mut outer = None;
    paragraph.visit_constructs_containing(ordinal, |_, construct| {
        if let ConstructKind::Warichu(range) = construct.structure() {
            outer = Some(range.clone());
        }
    });
    let range = outer?;
    Some(
        cluster_index_at_or_after(paragraph, range.start)
            ..cluster_index_at_or_after(paragraph, range.end),
    )
}

/// A single row inside a warichu uses the positions of the enclosing subline.
pub(super) fn furiwake_cluster_range(
    paragraph: &Paragraph,
    ordinal: usize,
) -> Option<(Range<usize>, u16, BlockExtent)> {
    paragraph.text.clusters().get(ordinal)?;
    let (_, construct) = paragraph.find_construct_containing(ordinal, |construct| {
        matches!(construct.structure(), ConstructKind::Furiwake { .. })
    })?;
    let ConstructKind::Furiwake {
        range,
        columns,
        line_gap,
    } = construct.structure()
    else {
        return None;
    };
    let row = cluster_index_at_or_after(paragraph, range.start)
        ..cluster_index_at_or_after(paragraph, range.end);
    if *columns == 1
        && warichu_cluster_range(paragraph, ordinal)
            .is_some_and(|note| note.start <= row.start && row.end <= note.end)
    {
        return None;
    }
    Some((row, *columns, *line_gap))
}

pub(super) struct JidoriDeclaration<'a> {
    pub(super) construct: usize,
    pub(super) range: &'a Range<usize>,
    pub(super) cells: u16,
}

pub(super) fn selected_jidori(
    paragraph: &Paragraph,
    ordinal: usize,
) -> Option<JidoriDeclaration<'_>> {
    paragraph.text.clusters().get(ordinal)?;
    let (index, construct) = paragraph.find_construct_containing(ordinal, |construct| {
        matches!(construct.structure(), ConstructKind::Jidori { .. })
    })?;
    let ConstructKind::Jidori { range, cells } = construct.structure() else {
        return None;
    };
    Some(JidoriDeclaration {
        construct: index,
        range,
        cells: *cells,
    })
}

pub(super) fn jidori_cluster_range(
    paragraph: &Paragraph,
    ordinal: usize,
) -> Option<(Range<usize>, u16)> {
    let JidoriDeclaration { range, cells, .. } = selected_jidori(paragraph, ordinal)?;
    Some((
        cluster_index_at_or_after(paragraph, range.start)
            ..cluster_index_at_or_after(paragraph, range.end),
        cells,
    ))
}

pub(super) fn is_internal_jidori_boundary(paragraph: &Paragraph, ordinal: usize) -> bool {
    let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
        return false;
    };
    let boundary = cluster.range().end;
    paragraph
        .find_construct_containing(ordinal, |construct| {
            matches!(construct.structure(), ConstructKind::Jidori { range, .. }
                if range.start < boundary && boundary < range.end)
        })
        .is_some()
}

pub(super) fn is_internal_stacked_boundary(paragraph: &Paragraph, ordinal: usize) -> bool {
    let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
        return false;
    };
    let boundary = cluster.range().end;
    paragraph
        .find_construct_containing(ordinal, |construct| {
            matches!(
                construct.structure(),
                ConstructKind::Warichu(range) | ConstructKind::Furiwake { range, .. }
                    if range.start < boundary && boundary < range.end
            )
        })
        .is_some()
}

pub(super) fn formula_cluster_range(paragraph: &Paragraph, ordinal: usize) -> Option<Range<usize>> {
    paragraph.text.clusters().get(ordinal)?;
    let (_, construct) = paragraph.find_construct_containing(ordinal, |construct| {
        matches!(construct.structure(), ConstructKind::Formula(_))
    })?;
    let ConstructKind::Formula(range) = construct.structure() else {
        return None;
    };
    Some(
        cluster_index_at_or_after(paragraph, range.start)
            ..cluster_index_at_or_after(paragraph, range.end),
    )
}

pub(super) fn is_internal_furiwake_offset(paragraph: &Paragraph, offset: usize) -> bool {
    let boundary = cluster_index_at_or_after(paragraph, offset);
    boundary.checked_sub(1).is_some_and(|ordinal| {
        paragraph
            .find_construct_containing(ordinal, |construct| {
                matches!(construct.structure(), ConstructKind::Furiwake { range, .. }
                    if range.start < offset && offset < range.end)
            })
            .is_some()
    })
}
