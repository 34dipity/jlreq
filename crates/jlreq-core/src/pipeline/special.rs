// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::vec::Vec;
use core::ops::Range;

use crate::arith::clamped_metric_sum;
use crate::axis::{Block, BlockExtent, ExactBlockExtent, Inline, WideExtent, WideOffset};
use crate::construct::{ConstructKind, is_math_operator, is_math_symbol};
use crate::layout::{ClusterPlacement, PlacementOrigin};
use crate::limits::{ComposeError, InvariantId};
use crate::model::{ClusterRole, WritingMode};
use crate::paragraph::Paragraph;
use crate::style::Style;

use super::adjustment::{
    cluster_own_advance, effective_cluster_advance_on_line_without_ruby,
    nested_cluster_body_advance,
};
use super::composition::{
    FuriwakeBodyInput, FuriwakeSegment, ParagraphInput, WarichuSegment, construct_block_start,
};
use super::cost::{
    FORMULA_BEFORE_OPERATOR_CHARGE, FORMULA_BEFORE_OTHER_CHARGE, WARICHU_IMBALANCE_CHARGE,
    component_sum, repeated_charge,
};
use super::placement::{PlacedBody, break_is_legal, local_orientation};
use super::ruby::{boundary_space_after_with_style, is_western_word_space};
use super::search::{
    cluster_index_at_or_after, furiwake_cluster_range, tate_chu_yoko_cluster_range,
};

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

fn furiwake_lanes(paragraph: &Paragraph, furiwake: &FuriwakeBodyInput) -> Vec<Range<usize>> {
    let range = &furiwake.source;
    let mut lanes = Vec::with_capacity(usize::from(furiwake.columns));
    let mut start = range.start;
    if let Some([first, .., last]) = paragraph.text.clusters().get(range.clone()) {
        let begin = first.range().start;
        let end = last.range().end;
        for opportunity in paragraph
            .breaks
            .iter()
            .filter(|item| begin < item.offset() && item.offset() < end)
        {
            let split = cluster_index_at_or_after(paragraph, opportunity.offset());
            lanes.push(start..split);
            start = split;
        }
    }
    lanes.push(start..range.end);
    lanes
}

fn lane_block_extents(paragraph: &Paragraph, lanes: &[Range<usize>]) -> Vec<BlockExtent> {
    lanes
        .iter()
        .map(|lane| construct_lane_block_extent(paragraph, lane))
        .collect()
}

fn stacked_block_extent(lanes: &[BlockExtent], line_gap: BlockExtent) -> BlockExtent {
    let lane_extent = lanes
        .iter()
        .copied()
        .map(ExactBlockExtent::from_extent)
        .fold(ExactBlockExtent::zero(), ExactBlockExtent::clamped_add);
    let gaps = lanes.windows(2).len();
    lane_extent.with_gaps(line_gap, gaps).narrow()
}

/// The block extent of a furiwake, which no style changes.
pub(super) fn furiwake_block_extent(
    paragraph: &Paragraph,
    furiwake: &FuriwakeBodyInput,
) -> BlockExtent {
    let lanes = furiwake_lanes(paragraph, furiwake);
    stacked_block_extent(&lane_block_extents(paragraph, &lanes), furiwake.line_gap)
}

pub(super) fn furiwake_segment(
    paragraph: &Paragraph,
    furiwake: FuriwakeBodyInput,
    line_end: usize,
) -> FuriwakeSegment {
    let style = &Style::default();
    measure_furiwake(ParagraphInput { paragraph, style }, furiwake, line_end)
}

pub(super) fn measure_furiwake(
    input: ParagraphInput<'_>,
    furiwake: FuriwakeBodyInput,
    line_end: usize,
) -> FuriwakeSegment {
    let ParagraphInput { paragraph, style } = input;
    let lanes = furiwake_lanes(paragraph, &furiwake);
    let widths = lanes
        .iter()
        .map(|lane| construct_lane_width(paragraph, style, lane));
    let after = outer_space(paragraph, style, &furiwake.source, line_end);
    let advance = clamped_metric_sum(widths.max().unwrap_or(0_i32), after);
    let block_extents = lane_block_extents(paragraph, &lanes);
    FuriwakeSegment {
        style: *style,
        range: furiwake.source,
        lanes,
        block_extent: stacked_block_extent(&block_extents, furiwake.line_gap),
        block_extents,
        line_gap: furiwake.line_gap,
        advance: WideExtent::<Inline>::from_wide(i64::from(advance)).narrow(),
    }
}

