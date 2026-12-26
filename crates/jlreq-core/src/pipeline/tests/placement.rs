// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Placement: attachment and construct geometry, tabs, kinsoku, break legality, and local orientation.

use alloc::{vec, vec::Vec};
use core::ops::Range;

use crate::axis::{Block, BlockExtent, Inline, WideOffset};
use crate::construct::Construct;
use crate::index::TypedIndex as _;
use crate::model::{Cluster, ClusterRole, Frame, ShapedText, Size, WritingMode};
use crate::paragraph::{Break, Paragraph, Widow};
use crate::pipeline::adjustment::{
    effective_cluster_advance_on_line_without_ruby, effective_cluster_body_advance,
};
use crate::pipeline::composition::{
    FuriwakeBodyInput, FuriwakeSegment, LineContext, ParagraphInput,
};
use crate::pipeline::placement::{
    AttachmentInput, ExactLine, PlacedBody, add_widow_diagnostic, annotation_cluster_count,
    bounds_for_range, break_is_legal, c_3_relaxes_boundary, cl_08_same_kind, common_prohibition,
    kinsoku_level_bit, local_orientation, measure_line, place_attachments, placement_inline_end,
    proportional_shares, range_fits_line, reclassified_break_class, widow_penalty,
};
use crate::pipeline::special::{
    ConstructPlacement, choose_warichu_split, formula_break_penalty, measure_furiwake,
    place_furiwake_segment, place_warichu_segment, warichu_break_penalty, warichu_segment,
};
use crate::style::{
    GroupedNumeralBeforeWestern, IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism,
    Remainder, Style,
};

use super::{line, mapped_text, placement, text};

/// A furiwake under the default style, on a line that ends at `line_end`.
fn measured_furiwake(
    paragraph: &Paragraph,
    furiwake: FuriwakeBodyInput,
    line_end: usize,
) -> FuriwakeSegment {
    let style = &Style::default();
    measure_furiwake(ParagraphInput { paragraph, style }, furiwake, line_end)
}

/// A furiwake of one subline.
const fn one_lane(source: Range<usize>) -> FuriwakeBodyInput {
    FuriwakeBodyInput {
        source,
        columns: 1,
        line_gap: BlockExtent::zero(),
    }
}

/// Pick the lexicographically greatest admissible rounding from the requested end.
fn quota_winner(total: i32, weights: [i32; 3], side: Remainder) -> Option<[i32; 3]> {
    let positive = weights.map(|weight| weight.max(0_i32));
    let sum = positive.iter().sum::<i32>();
    if sum == 0_i32 {
        return Some([0; 3]);
    }
    let scaled = positive.map(|value| value.checked_mul(total));
    let [Some(a), Some(b), Some(c)] = scaled else {
        return None;
    };
    let choices = |value: i32| {
        let lower = value.checked_div(sum)?;
        let upper = lower.checked_add(i32::from(value.checked_rem(sum)? != 0_i32))?;
        Some([lower, upper])
    };
    let [first, middle, last] = [choices(a)?, choices(b)?, choices(c)?];
    first
        .into_iter()
        .flat_map(|head| middle.into_iter().map(move |center| [head, center]))
        .flat_map(|[head, center]| last.into_iter().map(move |tail| [head, center, tail]))
        .filter(|candidate| candidate.iter().sum::<i32>() == total)
        .max_by_key(|&[head, center, tail]| match side {
            Remainder::Leading => [head, center, tail],
            Remainder::Trailing => [tail, center, head],
        })
}

#[test]
fn every_weight_triple_selects_the_first_admissible_rounding_in_order() {
    let mut checked = 0_usize;
    for total in 0_i32..=31_i32 {
        for first in [-1_i32, 1_i32] {
            for second in 0_i32..=7_i32 {
                for third in 0_i32..=7_i32 {
                    let weights = [first, second, third];
                    for side in [Remainder::Leading, Remainder::Trailing] {
                        match side {
                            Remainder::Leading | Remainder::Trailing => {},
                        }
                        let expected = quota_winner(total, weights, side).expect("rounding exists");
                        let actual = proportional_shares(i64::from(total), &weights, side);
                        assert_eq!(
                            actual, expected,
                            "total {total}, weights {weights:?}, {side:?}"
                        );
                        checked = checked.checked_add(1).expect("finite product");
                    }
                }
            }
        }
    }
    assert_eq!(checked, 8_192);
}

#[test]
fn proportional_shares_are_exact_bounded_and_directional() {
    assert_eq!(
        proportional_shares(5, &[1_i32, 1_i32, 1_i32], Remainder::Leading),
        [2_i32, 2_i32, 1_i32]
    );
    assert_eq!(
        proportional_shares(5, &[1_i32, 1_i32, 1_i32], Remainder::Trailing),
        [1_i32, 2_i32, 2_i32]
    );
    assert_eq!(
        proportional_shares(4, &[1_i32, -1_i32, 2_i32], Remainder::Leading),
        [2_i32, 0_i32, 2_i32]
    );
    assert_eq!(
        proportional_shares(4, &[1_i32, -1_i32, 2_i32], Remainder::Trailing),
        [1_i32, 0_i32, 3_i32]
    );
    assert_eq!(
        proportional_shares(6_i64, &[2_i32, 1_i32, 1_i32], Remainder::Leading),
        [3_i32, 2_i32, 1_i32]
    );
    assert_eq!(
        proportional_shares(6_i64, &[2_i32, 1_i32, 1_i32], Remainder::Trailing),
        [3_i32, 1_i32, 2_i32]
    );
    assert_eq!(
        proportional_shares(1_i64, &[-1_i32, 1_i32, 1_i32], Remainder::Leading),
        [0_i32, 1_i32, 0_i32]
    );
    assert_eq!(
        proportional_shares(1_i64, &[-1_i32, 1_i32, 1_i32], Remainder::Trailing),
        [0_i32, 0_i32, 1_i32]
    );
    assert_eq!(
        proportional_shares(0, &[1_i32, 2_i32], Remainder::Leading),
        [0_i32, 0_i32]
    );
    assert_eq!(
        proportional_shares(5, &[0_i32, -1_i32], Remainder::Leading),
        [0_i32, 0_i32]
    );
    assert_eq!(proportional_shares(5, &[], Remainder::Leading), []);
    assert_eq!(
        proportional_shares(i64::MAX, &[i32::MAX, i32::MAX], Remainder::Leading),
        [i32::MAX, i32::MAX]
    );
}

#[test]
fn placement_bounds_annotation_counts_and_line_fit_use_closed_ranges() {
    let fixture_line = line(
        0..3,
        vec![
            placement(
                0,
                &Cluster::new(0..1, crate::InlineExtent::from_units(5)),
                crate::InlineOffset::from_units(10),
                crate::CoordinateTransform::Identity,
            )
            .expect("fixture placement has a positive character size"),
            placement(
                1,
                &Cluster::new(1..2, crate::InlineExtent::from_units(7)),
                crate::InlineOffset::from_units(20),
                crate::CoordinateTransform::Identity,
            )
            .expect("fixture placement has a positive character size"),
            placement(
                2,
                &Cluster::new(2..3, crate::InlineExtent::from_units(100)),
                crate::InlineOffset::from_units(30),
                crate::CoordinateTransform::TateChuYoko,
            )
            .expect("fixture placement has a positive character size"),
        ],
    );
    let exact_inline = [10_i64, 20, 30].map(WideOffset::<Inline>::from_wide);
    assert_eq!(
        bounds_for_range(&fixture_line, &exact_inline, &(0..2)),
        Some((WideOffset::from_wide(10), WideOffset::from_wide(27)))
    );
    assert_eq!(
        bounds_for_range(&fixture_line, &exact_inline, &(1..3)),
        Some((WideOffset::from_wide(20), WideOffset::from_wide(39)))
    );
    assert_eq!(
        bounds_for_range(&fixture_line, &exact_inline, &(4..5)),
        None
    );
    assert_eq!(
        placement_inline_end(&fixture_line.clusters[0], exact_inline[0]),
        WideOffset::from_wide(15)
    );
    assert_eq!(
        placement_inline_end(&fixture_line.clusters[2], exact_inline[2]),
        WideOffset::from_wide(39)
    );
    let past_the_edge =
        [i64::from(i32::MAX), i64::from(i32::MAX) + 10, 0].map(WideOffset::<Inline>::from_wide);
    assert_eq!(
        bounds_for_range(&fixture_line, &past_the_edge, &(0..2)),
        Some((
            WideOffset::from_wide(i64::from(i32::MAX)),
            WideOffset::from_wide(i64::from(i32::MAX) + 17)
        )),
        "a base past the largest position is measured between its exact positions"
    );

    let annotation = text("日本語").expect("fixture text has complete source clusters");
    assert_eq!(annotation_cluster_count(&annotation, &(0..9)), 3);
    assert_eq!(annotation_cluster_count(&annotation, &(0..6)), 2);
    assert_eq!(annotation_cluster_count(&annotation, &(1..8)), 1);
    assert_eq!(annotation_cluster_count(&annotation, &(9..9)), 0);
    assert!(range_fits_line(&(0..3), &fixture_line));
    assert!(range_fits_line(&(1..2), &fixture_line));
    assert!(!range_fits_line(&(0..4), &fixture_line));
    assert!(!range_fits_line(&(0..3), &line(1..3, Vec::new())));
}

#[test]
fn widow_penalty_and_diagnostic_have_exact_thresholds() {
    let paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .widow(Widow::MinimumClusters(2))
    .build()
    .expect("valid widow paragraph");
    assert_eq!(
        widow_penalty(paragraph.widow(), &paragraph, 0, 3),
        51_840_000_000
    );
    assert_eq!(widow_penalty(paragraph.widow(), &paragraph, 0, 6), 0);
    let mut layout = crate::Layout::empty();
    layout.lines.push(line(
        0..3,
        vec![
            placement(
                0,
                &Cluster::new(0..3, crate::InlineExtent::from_units(1_000)),
                crate::InlineOffset::zero(),
                crate::CoordinateTransform::Identity,
            )
            .expect("fixture placement has a positive character size"),
        ],
    ));
    add_widow_diagnostic(&paragraph, &mut layout);
    assert_eq!(layout.diagnostics.len(), 1);
    assert_eq!(layout.diagnostics[0].code(), "layout.widow");
    assert_eq!(layout.diagnostics[0].range(), Some(0..3));

    layout
        .lines
        .get_mut(crate::index::LineIndex::new(0))
        .expect("line exists")
        .clusters
        .push(
            placement(
                1,
                &Cluster::new(3..6, crate::InlineExtent::from_units(1_000)),
                crate::InlineOffset::from_units(1_000),
                crate::CoordinateTransform::Identity,
            )
            .expect("fixture placement has a positive character size"),
        );
    layout.diagnostics.clear();
    add_widow_diagnostic(&paragraph, &mut layout);
    assert_eq!(layout.diagnostics, []);
}

#[test]
fn construct_lane_width_accounts_for_proportional_outer_boundaries() {
    let plain = Paragraph::builder(
        mapped_text("日A", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid punctuation paragraph");
    for (end, expected) in [(1, 1_000_i32), (2, 2_250_i32)] {
        let lane = measured_furiwake(&plain, one_lane(0..end), end);
        assert_eq!(lane.advance.units(), expected);
    }
}

#[test]
fn malformed_tab_input_rejects_a_missing_character_field_source() {
    use crate::axis::InlineExtent;
    let unit = InlineExtent::from_units(1_000);
    let mut paragraph = Paragraph::builder(
        text("\tあ").expect("tab and character"),
        InlineExtent::from_units(4_000),
    )
    .tab_stops([crate::TabStop::new(
        InlineExtent::from_units(2_000),
        crate::TabAlignment::Character('あ'),
    )
    .expect("positive tab position")])
    .build()
    .expect("aligned field");
    paragraph.text.source.truncate(1);
    let context = LineContext {
        start: 0,
        end: 2,
        index: 0,
    };
    let resolved = crate::pipeline::placement::resolve_line_tabs(
        context.with_style(&paragraph, &Style::default()),
        &[unit, unit],
        &[],
    );
    assert!(matches!(
        resolved,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        ))
    ));
}

#[test]
fn local_unit_end_requires_a_line_inside_the_paragraph() {
    use crate::pipeline::placement::line_unit_next_local;
    let paragraph = Paragraph::builder(
        text("前後末").expect("three clusters"),
        crate::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("a two-cluster suffix");
    for (line, local) in [(1..4, 0), (1..3, 2), (1..1, 0), (1..3, usize::MAX)] {
        assert_eq!(
            line_unit_next_local(&paragraph, &line, local),
            Err(crate::ComposeError::Invariant(
                crate::InvariantId::ClusterSourceInvalid
            )),
            "line {line:?} at {local}"
        );
    }
    for (local, end) in [(0, 1), (1, 2)] {
        let next = line_unit_next_local(&paragraph, &(1..3), local).expect("valid suffix");
        assert_eq!(next.get(), end);
    }
}

#[test]
fn malformed_tab_input_rejects_an_ordinary_advance_beyond_the_last_cluster() {
    use crate::axis::InlineExtent;
    let unit = InlineExtent::from_units(1_000);
    let paragraph = Paragraph::builder(
        text("AB").expect("two complete letters"),
        InlineExtent::from_units(4_000),
    )
    .build()
    .expect("two letters");
    let context = LineContext {
        start: 1,
        end: 3,
        index: 0,
    };
    let resolved = crate::pipeline::placement::resolve_line_tabs(
        context.with_style(&paragraph, &Style::default()),
        &[unit, unit],
        &[],
    );
    assert!(matches!(
        resolved,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        ))
    ));
}

