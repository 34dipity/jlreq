// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::vec::Vec;
use core::ops::Range;

use crate::axis::{Block, BlockExtent, ExactBlockExtent, Inline, WideExtent, WideOffset};
use crate::construct::{ConstructKind, is_math_operator, is_math_symbol};
use crate::layout::{ClusterPlacement, PlacementOrigin};
use crate::limits::{ComposeError, InvariantId};
use crate::model::{ClusterRole, WritingMode};
use crate::paragraph::Paragraph;
use crate::style::Style;

use super::adjustment::{
    cluster_own_advance, effective_cluster_body_advance, nested_cluster_body_advance,
};
use super::composition::{
    FuriwakeBodyInput, FuriwakeSegment, WarichuSegment, construct_block_start,
};
use super::cost::{
    FORMULA_BEFORE_OPERATOR_CHARGE, FORMULA_BEFORE_OTHER_CHARGE, WARICHU_IMBALANCE_CHARGE,
    component_sum, repeated_charge,
};
use super::placement::{PlacedBody, break_is_legal, local_orientation};
use super::ruby::{boundary_space_after, is_western_word_space};
use super::search::{cluster_index_at_or_after, tate_chu_yoko_cluster_range};

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

pub(super) fn furiwake_segment(
    paragraph: &Paragraph,
    input: FuriwakeBodyInput,
    line_end: usize,
) -> FuriwakeSegment {
    let FuriwakeBodyInput {
        source: range,
        columns,
        line_gap,
    } = input;
    let mut lanes = Vec::with_capacity(usize::from(columns));
    let start_offset = paragraph.text.clusters()[range.start].range().start;
    let end_offset = paragraph.text.clusters()[range.end.saturating_sub(1)]
        .range()
        .end;
    let mut start = range.start;
    for opportunity in paragraph.breaks.iter().filter(|opportunity| {
        start_offset < opportunity.offset() && opportunity.offset() < end_offset
    }) {
        let split = cluster_index_at_or_after(paragraph, opportunity.offset());
        lanes.push(start..split);
        start = split;
    }
    lanes.push(start..range.end);

    let widths: Vec<_> = lanes
        .iter()
        .map(|lane| construct_lane_width(paragraph, lane))
        .collect();
    let block_extents: Vec<_> = lanes
        .iter()
        .map(|lane| construct_lane_block_extent(paragraph, lane))
        .collect();
    let lane_extent = block_extents
        .iter()
        .copied()
        .map(ExactBlockExtent::from_extent)
        .fold(ExactBlockExtent::zero(), ExactBlockExtent::clamped_add);
    let gaps = lanes.windows(2).len();
    let block_extent = lane_extent.with_gaps(line_gap, gaps).narrow();
    let outer_space = if range.end < line_end {
        boundary_space_after(paragraph, range.end.saturating_sub(1))
    } else {
        0_i32
    };
    let advance = widths
        .iter()
        .copied()
        .max()
        .unwrap_or(0_i32)
        .saturating_add(outer_space);
    FuriwakeSegment {
        range,
        lanes,
        block_extents,
        line_gap,
        advance: WideExtent::<Inline>::from_wide(i64::from(advance)).narrow(),
        block_extent,
    }
}

pub(super) fn construct_lane_width(paragraph: &Paragraph, lane: &Range<usize>) -> i32 {
    lane.clone().fold(0_i32, |sum, ordinal| {
        let logical_end = tate_chu_yoko_cluster_range(paragraph, ordinal)
            .map_or_else(|| ordinal.saturating_add(1), |group| group.end);
        let boundary = if logical_end < lane.end {
            boundary_space_after(paragraph, ordinal)
        } else {
            0_i32
        };
        sum.saturating_add(nested_cluster_body_advance(paragraph, ordinal))
            .saturating_add(boundary)
    })
}