fn outer_space(paragraph: &Paragraph, style: &Style, range: &Range<usize>, line_end: usize) -> i32 {
    range
        .clone()
        .next_back()
        .filter(|_| range.end < line_end)
        .map_or(0, |last| {
            boundary_space_after_with_style(paragraph, style, last)
        })
}

fn lane_boundary(paragraph: &Paragraph, style: &Style, ordinal: usize, end: usize) -> i32 {
    let inside = tate_chu_yoko_cluster_range(paragraph, ordinal).map_or_else(
        || ordinal.checked_add(1).is_some_and(|next| next < end),
        |group| group.end < end,
    );
    if inside {
        boundary_space_after_with_style(paragraph, style, ordinal)
    } else {
        0
    }
}

fn construct_lane_width(paragraph: &Paragraph, style: &Style, lane: &Range<usize>) -> i32 {
    lane.clone().fold(0_i32, |sum, ordinal| {
        let body = nested_cluster_body_advance(paragraph, ordinal);
        clamped_metric_sum(
            clamped_metric_sum(sum, body),
            lane_boundary(paragraph, style, ordinal, lane.end),
        )
    })
}

fn construct_lane_block_extent(paragraph: &Paragraph, lane: &Range<usize>) -> BlockExtent {
    paragraph
        .text
        .clusters()
        .iter()
        .take(lane.end)
        .skip(lane.start)
        .map(|cluster| {
            cluster
                .size_override()
                .unwrap_or_else(|| paragraph.text.size())
                .block()
        })
        .max()
        .unwrap_or(BlockExtent::zero())
}

#[derive(Clone, Copy)]
pub(super) struct ConstructPlacement<'a> {
    pub(super) paragraph: &'a Paragraph,
    pub(super) inline: WideOffset<Inline>,
    pub(super) line_extent: BlockExtent,
}

#[derive(Clone, Copy)]
struct ConstructOrigin {
    inline: WideOffset<Inline>,
    block: WideOffset<Block>,
}

#[derive(Clone, Copy)]
struct MemberGeometry {
    origin: ConstructOrigin,
    advance: WideExtent<Inline>,
}

pub(super) fn place_furiwake_segment(
    input: ConstructPlacement<'_>,
    segment: &FuriwakeSegment,
    placed: &mut PlacedBody,
) -> Result<(), ComposeError> {
    let ConstructPlacement {
        paragraph,
        inline,
        line_extent,
    } = input;
    let end = segment
        .lanes
        .iter()
        .try_fold(segment.range.start, |start, lane| {
            (lane.start == start && !lane.is_empty()).then_some(lane.end)
        });
    if segment.lanes.len() != segment.block_extents.len()
        || end != Some(segment.range.end)
        || paragraph
            .text
            .clusters()
            .get(segment.range.clone())
            .is_none()
    {
        return Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    }
    let mut block =
        construct_block_start(paragraph.writing_mode, line_extent, segment.block_extent);
    if paragraph.writing_mode == WritingMode::VerticalRl {
        block = block.advanced_by(WideExtent::from_extent(segment.block_extent));
    }
    for (lane, depth) in segment.lanes.iter().zip(&segment.block_extents) {
        let mut cursor = inline;
        for ordinal in lane.clone() {
            let advance_units = clamped_metric_sum(
                nested_cluster_body_advance(paragraph, ordinal),
                lane_boundary(paragraph, &segment.style, ordinal, lane.end),
            );
            let advance = WideExtent::<Inline>::from_wide(i64::from(advance_units));
            place_construct_member(
                paragraph,
                ordinal,
                MemberGeometry {
                    origin: ConstructOrigin {
                        inline: cursor,
                        block,
                    },
                    advance,
                },
                placed,
            )?;
            cursor = cursor.advanced_by(advance);
        }
        let step = depth.clamped_add(segment.line_gap);
        match paragraph.writing_mode {
            WritingMode::HorizontalTb => {
                block = block.advanced_by(WideExtent::from_extent(step));
            },
            WritingMode::VerticalRl => {
                block = block.retreated_by(WideExtent::from_extent(step));
            },
        }
    }
    Ok(())
}