#[test]
fn invalid_parallel_input_rejects_a_lane_without_a_block_extent() {
    let paragraph = Paragraph::builder(
        text("AB").expect("two complete clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("two measured letters");
    let input = ConstructPlacement {
        paragraph: &paragraph,
        inline: WideOffset::<Inline>::zero(),
        line_extent: BlockExtent::from_units(1_000),
    };
    let mut placed = PlacedBody::default();
    let mut broken = measured_furiwake(&paragraph, one_lane(0..2), 2);
    broken.block_extents.clear();
    let result = place_furiwake_segment(input, &broken, &mut placed);
    assert_eq!(
        result,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        ))
    );
    assert_eq!(placed.clusters, []);
    assert_eq!(placed.exact_inline, []);
}

#[test]
fn invalid_parallel_input_rejects_a_warichu_lane_past_the_source() {
    let paragraph = Paragraph::builder(
        text("AB").expect("two complete clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("two measured letters");
    let input = ConstructPlacement {
        paragraph: &paragraph,
        inline: WideOffset::<Inline>::zero(),
        line_extent: BlockExtent::from_units(1_000),
    };
    let mut placed = PlacedBody::default();
    let mut segment = warichu_segment(&paragraph, &Style::default(), 0..2, 0..2);
    segment.second_lane = 1..3;
    let result = place_warichu_segment(input, &segment, &mut placed);
    assert_eq!(
        result,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        ))
    );
    assert_eq!(placed.clusters, []);
    assert_eq!(placed.exact_inline, []);
}

#[test]
fn invalid_parallel_input_rejects_a_tate_chu_yoko_run_past_the_source() {
    let paragraph = Paragraph::builder(
        text("AB").expect("two complete clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("two measured letters");
    let input = ConstructPlacement {
        paragraph: &paragraph,
        inline: WideOffset::<Inline>::zero(),
        line_extent: BlockExtent::from_units(1_000),
    };
    let mut placed = PlacedBody::default();
    let result = crate::pipeline::special::place_tate_chu_yoko_group(
        input,
        0..3,
        BlockExtent::from_units(1_000),
        &mut placed,
    );
    assert_eq!(
        result,
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        ))
    );
    assert_eq!(placed.clusters, []);
    assert_eq!(placed.exact_inline, []);
}