fn construct_lane_block_extent(paragraph: &Paragraph, lane: &Range<usize>) -> BlockExtent {
    paragraph.text.clusters()[lane.clone()]
        .iter()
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
            let logical_end = tate_chu_yoko_cluster_range(paragraph, ordinal)
                .map_or_else(|| ordinal.saturating_add(1), |group| group.end);
            let boundary = if logical_end < lane.end {
                boundary_space_after(paragraph, ordinal)
            } else {
                0_i32
            };
            let advance_units =
                nested_cluster_body_advance(paragraph, ordinal).saturating_add(boundary);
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
    let clusters = paragraph.text.clusters();
    let leading_bracket = (range.start == full_range.start)
        .then_some(range.start)
        .filter(|ordinal| {
            clusters
                .get(*ordinal)
                .is_some_and(|cluster| cluster.role() == Some(ClusterRole::WarichuBracket))
        });
    let trailing_ordinal = range.end.saturating_sub(1);
    let trailing_bracket = (range.end == full_range.end)
        .then_some(trailing_ordinal)
        .filter(|ordinal| {
            clusters
                .get(*ordinal)
                .is_some_and(|cluster| cluster.role() == Some(ClusterRole::WarichuBracket))
        });
    let interior_start = leading_bracket.map_or(range.start, |ordinal| ordinal.saturating_add(1));
    let interior_end = trailing_bracket.unwrap_or(range.end);
    let split = choose_warichu_split(paragraph, style, interior_start..interior_end);
    let first_lane = interior_start..split;
    let second_lane = split..interior_end;
    let first_width = warichu_lane_width(paragraph, &first_lane);
    let second_width = warichu_lane_width(paragraph, &second_lane);
    let leading_width =
        leading_bracket.map_or(0_i32, |ordinal| cluster_own_advance(paragraph, ordinal));
    let trailing_width =
        trailing_bracket.map_or(0_i32, |ordinal| cluster_own_advance(paragraph, ordinal));
    let outer_space = if range.end < line.end {
        boundary_space_after(paragraph, range.end.saturating_sub(1))
    } else {
        0_i32
    };
    let advance = leading_width
        .saturating_add(first_width.max(second_width))
        .saturating_add(trailing_width)
        .saturating_add(outer_space);
    WarichuSegment {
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
    if interior.end.saturating_sub(interior.start) < 2 {
        return interior.end;
    }
    let mut best = None;
    for require_declared in [true, false] {
        for split in interior.start.saturating_add(1)..interior.end {
            if tate_chu_yoko_cluster_range(paragraph, split)
                .is_some_and(|group| group.start < split)
            {
                continue;
            }
            let offset = paragraph.text.clusters()[split].range().start;
            let declared = paragraph
                .breaks
                .iter()
                .any(|opportunity| opportunity.offset() == offset);
            if require_declared != declared {
                continue;
            }
            let division = WarichuDivision {
                permitted: break_is_legal(paragraph, style, offset),
                first: warichu_lane_width(paragraph, &(interior.start..split)),
                second: warichu_lane_width(paragraph, &(split..interior.end)),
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

fn warichu_lane_width(paragraph: &Paragraph, lane: &Range<usize>) -> i32 {
    lane.clone().fold(0_i32, |sum, ordinal| {
        sum.saturating_add(warichu_member_advance(paragraph, ordinal, lane))
    })
}

pub(super) fn warichu_member_advance(
    paragraph: &Paragraph,
    ordinal: usize,
    lane: &Range<usize>,
) -> i32 {
    if is_western_word_space(paragraph, ordinal)
        && (ordinal == lane.start || ordinal.saturating_add(1) == lane.end)
    {
        return 0;
    }
    let logical_end = tate_chu_yoko_cluster_range(paragraph, ordinal)
        .map_or_else(|| ordinal.saturating_add(1), |group| group.end);
    debug_assert!(logical_end <= lane.end);
    let boundary = if logical_end == lane.end {
        0_i32
    } else {
        boundary_space_after(paragraph, ordinal)
    };
    effective_cluster_body_advance(paragraph, ordinal).saturating_add(boundary)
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
                advance: WideExtent::<Inline>::from_wide(i64::from(cluster_own_advance(
                    paragraph, ordinal,
                ))),
            },
            placed,
        )?;
    }

    let lane_inline = cursor.advanced_by(WideExtent::from_wide(i64::from(leading_width)));
    let first_block_extent = warichu_lane_block_extent(paragraph, &segment.first_lane);
    let second_block_extent = warichu_lane_block_extent(paragraph, &segment.second_lane);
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
    place_warichu_lane(
        paragraph,
        &segment.first_lane,
        ConstructOrigin {
            inline: lane_inline,
            block: first_block,
        },
        placed,
    )?;
    place_warichu_lane(
        paragraph,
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
    paragraph: &Paragraph,
    lane: &Range<usize>,
    origin: ConstructOrigin,
    placed: &mut PlacedBody,
) -> Result<(), ComposeError> {
    let ConstructOrigin { inline, block } = origin;
    let mut cursor = inline;
    for ordinal in lane.clone() {
        let advance_units = warichu_member_advance(paragraph, ordinal, lane);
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

fn warichu_lane_block_extent(paragraph: &Paragraph, lane: &Range<usize>) -> BlockExtent {
    paragraph.text.clusters()[lane.clone()]
        .iter()
        .map(|cluster| {
            cluster
                .size_override()
                .unwrap_or_else(|| paragraph.text.size())
                .block()
        })
        .max()
        .unwrap_or(BlockExtent::zero())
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
        let before = split.saturating_sub(start);
        let after = end.saturating_sub(split);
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
    let mut characters = paragraph.text.source()[cluster.range()].chars();
    let character = characters.next()?;
    characters.next().is_none().then_some(character)
}

pub(super) fn half_inline_size(paragraph: &Paragraph, cluster: &crate::Cluster) -> i32 {
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    size.half_rounded_up().inline_units()
}

pub(super) fn quarter_inline_size(paragraph: &Paragraph, cluster: &crate::Cluster) -> i32 {
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    size.half_rounded_up().half_rounded_up().inline_units()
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