fn place_construct_member(
    paragraph: &Paragraph,
    ordinal: usize,
    geometry: MemberGeometry,
    placed: &mut PlacedBody,
) -> Result<(), ComposeError> {
    let MemberGeometry {
        origin: ConstructOrigin { inline, block },
        advance,
    } = geometry;
    let cluster = paragraph
        .text
        .clusters()
        .get(ordinal)
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let frame = cluster
        .frame_override()
        .unwrap_or_else(|| paragraph.text.frame());
    let (writing_mode, transform) = local_orientation(paragraph, ordinal, frame);
    placed.push(inline, |inline| ClusterPlacement {
        origin: PlacementOrigin::Cluster(ordinal),
        range: cluster.range(),
        inline,
        block: block.narrow(),
        advance: advance.narrow(),
        size,
        frame,
        writing_mode,
        transform,
    });
    Ok(())
}

pub(super) fn warichu_segment(
    paragraph: &Paragraph,
    style: &Style,
    full_range: Range<usize>,
    line: Range<usize>,
) -> WarichuSegment {
    let range = full_range.start.max(line.start)..full_range.end.min(line.end);
    let bracket = |ordinal: &usize| {
        paragraph
            .text
            .clusters()
            .get(*ordinal)
            .is_some_and(|cluster| cluster.role() == Some(ClusterRole::WarichuBracket))
    };
    let mut interior = range.clone();
    let leading_bracket = if range.start == full_range.start && bracket(&range.start) {
        interior.next()
    } else {
        None
    };
    let trailing_bracket = interior
        .clone()
        .next_back()
        .filter(|ordinal| range.end == full_range.end && bracket(ordinal));
    if let Some(last) = trailing_bracket {
        interior.end = last;
    }
    let split = choose_warichu_split(paragraph, style, interior.clone());
    let first_lane = interior.start..split;
    let second_lane = split..interior.end;
    let first_width = warichu_lane_width(paragraph, style, &first_lane);
    let second_width = warichu_lane_width(paragraph, style, &second_lane);
    let leading_width =
        leading_bracket.map_or(0_i32, |ordinal| cluster_own_advance(paragraph, ordinal));
    let trailing_width =
        trailing_bracket.map_or(0_i32, |ordinal| cluster_own_advance(paragraph, ordinal));
    let advance = [
        first_width.max(second_width),
        trailing_width,
        outer_space(paragraph, style, &range, line.end),
    ]
    .into_iter()
    .fold(leading_width, clamped_metric_sum);
    WarichuSegment {
        style: *style,
        range,
        leading_bracket,
        first_lane,
        second_lane,
        trailing_bracket,
        first_width: WideExtent::<Inline>::from_wide(i64::from(first_width)).narrow(),
        second_width: WideExtent::<Inline>::from_wide(i64::from(second_width)).narrow(),
        advance: WideExtent::<Inline>::from_wide(i64::from(advance)).narrow(),
    }
}

#[derive(Clone, Copy)]
struct WarichuDivision {
    permitted: bool,
    first: i32,
    second: i32,
}

impl WarichuDivision {
    const fn improves(self, earlier: Self) -> bool {
        if self.permitted != earlier.permitted {
            return self.permitted;
        }
        let ordered = self.second <= self.first;
        if ordered != (earlier.second <= earlier.first) {
            return ordered;
        }
        self.first.abs_diff(self.second) < earlier.first.abs_diff(earlier.second)
    }
}