#[test]
fn furiwake_lanes_and_placements_are_exact() {
    let source = "日A日A";
    let paragraph = Paragraph::builder(
        mapped_text(source, Frame::FullEm, |ordinal, cluster| {
            if ordinal % 2 == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .breaks([Break::allowed(3)])
    .constructs([Construct::furiwake(
        0..source.len(),
        2,
        BlockExtent::from_units(100),
    )])
    .build()
    .expect("valid furiwake paragraph");
    let segment = measured_furiwake(
        &paragraph,
        FuriwakeBodyInput {
            source: 0..4,
            columns: 2,
            line_gap: BlockExtent::from_units(100),
        },
        4,
    );
    assert_eq!(segment.range, 0..4);
    assert_eq!(segment.lanes, [0..1, 1..4]);
    assert_eq!(
        segment.block_extents,
        [
            BlockExtent::from_units(1_000),
            BlockExtent::from_units(1_000)
        ]
    );
    assert_eq!(segment.block_extent, BlockExtent::from_units(2_100));
    assert_eq!(segment.advance.units(), 3_500_i32);
    let mut placed = PlacedBody::default();

    place_furiwake_segment(
        ConstructPlacement {
            paragraph: &paragraph,
            inline: WideOffset::<Inline>::from_wide(100),
            line_extent: BlockExtent::from_units(2_100),
        },
        &segment,
        &mut placed,
    )
    .expect("complete source lanes");
    assert_eq!(
        placed
            .clusters
            .iter()
            .map(|item| {
                (
                    item.inline.units(),
                    item.block.units(),
                    item.advance.units(),
                )
            })
            .collect::<Vec<_>>(),
        [
            (100_i32, 0_i32, 1_000_i32),
            (100_i32, 1_100_i32, 1_250_i32),
            (1_350_i32, 1_100_i32, 1_250_i32),
            (2_600_i32, 1_100_i32, 1_000_i32)
        ]
    );
}

#[test]
fn furiwake_outer_boundaries_stay_outside_the_body() {
    let outer = Paragraph::builder(
        mapped_text("日A日", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(6_000),
    )
    .build()
    .expect("valid outer-boundary fixture");
    for (line_end, expected) in [(2, 2_250_i32), (3, 2_500_i32)] {
        let segment = measured_furiwake(&outer, one_lane(0..2), line_end);
        assert_eq!(segment.advance.units(), expected);
    }
}

#[test]
fn furiwake_with_nonzero_start_keeps_member_ordinals() {
    let offset_source = "X日A日";
    let offset = Paragraph::builder(
        mapped_text(offset_source, Frame::FullEm, |ordinal, cluster| {
            if ordinal == 2 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .breaks([Break::allowed(1), Break::allowed(4)])
    .constructs([Construct::furiwake(
        1..offset_source.len(),
        2,
        BlockExtent::zero(),
    )])
    .build()
    .expect("valid nonzero-start furiwake");
    let offset_segment = measured_furiwake(
        &offset,
        FuriwakeBodyInput {
            source: 1..4,
            columns: 2,
            line_gap: BlockExtent::zero(),
        },
        4,
    );
    assert_eq!(offset_segment.lanes, [1..2, 2..4]);
    let on_line = |ordinal| {
        effective_cluster_advance_on_line_without_ruby(&offset, &Style::default(), ordinal, &(0..4))
    };
    assert_eq!(on_line(1), offset_segment.advance.units());
    for later in [2, 3] {
        assert_eq!(on_line(later), 0_i32);
        assert_eq!(effective_cluster_body_advance(&offset, later), 0_i32);
    }
}

#[test]
fn warichu_declared_and_automatic_splits_trim_brackets() {
    let proportional = mapped_text("( abc)", Frame::Proportional, |ordinal, cluster| {
        if ordinal == 0 || ordinal == 5 {
            cluster.with_role(ClusterRole::WarichuBracket)
        } else {
            cluster
        }
    })
    .expect("mapped fixture preserves source clusters");
    let declared = Paragraph::builder(
        proportional.clone(),
        crate::axis::InlineExtent::from_units(10_000),
    )
    .breaks([Break::allowed(3)])
    .constructs([Construct::warichu(0..6)])
    .build()
    .expect("valid declared warichu split");
    let segment = warichu_segment(&declared, &Style::default(), 0..6, 0..6);
    assert_eq!(segment.range, 0..6);
    assert_eq!(segment.leading_bracket, Some(0));
    assert_eq!(segment.first_lane, 1..3);
    assert_eq!(segment.second_lane, 3..5);
    assert_eq!(segment.trailing_bracket, Some(5));
    assert_eq!(
        (segment.first_width.units(), segment.second_width.units()),
        (1_000_i32, 2_000_i32)
    );
    assert_eq!(segment.advance.units(), 4_000_i32);

    let automatic = Paragraph::builder(proportional, crate::axis::InlineExtent::from_units(10_000))
        .constructs([Construct::warichu(0..6)])
        .build()
        .expect("valid automatic warichu split");
    let style = Style::default();
    assert!(break_is_legal(&automatic, &style, 2));
    assert!(!break_is_legal(&automatic, &style, 3));
    assert!(!break_is_legal(&automatic, &style, 4));
    assert_eq!(choose_warichu_split(&automatic, &style, 1..5), 2);
}

#[test]
fn warichu_splits_keep_nested_constructs_whole_and_resolve_ties() {
    let nested_tate_chu_yoko = Paragraph::builder(
        text("abcd").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(10_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .constructs([Construct::warichu(0..4), Construct::tate_chu_yoko(1..3)])
    .build()
    .expect("valid tate-chu-yoko nested in warichu");
    assert_eq!(
        choose_warichu_split(&nested_tate_chu_yoko, &Style::default(), 0..4),
        3,
        "a boundary inside tate-chu-yoko is not a legal lane split"
    );
    let nested_segment = warichu_segment(&nested_tate_chu_yoko, &Style::default(), 0..4, 0..4);
    assert_eq!(nested_segment.first_lane, 0..3);
    assert_eq!(nested_segment.second_lane, 3..4);

    let tied_text = mapped_text("abc", Frame::Proportional, |ordinal, cluster| {
        if ordinal == 1 {
            Cluster::new(cluster.range(), crate::axis::InlineExtent::from_units(0))
        } else {
            cluster
        }
    })
    .expect("mapped fixture preserves source clusters");
    let tied = Paragraph::builder(tied_text, crate::axis::InlineExtent::from_units(4_000))
        .build()
        .expect("valid tied split paragraph");
    assert_eq!(choose_warichu_split(&tied, &Style::default(), 0..3), 1);
}

#[test]
fn horizontal_warichu_lanes_have_exact_geometry() {
    let two = Paragraph::builder(
        text("ab").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid two-member warichu fixture");
    let two_segment = warichu_segment(&two, &Style::default(), 0..2, 0..2);
    let mut placed = PlacedBody::default();

    place_warichu_segment(
        ConstructPlacement {
            paragraph: &two,
            inline: WideOffset::<Inline>::from_wide(50),
            line_extent: BlockExtent::from_units(1_000),
        },
        &two_segment,
        &mut placed,
    )
    .expect("complete source lanes");
    assert_eq!(
        placed
            .clusters
            .iter()
            .map(|item| {
                (
                    item.inline.units(),
                    item.block.units(),
                    item.advance.units(),
                )
            })
            .collect::<Vec<_>>(),
        [(50_i32, -500_i32, 1_000_i32), (50_i32, 500_i32, 1_000_i32)]
    );
}

#[test]
fn vertical_warichu_lanes_have_exact_geometry() {
    let vertical_two = Paragraph::builder(
        text("ab").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid vertical two-member fixture");
    let vertical_segment = warichu_segment(&vertical_two, &Style::default(), 0..2, 0..2);
    let mut vertical_placed = PlacedBody::default();
    place_warichu_segment(
        ConstructPlacement {
            paragraph: &vertical_two,
            inline: WideOffset::<Inline>::from_wide(50),
            line_extent: BlockExtent::from_units(1_000),
        },
        &vertical_segment,
        &mut vertical_placed,
    )
    .expect("complete source lanes");
    assert_eq!(
        vertical_placed
            .clusters
            .iter()
            .map(|item| {
                (
                    item.inline.units(),
                    item.block.units(),
                    item.advance.units(),
                )
            })
            .collect::<Vec<_>>(),
        [(50_i32, 500_i32, 1_000_i32), (50_i32, -500_i32, 1_000_i32)]
    );
}

#[test]
fn warichu_outer_boundaries_stay_outside_the_body() {
    let outer = Paragraph::builder(
        mapped_text("日A日", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 1 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(6_000),
    )
    .build()
    .expect("valid outer-boundary warichu fixture");
    assert_eq!(
        warichu_segment(&outer, &Style::default(), 0..2, 0..2)
            .advance
            .units(),
        1_000_i32
    );
    assert_eq!(
        warichu_segment(&outer, &Style::default(), 0..2, 0..3)
            .advance
            .units(),
        1_250_i32
    );
}

#[test]
fn warichu_break_penalties_are_exact() {
    let penalty = Paragraph::builder(
        text("abcd").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .breaks([Break::allowed(1), Break::allowed(2), Break::allowed(3)])
    .constructs([Construct::warichu(0..4)])
    .build()
    .expect("valid penalty paragraph");
    assert_eq!(warichu_break_penalty(&penalty, 0), 0);
    assert_eq!(warichu_break_penalty(&penalty, 1), 103_680_000);
    assert_eq!(warichu_break_penalty(&penalty, 2), 0);
    assert_eq!(warichu_break_penalty(&penalty, 3), 103_680_000);
    assert_eq!(warichu_break_penalty(&penalty, 4), 0);
}
#[test]
fn tab_measurement_skips_a_stop_at_the_current_cursor() {
    use crate::paragraph::{TabAlignment, TabStop};

    let paragraph = Paragraph::builder(
        mapped_text("A\tBC", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(10_000),
    )
    .tab_stops([
        TabStop::new(
            crate::axis::InlineExtent::from_units(1_000),
            TabAlignment::Start,
        )
        .expect("valid stop"),
        TabStop::new(
            crate::axis::InlineExtent::from_units(3_000),
            TabAlignment::Start,
        )
        .expect("valid stop"),
    ])
    .build()
    .expect("valid tab paragraph");
    assert_eq!(
        crate::pipeline::jidori::plan_line(
            &paragraph,
            &Style::default(),
            LineContext {
                start: 0,
                end: 4,
                index: 0,
            }
        )
        .expect("valid tab line")
        .advances
        .iter()
        .skip(2)
        .map(|advance| i64::from(advance.units()))
        .sum::<i64>(),
        2_000
    );
    assert_eq!(
        measure_line(
            ParagraphInput {
                paragraph: &paragraph,
                style: &Style::default()
            },
            0,
            4,
            0
        )
        .expect("valid tab measurement"),
        5_000
    );
    let layout = crate::compose(&paragraph, &Style::default()).expect("valid tab placement");
    let advances: Vec<_> = layout
        .lines()
        .first()
        .expect("the tab field has one line")
        .clusters()
        .iter()
        .map(|cluster| cluster.advance().units())
        .collect();
    assert_eq!(advances, [1_000_i32, 2_000_i32, 1_000_i32, 1_000_i32]);
}

const ABSOLUTE_TAB_TARGET: crate::InlineExtent = crate::InlineExtent::from_units(4_000);
const SHAPED_TAB_ADVANCE: crate::InlineExtent = crate::InlineExtent::from_units(10);
const SHAPED_WORD_SPACE_ADVANCE: crate::InlineExtent = crate::InlineExtent::from_units(500);
const FORCED_TAB_FIELD_END: usize = 5;

#[test]
fn line_tabs_character_marker_uses_the_rendered_warichu_position() {
    use crate::paragraph::{TabAlignment, TabStop};

    for construct in [None, Some(Construct::warichu(1..3))] {
        let parallel = construct.is_some();
        let paragraph = Paragraph::builder(
            mapped_text("\tab", Frame::Proportional, |ordinal, cluster| {
                if ordinal == 0 {
                    Cluster::new(cluster.range(), SHAPED_TAB_ADVANCE)
                } else {
                    cluster
                }
            })
            .expect("mapped fixture preserves source clusters"),
            crate::InlineExtent::from_units(8_000),
        )
        .constructs(construct)
        .tab_stops([
            TabStop::new(ABSOLUTE_TAB_TARGET, TabAlignment::Character('b'))
                .expect("valid character stop"),
        ])
        .build()
        .expect("legal character-aligned field");
        let layout = crate::compose(&paragraph, &Style::default())
            .expect("character field composition succeeds");
        assert_eq!(layout.diagnostics(), []);
        let line = layout.lines().first().expect("the field has a line");
        let marker = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (2..3))
            .expect("the first shaped cluster containing b is retained");
        assert_eq!(
            line.inline_origin().extent_to(marker.inline()),
            ABSOLUTE_TAB_TARGET,
            "Character alignment uses the actual marker start, parallel={parallel}"
        );
        if parallel {
            let first_row = line
                .clusters()
                .iter()
                .find(|cluster| cluster.range() == (1..2))
                .expect("the first warichu row is retained");
            assert_eq!(first_row.inline(), marker.inline());
            assert_ne!(first_row.block(), marker.block());
        }
    }
}

fn adjusted_tab_paragraph(
    alignment: crate::Alignment,
    extent: crate::InlineExtent,
) -> Result<Paragraph, crate::InputError> {
    use crate::paragraph::{TabAlignment, TabStop};

    let source = "a b\tcx";
    let shaped = mapped_text(source, Frame::Proportional, |_, cluster| {
        let advance = match source.as_bytes().get(cluster.range().start) {
            Some(b' ') => SHAPED_WORD_SPACE_ADVANCE,
            Some(b'\t') => SHAPED_TAB_ADVANCE,
            _ => cluster.advance(),
        };
        Cluster::new(cluster.range(), advance)
    })?;
    Paragraph::builder(shaped, extent)
        .alignment(alignment)
        .breaks([Break::mandatory(FORCED_TAB_FIELD_END)])
        .tab_stops([TabStop::new(ABSOLUTE_TAB_TARGET, TabAlignment::Start)?])
        .build()
}

#[test]
fn line_tabs_start_target_survives_preceding_expansion() {
    let paragraph = adjusted_tab_paragraph(
        crate::Alignment::Justify,
        crate::InlineExtent::from_units(6_000),
    )
    .expect("legal nonfinal justified tab field");
    let layout = crate::compose(&paragraph, &Style::default())
        .expect("justified tab field composition succeeds");
    assert_eq!(layout.diagnostics(), []);
    let line = layout.lines().first().expect("the field has a line");
    let field_start = line
        .clusters()
        .iter()
        .find(|cluster| cluster.range() == (4..5))
        .expect("the field's first cluster is retained");
    assert_eq!(
        line.inline_origin().extent_to(field_start.inline()),
        ABSOLUTE_TAB_TARGET,
        "expansion before a tab must not shift its still-attainable absolute target"
    );
}

const JUSTIFIED_TAB_MEASURE: crate::InlineExtent = crate::InlineExtent::from_units(7_000);
const SECOND_TAB_TARGET: crate::InlineExtent = crate::InlineExtent::from_units(8_000);
const JUSTIFIED_MULTIPLE_TAB_MEASURE: crate::InlineExtent = crate::InlineExtent::from_units(11_000);
const EXCESS_TAB_FLOOR: crate::InlineExtent = crate::InlineExtent::from_units(3_000);
const SATURATED_CHARACTER_SOURCE: &str = "\tabき";
const SATURATED_CHARACTER_STOP: crate::InlineExtent = crate::InlineExtent::from_units(1);
const SATURATED_CHARACTER_ORIGIN: WideOffset<Inline> = WideOffset::from_wide(i64::MIN);
const OVERSIZED_CENTER_SOURCE: &str = "\tあい";
const OVERSIZED_CENTER_MEASURE: crate::InlineExtent = crate::InlineExtent::from_units(4_000);
const OVERSIZED_CENTER_STOP: crate::InlineExtent = PARALLEL_MEMBER_ADVANCE;
const OVERSIZED_CENTER_CONTENT: crate::InlineExtent =
    PARALLEL_MEMBER_ADVANCE.clamped_add(PARALLEL_MEMBER_ADVANCE);

struct OversizedCenterInputs {
    advances: Vec<crate::InlineExtent>,
    charges: Vec<crate::axis::WideExtent<Inline>>,
    meanings: Vec<crate::axis::WideExtent<Inline>>,
}

struct TabJustificationCase<'a> {
    source: &'a str,
    measure: crate::InlineExtent,
    targets: &'a [(char, crate::InlineExtent)],
    expected: crate::InlineExtent,
}

const SINGLE_TAB_JUSTIFICATION: TabJustificationCase<'_> = TabJustificationCase {
    source: "あい\tうえX",
    measure: JUSTIFIED_TAB_MEASURE,
    targets: &[('う', ABSOLUTE_TAB_TARGET)],
    expected: JUSTIFIED_TAB_MEASURE,
};

const MULTIPLE_TAB_JUSTIFICATION: TabJustificationCase<'_> = TabJustificationCase {
    source: "あい\tうえ\tかきX",
    measure: JUSTIFIED_MULTIPLE_TAB_MEASURE,
    targets: &[('う', ABSOLUTE_TAB_TARGET), ('か', SECOND_TAB_TARGET)],
    expected: JUSTIFIED_MULTIPLE_TAB_MEASURE,
};

const NO_CAPACITY_TAB_JUSTIFICATION: TabJustificationCase<'_> = TabJustificationCase {
    source: "あい\tうX",
    measure: JUSTIFIED_TAB_MEASURE,
    targets: &[('う', ABSOLUTE_TAB_TARGET)],
    expected: ABSOLUTE_TAB_TARGET.clamped_add(PARALLEL_MEMBER_ADVANCE),
};

#[derive(Debug)]
enum TabJustificationError {
    Input(crate::InputError),
    Compose(crate::ComposeError),
    Missing(&'static str),
    Unsound(crate::verify::Report),
    Extent {
        actual: crate::InlineExtent,
        expected: crate::InlineExtent,
    },
}

impl core::fmt::Display for TabJustificationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::Missing(message) => formatter.write_str(message),
            Self::Unsound(report) => write!(formatter, "unsound layout: {report:?}"),
            Self::Extent { actual, expected } => formatter
                .debug_struct("Extent")
                .field("actual", actual)
                .field("expected", expected)
                .finish(),
        }
    }
}

impl From<crate::InputError> for TabJustificationError {
    fn from(error: crate::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<crate::ComposeError> for TabJustificationError {
    fn from(error: crate::ComposeError) -> Self {
        Self::Compose(error)
    }
}

#[test]
fn line_tabs_justify_the_effective_extent_after_absorbing_prefix_expansion()
-> Result<(), TabJustificationError> {
    for mode in WritingMode::ALL {
        check_effective_tab_justification(mode, None, &SINGLE_TAB_JUSTIFICATION)?;
    }
    Ok(())
}

#[test]
fn joint_ruby_tabs_justify_the_effective_extent_after_absorbing_prefix_expansion()
-> Result<(), TabJustificationError> {
    for mode in WritingMode::ALL {
        let ruby = crate::Ruby::new(
            crate::RubyKind::Group,
            0..'あ'.len_utf8(),
            text("ル")?,
            vec![crate::RubyRun::new(0..'あ'.len_utf8(), 0..'ル'.len_utf8())],
        )?;
        check_effective_tab_justification(mode, Some(ruby), &SINGLE_TAB_JUSTIFICATION)?;
    }
    Ok(())
}

#[test]
fn multiple_start_tabs_justify_only_the_last_field() -> Result<(), TabJustificationError> {
    for mode in WritingMode::ALL {
        for kind in [None, Some(crate::RubyKind::Group)] {
            let ruby = kind
                .map(|kind| {
                    crate::Ruby::new(
                        kind,
                        0..'あ'.len_utf8(),
                        text("ル")?,
                        vec![crate::RubyRun::new(0..'あ'.len_utf8(), 0..'ル'.len_utf8())],
                    )
                })
                .transpose()?;
            check_effective_tab_justification(mode, ruby, &MULTIPLE_TAB_JUSTIFICATION)?;
        }
    }
    Ok(())
}

#[test]
fn start_tab_without_effective_suffix_capacity_keeps_a_lawful_shortfall()
-> Result<(), TabJustificationError> {
    for mode in WritingMode::ALL {
        check_effective_tab_justification(mode, None, &NO_CAPACITY_TAB_JUSTIFICATION)?;
    }
    Ok(())
}

#[test]
fn an_unattainable_start_tab_retains_prefix_expansion_capacity() -> Result<(), TabJustificationError>
{
    use crate::axis::WideExtent;
    use crate::pipeline::adjustment::{ExpansionPlan, ExpansionWindow};
    use crate::pipeline::placement::{
        JointTabInputs, LineTabInputs, resolve_line_tabs_with_pressure,
    };

    let source = NO_CAPACITY_TAB_JUSTIFICATION.source;
    let final_start = source
        .find('X')
        .ok_or(TabJustificationError::Missing("the final line"))?;
    let paragraph = Paragraph::builder(text(source)?, JUSTIFIED_TAB_MEASURE)
        .alignment(crate::Alignment::Justify)
        .breaks([Break::mandatory(final_start)])
        .tab_stops([crate::TabStop::new(
            ABSOLUTE_TAB_TARGET,
            crate::TabAlignment::Start,
        )?])
        .build()?;
    let end = paragraph
        .text
        .clusters()
        .iter()
        .position(|cluster| cluster.range().start == final_start)
        .ok_or(TabJustificationError::Missing(
            "the first line's source extent",
        ))?;
    let tab = paragraph
        .text
        .clusters()
        .iter()
        .position(|cluster| source.as_bytes().get(cluster.range().start) == Some(&b'\t'))
        .ok_or(TabJustificationError::Missing(
            "the supplied tab pressure site",
        ))?;
    let context = LineContext {
        start: 0,
        end,
        index: 0,
    };
    let mut advances = vec![PARALLEL_MEMBER_ADVANCE; end];
    *advances
        .get_mut(tab)
        .ok_or(TabJustificationError::Missing("the tab baseline"))? = crate::InlineExtent::zero();
    for (ordinary, wide) in [
        (EXCESS_TAB_FLOOR, WideExtent::zero()),
        (
            crate::InlineExtent::zero(),
            WideExtent::from_extent(EXCESS_TAB_FLOOR),
        ),
    ] {
        let mut reservations = vec![crate::InlineExtent::zero(); end];
        let mut charges = vec![WideExtent::zero(); end];
        let meanings = vec![WideExtent::zero(); end];
        *reservations
            .get_mut(tab)
            .ok_or(TabJustificationError::Missing("the ordinary reservation"))? = ordinary;
        *charges
            .get_mut(tab)
            .ok_or(TabJustificationError::Missing("the wide charge"))? = wide;
        let resolved = resolve_line_tabs_with_pressure(
            &paragraph,
            context,
            &JointTabInputs {
                ordinary: &LineTabInputs {
                    style: &Style::default(),
                    advances: &advances,
                    reservations: &reservations,
                    adjustments: &[],
                    origin: WideOffset::zero(),
                },
                charges: &charges,
                reservations: &meanings,
            },
        )?;
        if resolved.expansion != ExpansionPlan::linear(ExpansionWindow::WholeLine) {
            return Err(TabJustificationError::Missing(
                "a selected Start tab beyond its target must retain effective prefix capacity",
            ));
        }
    }
    Ok(())
}

#[test]
fn saturated_character_offset_does_not_claim_an_unattained_marker()
-> Result<(), TabJustificationError> {
    use crate::axis::WideExtent;
    use crate::pipeline::adjustment::{ExpansionPlan, ExpansionWindow};
    use crate::pipeline::placement::{
        JointTabInputs, LineTabInputs, resolve_line_tabs_with_pressure,
    };

    let source = SATURATED_CHARACTER_SOURCE;
    let paragraph = Paragraph::builder(text(source)?, JUSTIFIED_TAB_MEASURE)
        .tab_stops([crate::TabStop::new(
            SATURATED_CHARACTER_STOP,
            crate::TabAlignment::Character('き'),
        )?])
        .build()?;
    let clusters = paragraph.text.clusters();
    let context = LineContext {
        start: 0,
        end: clusters.len(),
        index: 0,
    };
    let advances: Vec<_> = clusters
        .iter()
        .map(
            |cluster| match source.as_bytes().get(cluster.range().start) {
                Some(b'\t' | b'a') => crate::InlineExtent::zero(),
                _ => PARALLEL_MEMBER_ADVANCE,
            },
        )
        .collect();
    let charges: Vec<_> = clusters
        .iter()
        .map(|cluster| {
            if source.as_bytes().get(cluster.range().start) == Some(&b'a') {
                WideExtent::from_wide(i64::MAX)
            } else {
                WideExtent::zero()
            }
        })
        .collect();
    let meanings = vec![WideExtent::zero(); clusters.len()];
    let resolved = resolve_line_tabs_with_pressure(
        &paragraph,
        context,
        &JointTabInputs {
            ordinary: &LineTabInputs {
                style: &Style::default(),
                advances: &advances,
                reservations: &[],
                adjustments: &[],
                origin: SATURATED_CHARACTER_ORIGIN,
            },
            charges: &charges,
            reservations: &meanings,
        },
    )?;
    check_saturated_character_marker(&paragraph, context, &resolved.advances, &charges)?;
    if resolved.expansion != ExpansionPlan::linear(ExpansionWindow::WholeLine) {
        return Err(TabJustificationError::Missing(
            "a saturated zero-origin offset must not claim actual Character marker attainment",
        ));
    }
    Ok(())
}

fn check_saturated_character_marker(
    paragraph: &Paragraph,
    context: LineContext,
    resolved: &[crate::InlineExtent],
    charges: &[crate::axis::WideExtent<Inline>],
) -> Result<(), TabJustificationError> {
    use crate::axis::WideExtent;
    use crate::pipeline::composition::{LineBodyInput, render_line_body_with_pressure};

    let advances: Vec<_> = resolved
        .iter()
        .copied()
        .map(crate::InlineExtent::units)
        .collect();
    let body = render_line_body_with_pressure(
        &LineBodyInput {
            style: &Style::default(),
            paragraph,
            context,
            advances: &advances,
            adjustments: &[],
            initial_origin: SATURATED_CHARACTER_ORIGIN,
        },
        charges,
        &mut crate::trace::Trace::off(),
    )?;
    let mut member = None;
    for (ordinal, cluster) in paragraph.text.clusters().iter().enumerate() {
        let source =
            paragraph
                .text
                .source()
                .get(cluster.range())
                .ok_or(TabJustificationError::Missing(
                    "the Character alignment source range",
                ))?;
        if source.contains('き') {
            member = Some(ordinal);
            break;
        }
    }
    let member = member.ok_or(TabJustificationError::Missing(
        "the Character alignment member",
    ))?;
    let actual = body
        .placed
        .source_inline(member)
        .ok_or(TabJustificationError::Missing(
            "the actual Character alignment placement",
        ))?;
    let expected = WideOffset::zero().advanced_by(WideExtent::from_extent(
        SATURATED_CHARACTER_STOP.clamped_add(PARALLEL_MEMBER_ADVANCE),
    ));
    if actual != expected {
        return Err(TabJustificationError::Missing(
            "the actual marker must retain the post-saturation member advance",
        ));
    }
    Ok(())
}

#[test]
fn oversized_center_body_does_not_claim_a_bounded_expansion_response()
-> Result<(), TabJustificationError> {
    use crate::pipeline::adjustment::{ExpansionPlan, ExpansionWindow};
    use crate::pipeline::placement::{
        JointTabInputs, LineTabInputs, resolve_line_tabs_with_pressure,
    };

    let source = OVERSIZED_CENTER_SOURCE;
    let paragraph = Paragraph::builder(text(source)?, OVERSIZED_CENTER_MEASURE)
        .tab_stops([crate::TabStop::new(
            OVERSIZED_CENTER_STOP,
            crate::TabAlignment::Center,
        )?])
        .build()?;
    let inputs = oversized_center_inputs(&paragraph);
    let context = LineContext {
        start: 0,
        end: inputs.advances.len(),
        index: 0,
    };
    let resolved = resolve_line_tabs_with_pressure(
        &paragraph,
        context,
        &JointTabInputs {
            ordinary: &LineTabInputs {
                style: &Style::default(),
                advances: &inputs.advances,
                reservations: &[],
                adjustments: &[],
                origin: WideOffset::zero(),
            },
            charges: &inputs.charges,
            reservations: &inputs.meanings,
        },
    )?;
    let last_meaning = inputs
        .meanings
        .last()
        .copied()
        .ok_or(TabJustificationError::Missing(
            "the terminal Center reservation meaning",
        ))?;
    check_oversized_center_geometry(
        &paragraph,
        &resolved.advances,
        &inputs.charges,
        last_meaning,
    )?;
    if resolved.expansion != ExpansionPlan::linear(ExpansionWindow::WholeLine) {
        return Err(TabJustificationError::Missing(
            "an oversized Center body must retain the legacy linear expansion response",
        ));
    }
    Ok(())
}

fn oversized_center_inputs(paragraph: &Paragraph) -> OversizedCenterInputs {
    use crate::axis::WideExtent;

    let source = paragraph.text.source();
    let clusters = paragraph.text.clusters();
    let advances = clusters
        .iter()
        .map(|cluster| {
            if source.as_bytes().get(cluster.range().start) == Some(&b'\t') {
                crate::InlineExtent::zero()
            } else {
                PARALLEL_MEMBER_ADVANCE
            }
        })
        .collect();
    let charges: Vec<_> = clusters
        .iter()
        .map(|cluster| {
            if cluster.range().end == source.len() {
                WideExtent::from_wide(i64::MAX)
            } else {
                WideExtent::zero()
            }
        })
        .collect();
    let meanings = charges
        .iter()
        .map(|charge| {
            if *charge == WideExtent::zero() {
                WideExtent::zero()
            } else {
                charge.clamped_sub(WideExtent::from_extent(OVERSIZED_CENTER_CONTENT))
            }
        })
        .collect();
    OversizedCenterInputs {
        advances,
        charges,
        meanings,
    }
}

fn check_oversized_center_geometry(
    paragraph: &Paragraph,
    resolved: &[crate::InlineExtent],
    charges: &[crate::axis::WideExtent<Inline>],
    meaning: crate::axis::WideExtent<Inline>,
) -> Result<(), TabJustificationError> {
    use crate::axis::WideExtent;
    use crate::pipeline::composition::{LineBodyInput, render_line_body_with_pressure};
    use crate::pipeline::placement::{field_anchor_offset, field_content_extent};

    let advances: Vec<_> = resolved
        .iter()
        .copied()
        .map(crate::InlineExtent::units)
        .collect();
    let body = render_line_body_with_pressure(
        &LineBodyInput {
            style: &Style::default(),
            paragraph,
            context: LineContext {
                start: 0,
                end: paragraph.text.clusters().len(),
                index: 0,
            },
            advances: &advances,
            adjustments: &[],
            initial_origin: WideOffset::zero(),
        },
        charges,
        &mut crate::trace::Trace::off(),
    )?;
    if body.cursor != WideOffset::from_wide(i64::MAX) {
        return Err(TabJustificationError::Missing(
            "the saturated actual Center body end",
        ));
    }
    let field = paragraph
        .text
        .source()
        .find('あ')
        .ok_or(TabJustificationError::Missing(
            "the first Center field member",
        ))?;
    let member = paragraph
        .text
        .clusters()
        .iter()
        .position(|cluster| cluster.range().start == field)
        .ok_or(TabJustificationError::Missing(
            "the retained Center field source member",
        ))?;
    let origin = body
        .placed
        .source_inline(member)
        .ok_or(TabJustificationError::Missing(
            "the actual Center field origin",
        ))?;
    let content = field_content_extent(body.cursor, origin, crate::InlineExtent::zero(), meaning);
    let actual_center =
        origin.advanced_by(field_anchor_offset(crate::TabAlignment::Center, content));
    if content != WideExtent::from_extent(OVERSIZED_CENTER_CONTENT)
        || actual_center
            != WideOffset::zero().advanced_by(WideExtent::from_extent(OVERSIZED_CENTER_STOP))
    {
        return Err(TabJustificationError::Missing(
            "the oversized body must retain its small content extent and attained Center",
        ));
    }
    Ok(())
}

fn check_effective_tab_justification(
    mode: WritingMode,
    ruby: Option<crate::Ruby>,
    case: &TabJustificationCase<'_>,
) -> Result<(), TabJustificationError> {
    use crate::paragraph::{TabAlignment, TabStop};

    let TabJustificationCase {
        source,
        measure,
        targets,
        expected,
    } = *case;
    let attachments = usize::from(ruby.is_some());
    let first_line_end = source
        .find('X')
        .ok_or(TabJustificationError::Missing("the final line"))?;
    let shaped = mapped_text(source, Frame::FullEm, |_, cluster| {
        if source.as_bytes().get(cluster.range().start) == Some(&b'\t') {
            Cluster::new(cluster.range(), SHAPED_TAB_ADVANCE)
        } else {
            cluster
        }
    })?;
    let stops = targets
        .iter()
        .map(|(_, target)| TabStop::new(*target, TabAlignment::Start))
        .collect::<Result<Vec<_>, _>>()?;
    let paragraph = Paragraph::builder(shaped, measure)
        .writing_mode(mode)
        .alignment(crate::Alignment::Justify)
        .constructs(ruby.map(Construct::ruby))
        .breaks([Break::mandatory(first_line_end)])
        .tab_stops(stops)
        .build()?;
    let layout = crate::compose(&paragraph, &Style::default())?;
    let [line, final_line] = layout.lines() else {
        return Err(TabJustificationError::Missing("two mandatory lines"));
    };
    if !layout.diagnostics().is_empty()
        || line.range() != (0..first_line_end)
        || final_line.range() != (first_line_end..source.len())
        || line.attachments().len() != attachments
    {
        return Err(TabJustificationError::Missing(
            "complete source ownership and the attainable absolute tab target",
        ));
    }
    for (character, target) in targets {
        let field_start = source
            .find(*character)
            .ok_or(TabJustificationError::Missing("the post-tab field"))?;
        let marker = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range().start == field_start)
            .ok_or(TabJustificationError::Missing("the retained field start"))?;
        if line.inline_origin().extent_to(marker.inline()) != *target {
            return Err(TabJustificationError::Missing(
                "the attainable absolute tab target",
            ));
        }
    }
    let report = crate::verify::inspect(&layout, &paragraph);
    if !report.is_sound() {
        return Err(TabJustificationError::Unsound(report));
    }
    if line.inline_extent() != expected {
        return Err(TabJustificationError::Extent {
            actual: line.inline_extent(),
            expected,
        });
    }
    Ok(())
}

#[test]
fn line_tabs_ignore_internal_warichu_word_space_adjustments() {
    use crate::paragraph::{TabAlignment, TabStop};

    for mode in WritingMode::ALL {
        let source = "a b\tcx";
        let shaped = mapped_text(source, Frame::Proportional, |_, cluster| {
            let advance = match source.as_bytes().get(cluster.range().start) {
                Some(b' ') => SHAPED_WORD_SPACE_ADVANCE,
                Some(b'\t') => SHAPED_TAB_ADVANCE,
                _ => cluster.advance(),
            };
            Cluster::new(cluster.range(), advance)
        })
        .expect("mapped fixture preserves source clusters");
        let paragraph = Paragraph::builder(shaped, crate::InlineExtent::from_units(6_000))
            .writing_mode(mode)
            .alignment(crate::Alignment::Justify)
            .constructs([Construct::warichu(0..3)])
            .breaks([Break::mandatory(FORCED_TAB_FIELD_END)])
            .tab_stops([
                TabStop::new(ABSOLUTE_TAB_TARGET, TabAlignment::Start).expect("valid start stop")
            ])
            .build()
            .expect("legal nonfinal tab field after warichu");
        let layout =
            crate::compose(&paragraph, &Style::default()).expect("the parallel tab field composes");
        assert_eq!(layout.diagnostics(), []);
        let line = layout.lines().first().expect("the field has a line");
        let field_start = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (4..5))
            .expect("the field's first cluster is retained");
        assert_eq!(
            line.inline_origin().extent_to(field_start.inline()),
            ABSOLUTE_TAB_TARGET,
            "only consumed unit-tail adjustments advance the line cursor, mode={mode:?}"
        );
        let first_row = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (0..1))
            .expect("the first warichu row is retained");
        let second_row = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (2..3))
            .expect("the second warichu row is retained");
        assert_eq!(first_row.inline(), second_row.inline());
        assert_ne!(first_row.block(), second_row.block());
        assert!(
            line.clusters()
                .iter()
                .any(|cluster| cluster.range() == (1..2))
        );
    }
}

#[test]
fn line_tabs_start_target_survives_preceding_reduction() {
    let paragraph = adjusted_tab_paragraph(
        crate::Alignment::Start,
        crate::InlineExtent::from_units(4_750),
    )
    .expect("legal forced tab field with an overfull physical target");
    let layout = crate::compose(&paragraph, &Style::default())
        .expect("the forced tab field yields a layout");
    let line = layout
        .lines()
        .iter()
        .find(|line| {
            line.clusters()
                .iter()
                .any(|cluster| cluster.range() == (4..5))
        })
        .expect("the field's first cluster has a line");
    let field_start = line
        .clusters()
        .iter()
        .find(|cluster| cluster.range() == (4..5))
        .expect("the field's first cluster is retained");
    assert_eq!(
        line.inline_origin().extent_to(field_start.inline()),
        ABSOLUTE_TAB_TARGET,
        "reduction before a tab must not move the absolute target to pretend the line fits"
    );
    let source_advance = paragraph
        .text()
        .clusters()
        .iter()
        .find(|cluster| cluster.range() == (4..5))
        .expect("the field source metrics are retained")
        .advance();
    assert!(line.inline_extent() >= ABSOLUTE_TAB_TARGET.clamped_add(source_advance));
    if line.inline_extent() > paragraph.line_extent() {
        assert!(
            layout
                .diagnostics()
                .iter()
                .any(|diagnostic| diagnostic.code() == "layout.overfull")
        );
    }
}

const PARALLEL_JIDORI_CELLS: u16 = 3;
const TABBED_JIDORI_CELLS: u16 = 6;
const PARALLEL_JIDORI_TARGET: crate::InlineExtent = crate::InlineExtent::from_units(3_000);
const TABBED_JIDORI_TARGET: crate::InlineExtent = crate::InlineExtent::from_units(6_000);
const PARALLEL_MEMBER_ADVANCE: crate::InlineExtent = crate::InlineExtent::from_units(1_000);
const PARTIAL_JIDORI_START: usize = 2;
const PARTIAL_JIDORI_OFFSET_START: usize = 1;
const PARTIAL_JIDORI_END: usize = 3;
const PARTIAL_JIDORI_NATURAL_CELLS: u16 = 1;
const PARTIAL_JIDORI_EXPANDED_CELLS: u16 = 2;

#[derive(Debug)]
enum PartialJidoriError {
    Input(crate::InputError),
    Compose(crate::ComposeError),
    Missing(&'static str),
    Extent {
        actual: crate::InlineExtent,
        expected: crate::InlineExtent,
    },
}

impl core::fmt::Display for PartialJidoriError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::Missing(message) => formatter.write_str(message),
            Self::Extent { actual, expected } => formatter
                .debug_struct("Extent")
                .field("actual", actual)
                .field("expected", expected)
                .finish(),
        }
    }
}

impl From<crate::InputError> for PartialJidoriError {
    fn from(error: crate::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<crate::ComposeError> for PartialJidoriError {
    fn from(error: crate::ComposeError) -> Self {
        Self::Compose(error)
    }
}

#[test]
fn partial_jidori_inside_warichu_measures_the_existing_body_span() -> Result<(), PartialJidoriError>
{
    for mode in WritingMode::ALL {
        for (cells, expected) in [
            (
                PARTIAL_JIDORI_NATURAL_CELLS,
                ABSOLUTE_TAB_TARGET.clamped_add(PARALLEL_MEMBER_ADVANCE),
            ),
            (
                PARTIAL_JIDORI_EXPANDED_CELLS,
                ABSOLUTE_TAB_TARGET
                    .clamped_add(PARALLEL_MEMBER_ADVANCE)
                    .clamped_add(PARALLEL_MEMBER_ADVANCE),
            ),
        ] {
            let paragraph = jidori_warichu_tab_paragraph(
                mode,
                Construct::jidori(PARTIAL_JIDORI_START..PARTIAL_JIDORI_END, cells),
                crate::paragraph::TabAlignment::Start,
            )?;
            let layout = crate::compose(&paragraph, &Style::default())?;
            let [line] = layout.lines() else {
                return Err(PartialJidoriError::Missing("one partial-jidori line"));
            };
            let [_, first, second] = line.clusters() else {
                return Err(PartialJidoriError::Missing(
                    "three retained source clusters",
                ));
            };
            let target = crate::InlineOffset::zero().advanced_by(ABSOLUTE_TAB_TARGET);
            if !layout.diagnostics().is_empty()
                || first.inline() != target
                || second.inline() != target
                || first.advance() != PARALLEL_MEMBER_ADVANCE
                || second.advance() != PARALLEL_MEMBER_ADVANCE
                || first.block() == second.block()
            {
                return Err(PartialJidoriError::Missing("fixed parallel body geometry"));
            }
            if line.inline_extent() != expected {
                return Err(PartialJidoriError::Extent {
                    actual: line.inline_extent(),
                    expected,
                });
            }
        }
    }
    Ok(())
}

#[test]
fn partial_jidori_keeps_an_offset_member_as_the_natural_start() -> Result<(), PartialJidoriError> {
    for mode in WritingMode::ALL {
        let natural = PARALLEL_MEMBER_ADVANCE.clamped_add(PARALLEL_MEMBER_ADVANCE);
        for (cells, expected) in [
            (PARTIAL_JIDORI_NATURAL_CELLS, natural),
            (
                PARTIAL_JIDORI_EXPANDED_CELLS,
                natural.clamped_add(PARALLEL_MEMBER_ADVANCE),
            ),
        ] {
            let paragraph = Paragraph::builder(
                mapped_text("abc", Frame::Proportional, |_, cluster| cluster)?,
                TABBED_JIDORI_TARGET,
            )
            .writing_mode(mode)
            .constructs([
                Construct::warichu(0..PARTIAL_JIDORI_END),
                Construct::jidori(PARTIAL_JIDORI_OFFSET_START..PARTIAL_JIDORI_START, cells),
            ])
            .build()?;
            let layout = crate::compose(&paragraph, &Style::default())?;
            let [line] = layout.lines() else {
                return Err(PartialJidoriError::Missing(
                    "one offset partial-jidori line",
                ));
            };
            let [first, selected, last] = line.clusters() else {
                return Err(PartialJidoriError::Missing("three offset source members"));
            };
            if !layout.diagnostics().is_empty()
                || first.inline() != last.inline()
                || first.inline().extent_to(selected.inline()) != PARALLEL_MEMBER_ADVANCE
            {
                return Err(PartialJidoriError::Missing(
                    "original offset parallel sites",
                ));
            }
            if line.inline_extent() != expected {
                return Err(PartialJidoriError::Extent {
                    actual: line.inline_extent(),
                    expected,
                });
            }
        }
    }
    Ok(())
}

fn jidori_warichu_tab_paragraph(
    mode: WritingMode,
    jidori: Construct,
    alignment: crate::paragraph::TabAlignment,
) -> Result<Paragraph, crate::InputError> {
    Paragraph::builder(
        mapped_text("\tab", Frame::Proportional, |ordinal, cluster| {
            if ordinal == 0 {
                Cluster::new(cluster.range(), SHAPED_TAB_ADVANCE)
            } else {
                cluster
            }
        })?,
        crate::InlineExtent::from_units(8_000),
    )
    .writing_mode(mode)
    .constructs([Construct::warichu(1..3), jidori])
    .tab_stops([crate::paragraph::TabStop::new(
        ABSOLUTE_TAB_TARGET,
        alignment,
    )?])
    .build()
}

#[test]
fn shared_parallel_jidori_requests_use_one_physical_surplus() -> Result<(), PartialJidoriError> {
    for mode in WritingMode::ALL {
        for reverse in [false, true] {
            let first = Construct::jidori(
                0..PARTIAL_JIDORI_OFFSET_START,
                PARTIAL_JIDORI_EXPANDED_CELLS,
            );
            let second = Construct::jidori(
                PARTIAL_JIDORI_OFFSET_START..PARTIAL_JIDORI_START,
                PARTIAL_JIDORI_EXPANDED_CELLS,
            );
            let (first, second) = if reverse {
                (second, first)
            } else {
                (first, second)
            };
            let paragraph = Paragraph::builder(
                mapped_text("ab", Frame::Proportional, |_, cluster| cluster)?,
                TABBED_JIDORI_TARGET,
            )
            .writing_mode(mode)
            .constructs([Construct::warichu(0..PARTIAL_JIDORI_START), first, second])
            .build()?;
            let layout = crate::compose(&paragraph, &Style::default())?;
            let [line] = layout.lines() else {
                return Err(PartialJidoriError::Missing("one shared-unit jidori line"));
            };
            let [first_member, second_member] = line.clusters() else {
                return Err(PartialJidoriError::Missing("two shared-unit members"));
            };
            if !layout.diagnostics().is_empty()
                || first_member.inline() != second_member.inline()
                || first_member.advance() != PARALLEL_MEMBER_ADVANCE
                || second_member.advance() != PARALLEL_MEMBER_ADVANCE
                || first_member.block() == second_member.block()
            {
                return Err(PartialJidoriError::Missing("fixed shared-unit body"));
            }
            let expected = PARALLEL_MEMBER_ADVANCE.clamped_add(PARALLEL_MEMBER_ADVANCE);
            if line.inline_extent() != expected {
                return Err(PartialJidoriError::Extent {
                    actual: line.inline_extent(),
                    expected,
                });
            }
        }
    }
    Ok(())
}

#[test]
fn one_jidori_run_sums_its_allocations_to_the_same_parallel_unit() -> Result<(), PartialJidoriError>
{
    const SOURCE: &str = "日日日";
    for mode in WritingMode::ALL {
        let paragraph = Paragraph::builder(text(SOURCE)?, TABBED_JIDORI_TARGET)
            .writing_mode(mode)
            .constructs([
                Construct::warichu(0..SOURCE.len()),
                Construct::jidori(0..SOURCE.len(), PARALLEL_JIDORI_CELLS),
            ])
            .build()?;
        let layout = crate::compose(&paragraph, &Style::default())?;
        let [line] = layout.lines() else {
            return Err(PartialJidoriError::Missing(
                "one multi-allocation jidori line",
            ));
        };
        if !layout.diagnostics().is_empty()
            || line.clusters().len() != PARTIAL_JIDORI_END
            || line
                .clusters()
                .iter()
                .any(|cluster| cluster.advance() != PARALLEL_MEMBER_ADVANCE)
        {
            return Err(PartialJidoriError::Missing(
                "unchanged parallel source body",
            ));
        }
        if line.inline_extent() != PARALLEL_JIDORI_TARGET {
            return Err(PartialJidoriError::Extent {
                actual: line.inline_extent(),
                expected: PARALLEL_JIDORI_TARGET,
            });
        }
    }
    Ok(())
}

fn independent_jidori_requests() -> [(&'static str, Vec<Construct>); 2] {
    const DISTINCT_UNIT_END: usize = 4;
    [
        (
            "abc",
            vec![
                Construct::warichu(0..PARTIAL_JIDORI_START),
                Construct::jidori(
                    0..PARTIAL_JIDORI_OFFSET_START,
                    PARTIAL_JIDORI_EXPANDED_CELLS,
                ),
                Construct::jidori(
                    PARTIAL_JIDORI_OFFSET_START..PARTIAL_JIDORI_START,
                    PARTIAL_JIDORI_EXPANDED_CELLS,
                ),
                Construct::jidori(
                    PARTIAL_JIDORI_START..PARTIAL_JIDORI_END,
                    PARTIAL_JIDORI_EXPANDED_CELLS,
                ),
            ],
        ),
        (
            "abcd",
            vec![
                Construct::warichu(0..PARTIAL_JIDORI_START),
                Construct::warichu(PARTIAL_JIDORI_START..DISTINCT_UNIT_END),
                Construct::jidori(
                    0..PARTIAL_JIDORI_OFFSET_START,
                    PARTIAL_JIDORI_EXPANDED_CELLS,
                ),
                Construct::jidori(
                    PARTIAL_JIDORI_OFFSET_START..PARTIAL_JIDORI_START,
                    PARTIAL_JIDORI_EXPANDED_CELLS,
                ),
                Construct::jidori(
                    PARTIAL_JIDORI_START..PARTIAL_JIDORI_END,
                    PARTIAL_JIDORI_EXPANDED_CELLS,
                ),
                Construct::jidori(
                    PARTIAL_JIDORI_END..DISTINCT_UNIT_END,
                    PARTIAL_JIDORI_EXPANDED_CELLS,
                ),
            ],
        ),
    ]
}

#[test]
fn independent_parallel_and_serial_jidori_units_keep_separate_surpluses()
-> Result<(), PartialJidoriError> {
    for mode in WritingMode::ALL {
        for (source, constructs) in independent_jidori_requests() {
            let paragraph = Paragraph::builder(
                mapped_text(source, Frame::Proportional, |_, cluster| cluster)?,
                TABBED_JIDORI_TARGET,
            )
            .writing_mode(mode)
            .constructs(constructs)
            .build()?;
            let layout = crate::compose(&paragraph, &Style::default())?;
            let [line] = layout.lines() else {
                return Err(PartialJidoriError::Missing(
                    "one independent-unit jidori line",
                ));
            };
            if !layout.diagnostics().is_empty() || line.clusters().len() != source.len() {
                return Err(PartialJidoriError::Missing(
                    "retained independent source units",
                ));
            }
            let expected = ABSOLUTE_TAB_TARGET;
            if line.inline_extent() != expected {
                return Err(PartialJidoriError::Extent {
                    actual: line.inline_extent(),
                    expected,
                });
            }
        }
    }
    Ok(())
}

#[test]
fn jidori_over_warichu_preserves_the_requested_unit_width() {
    for mode in WritingMode::ALL {
        let paragraph = jidori_warichu_tab_paragraph(
            mode,
            Construct::jidori(1..3, PARALLEL_JIDORI_CELLS),
            crate::paragraph::TabAlignment::Start,
        )
        .expect("legal jidori over the complete warichu");
        let layout = crate::compose(&paragraph, &Style::default())
            .expect("the overlapping constructs compose");
        assert_eq!(layout.diagnostics(), []);
        let line = layout.lines().first().expect("the field has a line");
        let first_row = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (1..2))
            .expect("the first warichu member is retained");
        let second_row = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (2..3))
            .expect("the second warichu member is retained");
        assert_eq!(
            line.inline_origin().extent_to(first_row.inline()),
            ABSOLUTE_TAB_TARGET
        );
        assert_eq!(first_row.inline(), second_row.inline());
        assert_ne!(first_row.block(), second_row.block());
        assert_eq!(first_row.advance(), PARALLEL_MEMBER_ADVANCE);
        assert_eq!(second_row.advance(), PARALLEL_MEMBER_ADVANCE);
        assert!(
            line.inline_extent() >= ABSOLUTE_TAB_TARGET.clamped_add(PARALLEL_JIDORI_TARGET),
            "the consumed parallel unit must retain its three-cell floor, mode={mode:?}"
        );
    }
}

#[test]
fn jidori_over_tab_and_warichu_keeps_end_target_and_reserved_tail() {
    for mode in WritingMode::ALL {
        let paragraph = jidori_warichu_tab_paragraph(
            mode,
            Construct::jidori(0..3, TABBED_JIDORI_CELLS),
            crate::paragraph::TabAlignment::End,
        )
        .expect("legal jidori spanning a line tab and warichu");
        let layout = crate::compose(&paragraph, &Style::default())
            .expect("the tabbed parallel jidori composes");
        assert_eq!(layout.diagnostics(), []);
        let line = layout.lines().first().expect("the field has a line");
        let first_row = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (1..2))
            .expect("the first warichu member is retained");
        let second_row = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range() == (2..3))
            .expect("the second warichu member is retained");
        assert_eq!(first_row.inline(), second_row.inline());
        assert_ne!(first_row.block(), second_row.block());
        for row in [first_row, second_row] {
            assert_eq!(row.advance(), PARALLEL_MEMBER_ADVANCE);
            assert_eq!(
                line.inline_origin()
                    .extent_to(row.inline())
                    .clamped_add(row.advance()),
                ABSOLUTE_TAB_TARGET,
                "End alignment targets the body before the outward jidori tail, mode={mode:?}"
            );
        }
        assert_eq!(
            line.inline_extent(),
            TABBED_JIDORI_TARGET,
            "the unopenable surplus remains after the consumed unit, mode={mode:?}"
        );
    }
}

#[test]
fn kinsoku_levels_and_reclassification_cover_every_declared_policy() {
    assert_eq!(kinsoku_level_bit(KinsokuLevel::VeryLoose), 0b0001);
    assert_eq!(kinsoku_level_bit(KinsokuLevel::Loose), 0b0010);
    assert_eq!(kinsoku_level_bit(KinsokuLevel::Strict), 0b0100);
    assert_eq!(kinsoku_level_bit(KinsokuLevel::VeryStrict), 0b1000);

    let strict = Style::default();
    assert_eq!(reclassified_break_class(&strict, 10, Some('ぁ')), 16);
    assert_eq!(reclassified_break_class(&strict, 11, Some('ぁ')), 15);
    assert_eq!(reclassified_break_class(&strict, 11, Some('ァ')), 16);
    assert_eq!(reclassified_break_class(&strict, 19, Some('日')), 19);
    let iteration = Style::builder()
        .iteration_mark_at_line_head(IterationMarkAtLineHead::Permitted)
        .build()
        .expect("valid iteration style");
    assert_eq!(reclassified_break_class(&iteration, 9, Some('々')), 19);
    assert_eq!(reclassified_break_class(&iteration, 20, Some('々')), 20);
    assert_eq!(reclassified_break_class(&iteration, 21, Some('々')), 21);
    let very_strict = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryStrict)
        .iteration_mark_at_line_head(IterationMarkAtLineHead::Permitted)
        .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect("valid very-strict style");
    assert_eq!(reclassified_break_class(&very_strict, 12, Some('々')), 12);
    assert_eq!(reclassified_break_class(&very_strict, 10, Some('ぁ')), 10);
}

#[test]
fn very_loose_relaxation_uses_the_expected_classes() {
    let very_loose = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryLoose)
        .build()
        .expect("valid very-loose style");
    assert!(c_3_relaxes_boundary(
        &very_loose,
        crate::spec::ClassPair::new(3, 19),
        (None, None),
    ));
    assert!(c_3_relaxes_boundary(
        &very_loose,
        crate::spec::ClassPair::new(8, 8),
        (Some('〳'), Some('〵')),
    ));
    assert!(!c_3_relaxes_boundary(
        &very_loose,
        crate::spec::ClassPair::new(19, 19),
        (Some('日'), Some('本')),
    ));
}