pub(super) fn choose_warichu_split(
    paragraph: &Paragraph,
    style: &Style,
    interior: Range<usize>,
) -> usize {
    if interior.len() < 2 {
        return interior.end;
    }
    let mut best = None;
    for require_declared in [true, false] {
        for (split, cluster) in paragraph
            .text
            .clusters()
            .iter()
            .enumerate()
            .take(interior.end)
            .skip(interior.start)
            .skip(1)
        {
            if tate_chu_yoko_cluster_range(paragraph, split)
                .is_some_and(|group| group.start < split)
            {
                continue;
            }
            let offset = cluster.range().start;
            let declared = paragraph
                .breaks
                .iter()
                .any(|opportunity| opportunity.offset() == offset);
            if require_declared != declared {
                continue;
            }
            let division = WarichuDivision {
                permitted: break_is_legal(paragraph, style, offset),
                first: warichu_lane_width(paragraph, style, &(interior.start..split)),
                second: warichu_lane_width(paragraph, style, &(split..interior.end)),
            };
            if best.is_none_or(|(_, earlier)| division.improves(earlier)) {
                best = Some((split, division));
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map_or(interior.end, |(split, _)| split)
}

fn warichu_lane_width(paragraph: &Paragraph, style: &Style, lane: &Range<usize>) -> i32 {
    lane.clone().fold(0_i32, |sum, ordinal| {
        clamped_metric_sum(sum, warichu_member_advance(paragraph, style, ordinal, lane))
    })
}

fn warichu_member_advance(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
    lane: &Range<usize>,
) -> i32 {
    if is_western_word_space(paragraph, ordinal)
        && (ordinal == lane.start || ordinal.checked_add(1) == Some(lane.end))
    {
        return 0;
    }
    debug_assert!(
        ordinal < lane.end
            && tate_chu_yoko_cluster_range(paragraph, ordinal)
                .is_none_or(|group| group.end <= lane.end)
    );
    let body = if furiwake_cluster_range(paragraph, ordinal).is_some() {
        let source = 0..paragraph.text.clusters().len();
        effective_cluster_advance_on_line_without_ruby(paragraph, style, ordinal, &source)
    } else {
        nested_cluster_body_advance(paragraph, ordinal)
    };
    clamped_metric_sum(body, lane_boundary(paragraph, style, ordinal, lane.end))
}

fn check_warichu_lanes(
    paragraph: &Paragraph,
    segment: &WarichuSegment,
) -> Result<(), ComposeError> {
    let mut interior = segment.range.clone();
    if paragraph.text.clusters().get(interior.clone()).is_none()
        || (segment.leading_bracket.is_some() && segment.leading_bracket != interior.next())
        || (segment.trailing_bracket.is_some() && segment.trailing_bracket != interior.next_back())
        || segment.first_lane.start != interior.start
        || segment.first_lane.end != segment.second_lane.start
        || segment.second_lane.end != interior.end
        || !(interior.start..=interior.end).contains(&segment.first_lane.end)
    {
        return Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    }
    Ok(())
}

pub(super) fn place_warichu_segment(
    input: ConstructPlacement<'_>,
    segment: &WarichuSegment,
    placed: &mut PlacedBody,
) -> Result<(), ComposeError> {
    let ConstructPlacement {
        paragraph,
        inline: cursor,
        line_extent,
    } = input;
    check_warichu_lanes(paragraph, segment)?;
    let leading_width = segment
        .leading_bracket
        .map_or(0_i32, |ordinal| cluster_own_advance(paragraph, ordinal));
    if let Some(ordinal) = segment.leading_bracket {
        place_construct_member(
            paragraph,
            ordinal,
            MemberGeometry {
                origin: ConstructOrigin {
                    inline: cursor,
                    block: WideOffset::zero(),
                },
                advance: WideExtent::<Inline>::from_wide(i64::from(leading_width)),
            },
            placed,
        )?;
    }

    let lane_inline = cursor.advanced_by(WideExtent::from_wide(i64::from(leading_width)));
    let first_block_extent = construct_lane_block_extent(paragraph, &segment.first_lane);
    let second_block_extent = construct_lane_block_extent(paragraph, &segment.second_lane);
    let total_block_extent = first_block_extent.clamped_add(second_block_extent);
    let mut first_block =
        construct_block_start(paragraph.writing_mode, line_extent, total_block_extent);
    if paragraph.writing_mode == WritingMode::VerticalRl {
        first_block = first_block.advanced_by(WideExtent::from_extent(total_block_extent));
    }
    let second_block = match paragraph.writing_mode {
        WritingMode::HorizontalTb => {
            first_block.advanced_by(WideExtent::from_extent(first_block_extent))
        },
        WritingMode::VerticalRl => {
            first_block.retreated_by(WideExtent::from_extent(first_block_extent))
        },
    };
    let style = &segment.style;
    place_warichu_lane(
        ParagraphInput { paragraph, style },
        &segment.first_lane,
        ConstructOrigin {
            inline: lane_inline,
            block: first_block,
        },
        placed,
    )?;
    place_warichu_lane(
        ParagraphInput { paragraph, style },
        &segment.second_lane,
        ConstructOrigin {
            inline: lane_inline,
            block: second_block,
        },
        placed,
    )?;

    if let Some(ordinal) = segment.trailing_bracket {
        let inline = lane_inline.advanced_by(WideExtent::from_extent(
            segment.first_width.max(segment.second_width),
        ));
        place_construct_member(
            paragraph,
            ordinal,
            MemberGeometry {
                origin: ConstructOrigin {
                    inline,
                    block: WideOffset::zero(),
                },
                advance: WideExtent::<Inline>::from_wide(i64::from(cluster_own_advance(
                    paragraph, ordinal,
                ))),
            },
            placed,
        )?;
    }
    Ok(())
}

fn place_warichu_lane(
    input: ParagraphInput<'_>,
    lane: &Range<usize>,
    origin: ConstructOrigin,
    placed: &mut PlacedBody,
) -> Result<(), ComposeError> {
    let ParagraphInput { paragraph, style } = input;
    let ConstructOrigin { inline, block } = origin;
    let mut cursor = inline;
    for ordinal in lane.clone() {
        let advance_units = warichu_member_advance(paragraph, style, ordinal, lane);
        let advance = WideExtent::<Inline>::from_wide(i64::from(advance_units));
        place_construct_member(
            paragraph,
            ordinal,
            MemberGeometry {
                origin: ConstructOrigin {
                    inline: cursor,
                    block,
                },
                advance,
            },
            placed,
        )?;
        cursor = cursor.advanced_by(advance);
    }
    Ok(())
}

/// What a break at `offset` costs for dividing warichu (割注): for each warichu whose range holds the offset strictly inside it, [`WARICHU_IMBALANCE_CHARGE`] for each cluster by which one part outnumbers the other.
pub(super) fn warichu_break_penalty(paragraph: &Paragraph, offset: usize) -> u64 {
    let boundary = cluster_index_at_or_after(paragraph, offset);
    let Some(cluster) = boundary.checked_sub(1) else {
        return 0;
    };
    let mut penalty = 0_u64;
    paragraph.visit_constructs_containing(cluster, |_, construct| {
        let ConstructKind::Warichu(range) = construct.structure() else {
            return;
        };
        if !(range.start < offset && offset < range.end) {
            return;
        }
        let start = cluster_index_at_or_after(paragraph, range.start);
        let split = cluster_index_at_or_after(paragraph, offset);
        let end = cluster_index_at_or_after(paragraph, range.end);
        let before = (start..split).len();
        let after = (split..end).len();
        penalty = component_sum(
            penalty,
            repeated_charge(before.abs_diff(after), WARICHU_IMBALANCE_CHARGE),
        );
    });
    penalty
}

/// What a break at `offset` costs inside §3.7.4's independent formula line, a formula spanning the paragraph's whole source: nothing before a math symbol (cl-17), [`FORMULA_BEFORE_OPERATOR_CHARGE`] before a math operator (cl-18), and [`FORMULA_BEFORE_OTHER_CHARGE`] before anything else.
///
/// What stands after the break is the cluster that begins at `offset`, and it is a math symbol or a math operator by the test that sets a cluster of a formula one em wide and spaces it as one: its source text is a single scalar value Appendix A lists in the class, looked up as classification looks a key up.
/// A cluster of more than one scalar value is neither, whatever its first scalar is (docs/decisions/line-break-cost.md).
pub(super) fn formula_break_penalty(paragraph: &Paragraph, offset: usize) -> u64 {
    let boundary = cluster_index_at_or_after(paragraph, offset);
    let is_independent_formula = boundary.checked_sub(1).is_some_and(|ordinal| {
        paragraph
            .find_construct_containing(ordinal, |construct| {
                matches!(
                    construct.structure(),
                    ConstructKind::Formula(range)
                        if range.start == 0
                            && range.end == paragraph.text.source().len()
                            && range.start < offset
                            && offset < range.end
                )
            })
            .is_some()
    });
    if !is_independent_formula {
        return 0;
    }
    let after = paragraph
        .text
        .clusters()
        .get(boundary)
        .and_then(|cluster| single_cluster_character(paragraph, cluster));
    if after.is_some_and(is_math_symbol) {
        0
    } else if after.is_some_and(is_math_operator) {
        FORMULA_BEFORE_OPERATOR_CHARGE
    } else {
        FORMULA_BEFORE_OTHER_CHARGE
    }
}

pub(super) fn single_cluster_character(
    paragraph: &Paragraph,
    cluster: &crate::Cluster,
) -> Option<char> {
    let mut characters = paragraph.text.source().get(cluster.range())?.chars();
    let character = characters.next()?;
    characters.next().is_none().then_some(character)
}

pub(super) fn half_inline_size(paragraph: &Paragraph, cluster: &crate::Cluster) -> i32 {
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    crate::axis::segment_units(size.half_rounded_up().inline())
}

pub(super) fn quarter_inline_size(paragraph: &Paragraph, cluster: &crate::Cluster) -> i32 {
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    crate::axis::segment_units(size.half_rounded_up().half_rounded_up().inline())
}

pub(super) fn is_opening_bracket(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::OPENING_BRACKET)
}

pub(super) fn is_closing_bracket(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::CLOSING_BRACKET)
}

pub(super) fn is_full_stop(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::FULL_STOP)
}