#[test]
fn loose_relaxation_matches_character_and_class_pairs() {
    let loose = Style::builder()
        .kinsoku_level(KinsokuLevel::Loose)
        .build()
        .expect("valid loose style");
    for pair in [
        (5, 19, Some('・'), Some('日')),
        (19, 5, Some('日'), Some('･')),
        (8, 8, Some('…'), Some('…')),
        (8, 8, Some('‥'), Some('‥')),
        (13, 19, Some('%'), Some('日')),
        (19, 13, Some('日'), Some('％')),
    ] {
        assert!(c_3_relaxes_boundary(
            &loose,
            crate::spec::ClassPair::new(pair.0, pair.1),
            (pair.2, pair.3),
        ));
    }
    for pair in [
        (20, 19, Some('・'), Some('日')),
        (25, 25, Some('・'), Some('m')),
        (8, 20, Some('…'), Some('…')),
        (19, 20, Some('日'), Some('％')),
    ] {
        assert!(!c_3_relaxes_boundary(
            &loose,
            crate::spec::ClassPair::new(pair.0, pair.1),
            (pair.2, pair.3),
        ));
    }
    assert!(!c_3_relaxes_boundary(
        &loose,
        crate::spec::ClassPair::new(27, 27),
        (Some('a'), Some('a')),
    ));
}

#[test]
fn very_loose_same_kind_requires_two_inseparable_characters() {
    let very_loose = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryLoose)
        .build()
        .expect("valid very-loose style");
    assert!(!c_3_relaxes_boundary(
        &very_loose,
        crate::spec::ClassPair::new(27, 27),
        (None, None),
    ));
    assert!(!c_3_relaxes_boundary(
        &very_loose,
        crate::spec::ClassPair::new(8, 20),
        (Some('〳'), Some('〵')),
    ));
    assert!(!c_3_relaxes_boundary(
        &very_loose,
        crate::spec::ClassPair::new(27, 27),
        (Some('a'), Some('a')),
    ));
}

#[test]
fn matrix_relaxation_differs_from_level_reclassification() {
    let strict = Style::default();
    let very_strict = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryStrict)
        .iteration_mark_at_line_head(IterationMarkAtLineHead::Permitted)
        .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect("valid very-strict style");
    let matrix = Style::builder()
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect("valid matrix style");
    assert_eq!(reclassified_break_class(&matrix, 10, Some('ぁ')), 10);
    assert!(c_3_relaxes_boundary(
        &matrix,
        crate::spec::ClassPair::new(10, 19),
        (None, None),
    ));
    assert!(!c_3_relaxes_boundary(
        &strict,
        crate::spec::ClassPair::new(10, 19),
        (None, None),
    ));
    assert!(!c_3_relaxes_boundary(
        &very_strict,
        crate::spec::ClassPair::new(3, 10),
        (Some('々'), Some('%')),
    ));
}