pub(super) fn is_comma(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::COMMA)
}

pub(super) fn is_middle_dot(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::MIDDLE_DOT)
}

/// Place a tate-chu-yoko group's members side by side across the column.
///
/// §3.2.5 sets the string solid from left to right and then aligns it to the center of the vertical line.
/// The line is the block extent, not the paragraph's em: centering on the line's block origin put the run half its own width before the line began, which lands inside the line only when the run is exactly two members wide.
/// Every block coordinate this places is an offset from the line's block origin, as [`construct_block_start`] answers it.
pub(super) fn place_tate_chu_yoko_group(
    input: ConstructPlacement<'_>,
    members: Range<usize>,
    horizontal_width: BlockExtent,
    placed: &mut PlacedBody,
) -> Result<(), ComposeError> {
    let ConstructPlacement {
        paragraph,
        inline,
        line_extent,
    } = input;
    let mut edge = construct_block_start(paragraph.writing_mode, line_extent, horizontal_width);
    let clusters = paragraph
        .text
        .clusters()
        .get(members.clone())
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    for (ordinal, cluster) in members.zip(clusters) {
        let size = cluster
            .size_override()
            .unwrap_or_else(|| paragraph.text.size());
        let frame = cluster
            .frame_override()
            .unwrap_or_else(|| paragraph.text.frame());
        let (writing_mode, transform) = local_orientation(paragraph, ordinal, frame);
        let advance = WideExtent::<Block>::from_wide(i64::from(cluster.advance_units()));

        let block = match paragraph.writing_mode {
            WritingMode::HorizontalTb => edge,
            WritingMode::VerticalRl => edge.advanced_by(advance),
        };
        placed.push(inline, |inline| ClusterPlacement {
            origin: PlacementOrigin::Cluster(ordinal),
            range: cluster.range(),
            inline,
            block: block.narrow(),
            advance: cluster.advance(),
            size,
            frame,
            writing_mode,
            transform,
        });
        edge = edge.advanced_by(advance);
    }
    Ok(())
}