#[test]
fn iteration_matrix_relaxation_keeps_iteration_classes_distinct() {
    let strict = Style::default();
    let iteration = Style::builder()
        .iteration_mark_at_line_head(IterationMarkAtLineHead::Permitted)
        .build()
        .expect("valid iteration style");
    assert!(!c_3_relaxes_boundary(
        &iteration,
        crate::spec::ClassPair::new(19, 19),
        (Some('々'), None),
    ));
    assert!(!c_3_relaxes_boundary(
        &iteration,
        crate::spec::ClassPair::new(19, 19),
        (None, Some('々')),
    ));
    let iteration_matrix = Style::builder()
        .iteration_mark_at_line_head(IterationMarkAtLineHead::Permitted)
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect("valid iteration matrix style");
    assert!(c_3_relaxes_boundary(
        &iteration_matrix,
        crate::spec::ClassPair::new(9, 19),
        (Some('々'), None),
    ));
    assert!(c_3_relaxes_boundary(
        &iteration_matrix,
        crate::spec::ClassPair::new(19, 9),
        (None, Some('々')),
    ));
    assert!(!c_3_relaxes_boundary(
        &iteration_matrix,
        crate::spec::ClassPair::new(21, 4),
        (Some('々'), Some('？')),
    ));
    assert!(!c_3_relaxes_boundary(
        &iteration_matrix,
        crate::spec::ClassPair::new(19, 20),
        (Some('日'), Some('々')),
    ));
    assert!(!c_3_relaxes_boundary(
        &strict,
        crate::spec::ClassPair::new(19, 19),
        (Some('々'), None),
    ));
    assert!(!c_3_relaxes_boundary(
        &iteration,
        crate::spec::ClassPair::new(19, 19),
        (Some('日'), Some('本')),
    ));
}

#[test]
fn loose_matrix_relaxation_uses_its_declared_pair() {
    let loose_matrix = Style::builder()
        .kinsoku_level(KinsokuLevel::Loose)
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect("valid loose matrix style");
    assert!(c_3_relaxes_boundary(
        &loose_matrix,
        crate::spec::ClassPair::new(10, 19),
        (None, None),
    ));
}

#[test]
fn inseparable_member_policy_compares_the_declared_character_kind() {
    let style = Style::default();
    assert!(cl_08_same_kind(&style, Some('—'), Some('—')));
    assert!(cl_08_same_kind(&style, Some('〳'), Some('〵')));
    assert!(!cl_08_same_kind(&style, Some('〳'), Some('A')));
    assert!(!cl_08_same_kind(&style, Some('A'), Some('〵')));
    assert!(!cl_08_same_kind(&style, Some('—'), Some('…')));
    assert!(!cl_08_same_kind(&style, None, Some('〵')));

    let member = Style::builder()
        .inseparable_kind(crate::style::InseparableKind::Member)
        .build()
        .expect("the answer excludes nothing");
    assert!(!cl_08_same_kind(&member, Some('〳'), Some('〵')));
    assert!(cl_08_same_kind(&member, Some('〳'), Some('〳')));
}
#[test]
fn break_legality_keeps_common_prohibitions_and_tab_cut() {
    use crate::paragraph::{TabAlignment, TabStop};

    let opening = Paragraph::builder(
        text("（A").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .breaks([Break::allowed(3)])
    .build()
    .expect("valid opening paragraph");
    assert!(break_is_legal(&opening, &Style::default(), 0));
    assert!(!break_is_legal(&opening, &Style::default(), 3));
    assert!(break_is_legal(
        &opening,
        &Style::default(),
        opening.text.source().len()
    ));

    let formula_after_opening = Paragraph::builder(
        text("（=b").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .breaks([Break::allowed(3)])
    .constructs([Construct::formula(0..5)])
    .build()
    .expect("valid formula break beside a math symbol");
    assert!(!break_is_legal(
        &formula_after_opening,
        &Style::default(),
        3
    ));

    let closing = Paragraph::builder(
        text("A）").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .breaks([Break::allowed(1)])
    .build()
    .expect("valid closing paragraph");
    assert!(!break_is_legal(&closing, &Style::default(), 1));

    let opening_before_iteration = Paragraph::builder(
        text("（々").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .breaks([Break::allowed(3)])
    .build()
    .expect("valid opening/iteration paragraph");
    let iteration = Style::builder()
        .iteration_mark_at_line_head(IterationMarkAtLineHead::Permitted)
        .build()
        .expect("valid iteration style");
    assert!(!break_is_legal(&opening_before_iteration, &iteration, 3));

    let percent_before_closing = Paragraph::builder(
        text("%）").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .breaks([Break::allowed(1)])
    .build()
    .expect("valid percent/closing paragraph");
    assert!(!break_is_legal(
        &percent_before_closing,
        &Style::magazine_2020(),
        1
    ));

    let tab = Paragraph::builder(
        mapped_text("A\t", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .tab_stops([TabStop::new(
        crate::axis::InlineExtent::from_units(2_000),
        TabAlignment::Start,
    )
    .expect("valid stop")])
    .build()
    .expect("valid tab paragraph");
    assert!(break_is_legal(&tab, &Style::default(), 1));
}

/// Builds the one kinsoku style the relaxation-reach tests ask about.
fn relaxation_style(
    level: KinsokuLevel,
    mechanism: RelaxationMechanism,
    iteration: IterationMarkAtLineHead,
) -> Result<Style, crate::style::StyleError> {
    let mut builder = Style::builder()
        .kinsoku_level(level)
        .relaxation_mechanism(mechanism)
        .iteration_mark_at_line_head(iteration);
    if level == KinsokuLevel::VeryStrict {
        builder = builder.grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable);
    }
    builder.build()
}

/// Whether the one boundary at byte `offset` of a two-character paragraph may break.
#[cfg(test)]
fn pair_breaks(source: &str, offset: usize, style: &Style) -> Result<bool, crate::InputError> {
    let paragraph = Paragraph::builder(text(source)?, crate::axis::InlineExtent::from_units(1_000))
        .breaks([Break::allowed(offset)])
        .build()?;
    Ok(break_is_legal(&paragraph, style, offset))
}

/// The loose and strict styles under `permitted` and `replaced`, each with the answer `reclassify` and the answer `matrix`.
fn iteration_mark_styles() -> Result<Vec<(Style, Style)>, crate::style::StyleError> {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism};

    let mut styles = Vec::new();
    for level in [KinsokuLevel::Loose, KinsokuLevel::Strict] {
        for iteration in [
            IterationMarkAtLineHead::Permitted,
            IterationMarkAtLineHead::Replaced,
        ] {
            styles.push((
                relaxation_style(level, RelaxationMechanism::Reclassify, iteration)?,
                relaxation_style(level, RelaxationMechanism::Matrix, iteration)?,
            ));
        }
    }
    Ok(styles)
}

#[test]
fn an_iteration_mark_under_reclassify_is_asked_as_an_ideograph_and_nothing_more() {
    for (reclassify, matrix) in
        iteration_mark_styles().expect("iteration fixtures contain valid relaxation styles")
    {
        for source in ["№々", "々？", "々ゝ"] {
            assert!(
                !pair_breaks(source, 3, &reclassify)
                    .expect("pair fixture has valid source and break boundary"),
                "{source}, {reclassify:?}"
            );
            assert!(
                pair_breaks(source, 3, &matrix)
                    .expect("pair fixture has valid source and break boundary"),
                "{source}, {matrix:?}"
            );
        }
        for source in ["日々", "々日"] {
            assert!(
                pair_breaks(source, 3, &reclassify)
                    .expect("pair fixture has valid source and break boundary"),
                "{source}, {reclassify:?}"
            );
            assert!(
                pair_breaks(source, 3, &matrix)
                    .expect("pair fixture has valid source and break boundary"),
                "{source}, {matrix:?}"
            );
        }
    }
}

#[test]
fn the_two_answers_part_after_an_iteration_mark_where_the_level_relaxes_nothing_else() {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism};

    let permitted =
        |level, mechanism| relaxation_style(level, mechanism, IterationMarkAtLineHead::Permitted);
    let strict_reclassify = permitted(KinsokuLevel::Strict, RelaxationMechanism::Reclassify)
        .expect("permitted iteration answers form a valid style");
    let strict_matrix = permitted(KinsokuLevel::Strict, RelaxationMechanism::Matrix)
        .expect("permitted iteration answers form a valid style");
    let loose_reclassify = permitted(KinsokuLevel::Loose, RelaxationMechanism::Reclassify)
        .expect("permitted iteration answers form a valid style");
    let loose_matrix = permitted(KinsokuLevel::Loose, RelaxationMechanism::Matrix)
        .expect("permitted iteration answers form a valid style");
    assert!(
        !pair_breaks("々‐", 3, &strict_reclassify)
            .expect("pair fixture has valid source and break boundary")
    );
    assert!(
        pair_breaks("々‐", 3, &strict_matrix)
            .expect("pair fixture has valid source and break boundary")
    );
    assert!(
        pair_breaks("々‐", 3, &loose_reclassify)
            .expect("pair fixture has valid source and break boundary")
    );
    assert!(
        !pair_breaks("々：", 3, &loose_reclassify)
            .expect("pair fixture has valid source and break boundary")
    );
    assert!(
        pair_breaks("々：", 3, &loose_matrix)
            .expect("pair fixture has valid source and break boundary")
    );

    let before_reference_mark = Paragraph::builder(
        text("々日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(1_000),
    )
    .breaks([Break::allowed(3)])
    .constructs([Construct::reference_mark(
        3..6,
        text("*").expect("fixture text has complete source clusters"),
    )])
    .build()
    .expect("valid reference-mark paragraph");
    for reclassify in [&strict_reclassify, &loose_reclassify] {
        assert!(!break_is_legal(&before_reference_mark, reclassify, 3));
    }
    for matrix in [&strict_matrix, &loose_matrix] {
        assert!(break_is_legal(&before_reference_mark, matrix, 3));
    }
    let very_loose = permitted(KinsokuLevel::VeryLoose, RelaxationMechanism::Reclassify)
        .expect("permitted iteration answers form a valid style");
    assert!(break_is_legal(&before_reference_mark, &very_loose, 3));
}

#[test]
fn an_iteration_mark_at_very_loose_is_an_iteration_mark_under_either_answer() {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism};

    for mechanism in [RelaxationMechanism::Reclassify, RelaxationMechanism::Matrix] {
        let very_loose = relaxation_style(
            KinsokuLevel::VeryLoose,
            mechanism,
            IterationMarkAtLineHead::Permitted,
        )
        .expect("fixture relaxation answers form a valid style");
        for source in ["№々", "々？", "々ゝ"] {
            assert!(
                pair_breaks(source, 3, &very_loose)
                    .expect("pair fixture has valid source and break boundary"),
                "{source}, {mechanism:?}"
            );
        }
        let prolonged_sound_mark = match mechanism {
            RelaxationMechanism::Reclassify => 16,
            RelaxationMechanism::Matrix => 10,
        };
        assert_eq!(
            reclassified_break_class(&very_loose, 10, Some('ー')),
            prolonged_sound_mark
        );
        assert_eq!(reclassified_break_class(&very_loose, 9, Some('々')), 19);
        let prohibited = relaxation_style(
            KinsokuLevel::Strict,
            mechanism,
            IterationMarkAtLineHead::Prohibited,
        )
        .expect("fixture relaxation answers form a valid style");
        assert!(
            !pair_breaks("日々", 3, &prohibited)
                .expect("pair fixture has valid source and break boundary")
        );
        assert!(
            !pair_breaks("々？", 3, &prohibited)
                .expect("pair fixture has valid source and break boundary")
        );
    }
}

/// A paragraph of full-em characters whose second through second-to-last are a warichu with both brackets declared, offered one break at byte `offset`.
#[cfg(test)]
fn warichu_paragraph(source: &str, offset: usize) -> Result<Paragraph, super::FixtureError> {
    let closing = source
        .chars()
        .count()
        .checked_sub(2)
        .ok_or(super::FixtureError::Missing(
            "a warichu between two characters",
        ))?;
    let shaped = mapped_text(source, Frame::FullEm, |ordinal, cluster| {
        if ordinal == 1 || ordinal == closing {
            cluster.with_role(ClusterRole::WarichuBracket)
        } else {
            cluster
        }
    })?;
    let end = source
        .len()
        .checked_sub(3)
        .ok_or(super::FixtureError::Missing(
            "a full-em character after the warichu",
        ))?;
    Ok(
        Paragraph::builder(shaped, crate::axis::InlineExtent::from_units(2_000))
            .breaks([Break::allowed(offset)])
            .constructs([Construct::warichu(3..end)])
            .build()?,
    )
}

#[test]
fn no_level_breaks_just_inside_the_brackets_of_a_warichu() {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism};

    let inner = [
        ("前（ー字）後", 6),
        ("前（（字）後", 6),
        ("前（‐字）後", 6),
        ("前（々字）後", 6),
        ("前（字‐）後", 12),
        ("前（字？）後", 12),
        ("前（字））後", 12),
        ("前（字ー）後", 12),
    ];
    for level in [
        KinsokuLevel::VeryLoose,
        KinsokuLevel::Loose,
        KinsokuLevel::Strict,
        KinsokuLevel::VeryStrict,
    ] {
        let mechanisms: &[RelaxationMechanism] = match level {
            KinsokuLevel::VeryStrict => &[RelaxationMechanism::Matrix],
            KinsokuLevel::VeryLoose | KinsokuLevel::Loose | KinsokuLevel::Strict => {
                &[RelaxationMechanism::Reclassify, RelaxationMechanism::Matrix]
            },
        };
        for &mechanism in mechanisms {
            for iteration in [
                IterationMarkAtLineHead::Prohibited,
                IterationMarkAtLineHead::Permitted,
            ] {
                let style = relaxation_style(level, mechanism, iteration)
                    .expect("fixture relaxation answers form a valid style");
                for (source, offset) in inner {
                    assert!(
                        !break_is_legal(
                            &warichu_paragraph(source, offset)
                                .expect("warichu fixture keeps both surrounding characters"),
                            &style,
                            offset
                        ),
                        "{source} at {offset}, {level:?}, {mechanism:?}, {iteration:?}"
                    );
                }
                let prolonged_sound_mark = match mechanism {
                    RelaxationMechanism::Reclassify => 16,
                    RelaxationMechanism::Matrix => 10,
                };
                assert_eq!(
                    reclassified_break_class(&style, 10, Some('ー')),
                    prolonged_sound_mark,
                    "the mechanism decides the mark's class and not the bracket's boundary"
                );
            }
        }
    }
}

#[test]
fn warichu_outer_boundaries_keep_their_class_specific_relaxation() {
    let very_loose = relaxation_style(
        KinsokuLevel::VeryLoose,
        RelaxationMechanism::Reclassify,
        IterationMarkAtLineHead::Prohibited,
    )
    .expect("fixture relaxation answers form a valid style");
    assert!(break_is_legal(
        &warichu_paragraph("№（字字）後", 3)
            .expect("warichu fixture keeps both surrounding characters"),
        &very_loose,
        3
    ));
    let loose = relaxation_style(
        KinsokuLevel::Loose,
        RelaxationMechanism::Reclassify,
        IterationMarkAtLineHead::Prohibited,
    )
    .expect("fixture relaxation answers form a valid style");
    assert!(break_is_legal(
        &warichu_paragraph("前（字字）‐", 15)
            .expect("warichu fixture keeps both surrounding characters"),
        &loose,
        15
    ));
    assert!(common_prohibition(28, 19));
    assert!(common_prohibition(19, 29));
    assert!(!common_prohibition(29, 19));
    assert!(!common_prohibition(19, 28));
}

/// Whether the one boundary between the two characters of `source` may break, with `construct` over the character at `side`.
#[cfg(test)]
fn construct_pair_breaks(
    source: &str,
    side: usize,
    construct: impl Fn(Range<usize>) -> Result<Construct, crate::InputError>,
    style: &Style,
) -> Result<bool, crate::InputError> {
    let offset = source.chars().next().map_or(0, char::len_utf8);
    let range = if side == 0 {
        0..offset
    } else {
        offset..source.len()
    };
    let paragraph = Paragraph::builder(text(source)?, crate::axis::InlineExtent::from_units(1_000))
        .breaks([Break::allowed(offset)])
        .constructs([construct(range)?])
        .build()?;
    Ok(break_is_legal(&paragraph, style, offset))
}

/// A reference mark (cl-20) over an ideographic iteration mark.
fn reference_mark(range: Range<usize>) -> Result<Construct, crate::InputError> {
    Ok(Construct::reference_mark(range, text("*")?))
}

#[test]
fn a_reference_mark_over_an_iteration_mark_is_a_reference_mark_at_every_level() {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism};

    for level in [
        KinsokuLevel::VeryLoose,
        KinsokuLevel::Loose,
        KinsokuLevel::Strict,
        KinsokuLevel::VeryStrict,
    ] {
        let mechanisms: &[RelaxationMechanism] = match level {
            KinsokuLevel::VeryStrict => &[RelaxationMechanism::Matrix],
            KinsokuLevel::VeryLoose | KinsokuLevel::Loose | KinsokuLevel::Strict => {
                &[RelaxationMechanism::Reclassify, RelaxationMechanism::Matrix]
            },
        };
        for &mechanism in mechanisms {
            for iteration in [
                IterationMarkAtLineHead::Prohibited,
                IterationMarkAtLineHead::Permitted,
                IterationMarkAtLineHead::Replaced,
            ] {
                let style = relaxation_style(level, mechanism, iteration)
                    .expect("fixture relaxation answers form a valid style");
                assert!(
                    !construct_pair_breaks("日々", 1, reference_mark, &style)
                        .expect("construct pair has a valid association and break"),
                    "{level:?}, {mechanism:?}, {iteration:?}"
                );
                let bare_breaks = match iteration {
                    IterationMarkAtLineHead::Prohibited => level == KinsokuLevel::VeryLoose,
                    IterationMarkAtLineHead::Permitted | IterationMarkAtLineHead::Replaced => {
                        level != KinsokuLevel::VeryStrict
                    },
                };
                assert_eq!(
                    pair_breaks("日々", 3, &style)
                        .expect("pair fixture has valid source and break boundary"),
                    bare_breaks,
                    "{level:?}, {mechanism:?}, {iteration:?}"
                );
                let prolonged_sound_mark = match mechanism {
                    RelaxationMechanism::Reclassify => 16,
                    RelaxationMechanism::Matrix => 10,
                };
                assert_eq!(
                    reclassified_break_class(&style, 10, Some('ー')),
                    prolonged_sound_mark,
                    "a note reaches the class it names, and a construct's class is not one"
                );
                assert_eq!(reclassified_break_class(&style, 20, Some('々')), 20);
            }
        }
    }
}

#[test]
fn matrix_does_not_relax_an_iteration_mark_a_construct_has_classed() {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism};

    let emphasis = |range| Ok(Construct::emphasis_dots(range, '﹅'));
    let script = |range| -> Result<Construct, crate::InputError> {
        Ok(Construct::script(range, text("注")?))
    };
    for level in [KinsokuLevel::Loose, KinsokuLevel::Strict] {
        let matrix = relaxation_style(
            level,
            RelaxationMechanism::Matrix,
            IterationMarkAtLineHead::Permitted,
        )
        .expect("fixture relaxation answers form a valid style");
        for source in ["々？", "々：", "々ゝ"] {
            assert!(
                pair_breaks(source, 3, &matrix)
                    .expect("pair fixture has valid source and break boundary"),
                "{source}"
            );
            assert!(
                !construct_pair_breaks(source, 0, emphasis, &matrix)
                    .expect("construct pair has a valid association and break"),
                "{source}"
            );
            assert!(
                !construct_pair_breaks(source, 0, script, &matrix)
                    .expect("construct pair has a valid association and break"),
                "{source}"
            );
        }
    }
}

#[test]
fn a_named_middle_dot_percent_sign_or_leader_is_relaxed_only_in_its_own_class() {
    use crate::style::{
        InseparableKind, IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism,
    };

    let loose = relaxation_style(
        KinsokuLevel::Loose,
        RelaxationMechanism::Reclassify,
        IterationMarkAtLineHead::Prohibited,
    )
    .expect("fixture relaxation answers form a valid style");
    for source in ["日・", "日％", "日%", "……", "‥‥"] {
        assert!(
            pair_breaks(source, 3, &loose)
                .expect("pair fixture has valid source and break boundary"),
            "{source}"
        );
        assert!(
            !construct_pair_breaks(source, 1, reference_mark, &loose)
                .expect("construct pair has a valid association and break"),
            "{source}"
        );
    }
    assert!(
        pair_breaks("日･", 3, &loose).expect("pair fixture has valid source and break boundary")
    );
    assert!(
        pair_breaks("･？", 3, &loose).expect("pair fixture has valid source and break boundary")
    );

    let mark_family = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryLoose)
        .inseparable_kind(InseparableKind::MarkFamily)
        .build()
        .expect("valid very-loose style");
    for source in ["〳〵", "〴〵", "〵〳", "〵〴"] {
        assert!(
            pair_breaks(source, 3, &mark_family)
                .expect("pair fixture has valid source and break boundary"),
            "{source}"
        );
        assert!(
            !construct_pair_breaks(source, 1, reference_mark, &mark_family)
                .expect("construct pair has a valid association and break"),
            "{source}"
        );
    }
    assert!(
        !construct_pair_breaks("〵〵", 1, reference_mark, &mark_family)
            .expect("construct pair has a valid association and break")
    );
}

/// A paragraph of two clusters on the proportional frame, 500 units each, offered one break between them on a measure of 500.
#[cfg(test)]
fn proportional_pair(
    first: &str,
    second: &str,
    role: Option<ClusterRole>,
) -> Result<Paragraph, crate::InputError> {
    let source = [first, second].concat();
    let with_role = |cluster: Cluster| match role {
        Some(role) => cluster.with_role(role),
        None => cluster,
    };
    let shaped = ShapedText::new(
        &source,
        Size::square(1_000)?,
        Frame::Proportional,
        [
            with_role(Cluster::new(
                0..first.len(),
                crate::axis::InlineExtent::from_units(500),
            )),
            with_role(Cluster::new(
                first.len()..source.len(),
                crate::axis::InlineExtent::from_units(500),
            )),
        ],
    )?;
    Paragraph::builder(shaped, crate::axis::InlineExtent::from_units(500))
        .breaks([Break::allowed(first.len())])
        .build()
}

#[test]
fn repeated_western_letters_numerals_and_unit_symbols_stay_together() {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism};

    let very_loose = relaxation_style(
        KinsokuLevel::VeryLoose,
        RelaxationMechanism::Reclassify,
        IterationMarkAtLineHead::Prohibited,
    )
    .expect("fixture relaxation answers form a valid style");
    let loose = relaxation_style(
        KinsokuLevel::Loose,
        RelaxationMechanism::Reclassify,
        IterationMarkAtLineHead::Prohibited,
    )
    .expect("fixture relaxation answers form a valid style");
    for role in [
        None,
        Some(ClusterRole::GroupedNumeral),
        Some(ClusterRole::UnitSymbol),
    ] {
        for (first, second) in [
            ("a", "a"),
            ("e\u{301}", "e\u{301}"),
            ("1\u{fe0f}", "1\u{fe0f}"),
            ("\u{e9}", "\u{e9}"),
        ] {
            let pair = proportional_pair(first, second, role)
                .expect("proportional fixture contains two valid clusters");
            assert!(
                !break_is_legal(&pair, &very_loose, first.len()),
                "{first}{second}, {role:?}"
            );
            assert!(
                !break_is_legal(&pair, &loose, first.len()),
                "{first}{second}, {role:?}"
            );
        }
        for (first, second) in [
            ("Ａ", "A"),
            ("A", "Ａ"),
            ("１", "1"),
            ("1", "１"),
            ("\u{e9}", "e\u{301}"),
            ("Ｅ\u{301}", "E\u{301}"),
            ("a", "b"),
        ] {
            let pair = proportional_pair(first, second, role)
                .expect("proportional fixture contains two valid clusters");
            assert!(
                !break_is_legal(&pair, &very_loose, first.len()),
                "{first}{second}, {role:?}"
            );
        }
    }
}

/// A cluster of two scalar values is not a math symbol to a formula break, even when its first scalar is one: `=` with U+0338 over it is charged as a break before neither class, as the cluster is set.
#[test]
fn a_formula_break_before_a_cluster_of_two_scalars_is_charged_as_before_neither_class() {
    let shaped = ShapedText::new(
        "a+=\u{338}c",
        Size::square(1_000).expect("positive fixture size"),
        Frame::Proportional,
        [
            Cluster::new(0..1, crate::axis::InlineExtent::from_units(500)),
            Cluster::new(1..2, crate::axis::InlineExtent::from_units(500)),
            Cluster::new(2..5, crate::axis::InlineExtent::from_units(500)),
            Cluster::new(5..6, crate::axis::InlineExtent::from_units(500)),
        ],
    )
    .expect("valid text with a two-scalar cluster");
    let formula = Paragraph::builder(shaped, crate::axis::InlineExtent::from_units(8_000))
        .constructs([Construct::formula(0..6)])
        .build()
        .expect("valid independent formula");
    assert_eq!(formula_break_penalty(&formula, 1), 5_184_000_000);
    assert_eq!(formula_break_penalty(&formula, 2), 10_368_000_000);
    assert_eq!(formula_break_penalty(&formula, 5), 10_368_000_000);
}

#[test]
fn formula_break_penalties_are_exact() {
    let formula = Paragraph::builder(
        mapped_text("A=+B", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .constructs([Construct::formula(0..4)])
    .build()
    .expect("valid independent formula");
    assert_eq!(formula_break_penalty(&formula, 0), 0);
    assert_eq!(formula_break_penalty(&formula, 1), 0);
    assert_eq!(formula_break_penalty(&formula, 2), 5_184_000_000);
    assert_eq!(formula_break_penalty(&formula, 3), 10_368_000_000);
    assert_eq!(formula_break_penalty(&formula, 4), 0);
}

#[test]
fn script_attachments_are_centered_with_integer_division() {
    let (script_line, _) = script_attachment_fixture().expect("valid script attachment fixture");
    assert_eq!(script_line.attachments.len(), 1);
    assert_eq!(script_line.attachments[0].inline().units(), 500_i32);

    assert_eq!(script_line.attachments[0].block().units(), 1_000_i32);
    assert_eq!(script_line.block_extent.units(), 2_000_i32);
}

#[test]
fn subscript_attachments_reserve_the_opposite_block_side() {
    let (script_line, mut construct_ordinals) =
        script_attachment_fixture().expect("valid script attachment fixture");
    let exact_inline = [0_i64, 1_000].map(WideOffset::<Inline>::from_wide);
    let subscript = Paragraph::builder(
        text("ab").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::script_at(
        0..2,
        text("x").expect("fixture text has complete source clusters"),
        crate::ScriptPosition::Subscript,
    )])
    .build()
    .expect("valid subscript paragraph");
    let mut subscript_line = line(0..2, script_line.clusters);
    place_attachments(
        AttachmentInput {
            input: (LineContext {
                start: 0,
                end: 2,
                index: 0,
            })
            .with_style(&subscript, &Style::default()),
            exact: ExactLine {
                block_origin: WideOffset::<Block>::from_wide(1_000),
                positions: &exact_inline,
                ruby: None,
            },
        },
        &mut subscript_line,
        &mut construct_ordinals,
        &mut crate::trace::Trace::off(),
    )
    .expect("valid subscript attachments");
    assert_eq!(subscript_line.attachments.len(), 1);
    assert_eq!(subscript_line.attachments[0].inline().units(), 500_i32);
    assert_eq!(subscript_line.attachments[0].block().units(), 2_000_i32);
    assert_eq!(subscript_line.block_extent.units(), 2_000_i32);
}

#[test]
fn two_sided_script_attachments_reserve_both_block_sides() {
    let (script_line, mut construct_ordinals) =
        script_attachment_fixture().expect("valid script attachment fixture");
    let exact_inline = [0_i64, 1_000].map(WideOffset::<Inline>::from_wide);
    let both = Paragraph::builder(
        text("ab").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([
        Construct::script(
            0..1,
            text("x").expect("fixture text has complete source clusters"),
        ),
        Construct::script_at(
            1..2,
            text("y").expect("fixture text has complete source clusters"),
            crate::ScriptPosition::Subscript,
        ),
    ])
    .build()
    .expect("valid two-sided paragraph");
    let mut both_line = line(0..2, script_line.clusters);
    place_attachments(
        AttachmentInput {
            input: (LineContext {
                start: 0,
                end: 2,
                index: 0,
            })
            .with_style(&both, &Style::default()),
            exact: ExactLine {
                block_origin: WideOffset::<Block>::from_wide(1_000),
                positions: &exact_inline,
                ruby: None,
            },
        },
        &mut both_line,
        &mut construct_ordinals,
        &mut crate::trace::Trace::off(),
    )
    .expect("valid two-sided attachments");
    assert_eq!(both_line.attachments.len(), 2);
    assert_eq!(both_line.block_extent.units(), 3_000_i32);
}

#[test]
fn vertical_script_attachments_follow_block_direction() {
    let (script_line, mut construct_ordinals) =
        script_attachment_fixture().expect("valid script attachment fixture");
    let exact_inline = [0_i64, 1_000].map(WideOffset::<Inline>::from_wide);
    let vertical_subscript = Paragraph::builder(
        text("ab").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .constructs([Construct::script_at(
        0..2,
        text("x").expect("fixture text has complete source clusters"),
        crate::ScriptPosition::Subscript,
    )])
    .build()
    .expect("valid vertical subscript paragraph");
    let mut vertical_line = line(0..2, script_line.clusters.clone());
    place_attachments(
        AttachmentInput {
            input: (LineContext {
                start: 0,
                end: 2,
                index: 0,
            })
            .with_style(&vertical_subscript, &Style::default()),
            exact: ExactLine {
                block_origin: WideOffset::<Block>::from_wide(1_000),
                positions: &exact_inline,
                ruby: None,
            },
        },
        &mut vertical_line,
        &mut construct_ordinals,
        &mut crate::trace::Trace::off(),
    )
    .expect("valid vertical subscript attachments");
    assert_eq!(vertical_line.attachments[0].block().units(), 0_i32);
    let vertical_superscript = Paragraph::builder(
        text("ab").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .constructs([Construct::script(
        0..2,
        text("x").expect("fixture text has complete source clusters"),
    )])
    .build()
    .expect("valid vertical superscript paragraph");
    let mut vertical_super_line = line(0..2, script_line.clusters);
    place_attachments(
        AttachmentInput {
            input: (LineContext {
                start: 0,
                end: 2,
                index: 0,
            })
            .with_style(&vertical_superscript, &Style::default()),
            exact: ExactLine {
                block_origin: WideOffset::<Block>::from_wide(1_000),
                positions: &exact_inline,
                ruby: None,
            },
        },
        &mut vertical_super_line,
        &mut construct_ordinals,
        &mut crate::trace::Trace::off(),
    )
    .expect("valid vertical superscript attachments");

    assert_eq!(
        vertical_super_line.attachments[0].block().units(),
        1_000_i32
    );
}

#[test]
fn emphasis_attachments_center_each_declared_symbol() {
    let (script_line, mut construct_ordinals) =
        script_attachment_fixture().expect("valid script attachment fixture");
    let exact_inline = [0_i64, 1_000].map(WideOffset::<Inline>::from_wide);
    let emphasis = Paragraph::builder(
        text("ab").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::emphasis_dots(0..2, '・')])
    .build()
    .expect("valid emphasis paragraph");
    let mut emphasis_line = line(0..2, script_line.clusters);
    place_attachments(
        AttachmentInput {
            input: (LineContext {
                start: 0,
                end: 2,
                index: 0,
            })
            .with_style(&emphasis, &Style::default()),
            exact: ExactLine {
                block_origin: WideOffset::<Block>::from_wide(1_000),
                positions: &exact_inline,
                ruby: None,
            },
        },
        &mut emphasis_line,
        &mut construct_ordinals,
        &mut crate::trace::Trace::off(),
    )
    .expect("valid emphasis attachments");
    assert_eq!(
        emphasis_line
            .attachments
            .iter()
            .map(|attachment| {
                (
                    attachment.inline().units(),
                    attachment.block().units(),
                    attachment.symbol(),
                )
            })
            .collect::<Vec<_>>(),
        [
            (497_i32, 1_000_i32, Some('・')),
            (1_497_i32, 1_000_i32, Some('・'))
        ]
    );
}

fn script_attachment_fixture() -> Result<(crate::layout::Line, Vec<usize>), TabJustificationError> {
    let script = Paragraph::builder(text("ab")?, crate::axis::InlineExtent::from_units(4_000))
        .constructs([Construct::script(0..2, text("x")?)])
        .build()?;
    let mut script_line = line(
        0..2,
        vec![
            placement(
                0,
                &Cluster::new(0..1, crate::InlineExtent::from_units(1_000)),
                crate::InlineOffset::zero(),
                crate::CoordinateTransform::Identity,
            )?,
            placement(
                1,
                &Cluster::new(1..2, crate::InlineExtent::from_units(1_000)),
                crate::InlineOffset::from_units(1_000),
                crate::CoordinateTransform::Identity,
            )?,
        ],
    );
    let mut construct_ordinals = Vec::new();
    let exact_inline = [0_i64, 1_000].map(WideOffset::<Inline>::from_wide);
    place_attachments(
        AttachmentInput {
            input: (LineContext {
                start: 0,
                end: 2,
                index: 0,
            })
            .with_style(&script, &Style::default()),
            exact: ExactLine {
                block_origin: WideOffset::<Block>::from_wide(1_000),
                positions: &exact_inline,
                ruby: None,
            },
        },
        &mut script_line,
        &mut construct_ordinals,
        &mut crate::trace::Trace::off(),
    )?;
    Ok((script_line, construct_ordinals))
}

#[test]
fn local_orientation_distinguishes_horizontal_vertical_and_tate_chu_yoko() {
    let horizontal = Paragraph::builder(
        mapped_text("A", Frame::Proportional, |_, cluster| cluster)
            .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(2_000),
    )
    .build()
    .expect("valid horizontal paragraph");
    assert_eq!(
        local_orientation(&horizontal, 0, Frame::Proportional),
        (
            WritingMode::HorizontalTb,
            crate::CoordinateTransform::Identity
        )
    );

    let vertical = Paragraph::builder(
        mapped_text("A日", Frame::FullEm, |ordinal, cluster| {
            if ordinal == 0 {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .expect("mapped fixture preserves source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid vertical paragraph");
    assert_eq!(
        local_orientation(&vertical, 0, Frame::Proportional),
        (
            WritingMode::VerticalRl,
            crate::CoordinateTransform::RotateClockwise
        )
    );
    assert_eq!(
        local_orientation(&vertical, 1, Frame::FullEm),
        (
            WritingMode::VerticalRl,
            crate::CoordinateTransform::Identity
        )
    );

    let tcy = Paragraph::builder(
        text("12").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(3_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid tate-chu-yoko paragraph");
    assert_eq!(
        local_orientation(&tcy, 0, Frame::FullEm),
        (
            WritingMode::HorizontalTb,
            crate::CoordinateTransform::TateChuYoko
        )
    );

    let partial_tcy = Paragraph::builder(
        text("12日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid partial tate-chu-yoko paragraph");
    assert_eq!(
        local_orientation(&partial_tcy, 2, Frame::FullEm),
        (
            WritingMode::VerticalRl,
            crate::CoordinateTransform::Identity
        )
    );
}

#[test]
fn vertical_lines_progress_toward_negative_block_coordinates() {
    let paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(1_000),
    )
    .breaks(vec![Break::allowed(3)])
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid paragraph");
    let layout = crate::compose(&paragraph, &Style::default()).expect("composition succeeds");
    assert_eq!(layout.lines().len(), 2);
    assert!(layout.lines()[1].block_origin() < layout.lines()[0].block_origin());
}
