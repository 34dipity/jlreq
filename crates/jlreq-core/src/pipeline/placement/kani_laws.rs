// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::style::Remainder;

use super::{annotation_transform, proportional_shares};

#[kani::proof]
#[kani::unwind(10)]
fn common_prohibitions_and_word_pairs_survive_every_level() {
    use crate::spec::ClassPair;
    use crate::style::{
        InseparableKind, IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism, Style,
    };

    let before = kani::any::<u8>();
    let after = kani::any::<u8>();
    let protected = matches!(before, 1 | 28) || matches!(after, 2 | 6 | 7 | 29);
    let word = before == after && matches!(before, 24 | 25 | 27);
    kani::assume(protected || word);
    let keys = (char::from_u32(kani::any()), char::from_u32(kani::any()));
    let style = Style {
        kinsoku_level: match kani::any::<u8>() & 3 {
            0 => KinsokuLevel::VeryLoose,
            1 => KinsokuLevel::Loose,
            2 => KinsokuLevel::Strict,
            _ => KinsokuLevel::VeryStrict,
        },
        relaxation_mechanism: if kani::any() {
            RelaxationMechanism::Matrix
        } else {
            RelaxationMechanism::Reclassify
        },
        iteration_mark_at_line_head: match kani::any::<u8>() {
            0 => IterationMarkAtLineHead::Prohibited,
            1 => IterationMarkAtLineHead::Permitted,
            _ => IterationMarkAtLineHead::Replaced,
        },
        inseparable_kind: if kani::any() {
            InseparableKind::Member
        } else {
            InseparableKind::MarkFamily
        },
        ..Style::jlreq_2020()
    };
    kani::assert(
        !super::class_pair_allows_break(&style, ClassPair::new(before, after), keys, None),
        "jlreq-law-assertion:common-and-word-prohibitions",
    );
    kani::cover!(
        before == 27
            && keys == (Some('a'), Some('a'))
            && word
            && style.kinsoku_level() == KinsokuLevel::VeryLoose,
        "jlreq-law-branch:repeated-western-letter-at-very-loose"
    );
    kani::cover!(before == 24 && word, "jlreq-law-branch:grouped-numerals");
    kani::cover!(before == 25 && word, "jlreq-law-branch:unit-symbols");
    kani::cover!(
        before == 28 && after == 3,
        "jlreq-law-branch:warichu-before-hyphen"
    );
    kani::cover!(
        before == 10 && after == 7,
        "jlreq-law-branch:prolonged-sound-before-comma"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn grid_advance_excludes_both_script_bands() {
    use crate::axis::{WideExtent, block_extent};
    let (base, mark, script, mirrored) = kani::any::<(i32, i32, i32, i32)>();
    kani::assume(base > 0 && mark >= 0 && script >= 0 && mirrored >= 0);
    let total = mark.max(script);
    let actual = super::LineDepth::from_bands(
        block_extent(base),
        block_extent(total),
        block_extent(mirrored),
    );
    let enclosed = i64::from(base) + i64::from(total) + i64::from(mirrored);
    let script_box = i64::from(base) + i64::from(script) + i64::from(mirrored);
    let limit = i64::from(i32::MAX);
    kani::assert(
        actual.full == WideExtent::from_wide(enclosed)
            && actual.before == block_extent(total)
            && actual.reserved == block_extent(base)
            && i32::try_from(enclosed.min(limit)).map(block_extent) == Ok(actual.full.narrow()),
        "jlreq-law-assertion:page-annotation-space",
    );
    kani::cover!(mark > script && script > 0, "jlreq-law-branch:taller-mark");
    kani::cover!(script > mark, "jlreq-law-branch:taller-script");
    kani::cover!(
        enclosed > limit && script_box < limit,
        "jlreq-law-branch:only-enclosure-overflows"
    );
    kani::cover!(script_box > limit, "jlreq-law-branch:script-box-overflows");
    kani::cover!(
        total == 0 && mirrored > 0,
        "jlreq-law-branch:subscript-only"
    );
    kani::cover!(
        script > 0 && mirrored > 0 && enclosed <= limit,
        "jlreq-law-branch:both-scripts"
    );
    kani::cover!(enclosed == i64::from(base), "jlreq-law-branch:plain-body");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn page_reference_start_matches_the_wide_end_or_zero() {
    use crate::axis::{Inline, WideExtent, WideOffset};
    let minuend = kani::any::<i64>();
    let subtrahend = kani::any::<i64>();
    kani::assume(subtrahend >= 0);
    let actual = super::mark_origin(
        WideOffset::<Inline>::from_wide(minuend),
        WideExtent::from_wide(subtrahend),
    );
    let expected = (i128::from(minuend) - i128::from(subtrahend)).max(0);
    kani::assert(
        i64::try_from(expected).map(WideOffset::from_wide) == Ok(actual),
        "jlreq-law-assertion:reference-end-or-line-head",
    );
    kani::cover!(minuend < subtrahend, "jlreq-law-branch:overhang");
    kani::cover!(minuend == subtrahend, "jlreq-law-branch:exact");
    kani::cover!(minuend > subtrahend, "jlreq-law-branch:inset");
    kani::cover!(
        minuend == i64::MIN && subtrahend > 0,
        "jlreq-law-branch:wide-underflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn overhang_span(
    base_body: Option<super::RubyBodyInterval>,
    reading_hull: Option<super::RubyBodyInterval>,
) -> super::PlannedRubySpan {
    use crate::index::TypedIndex as _;

    super::PlannedRubySpan {
        key: super::RubySpanKey {
            id: super::RubySpanId {
                construct: crate::index::ConstructIndex::new(0),
                ordinal: 0,
            },
            base_range: 0..0,
            annotation_range: 0..0,
            distribution: None,
        },
        base_body,
        reading_hull,
        clusters: alloc::vec::Vec::new(),
        block_extent: crate::BlockExtent::zero(),
        ruby_em: crate::InlineExtent::zero(),
    }
}

fn overhang_oracle(start: i64, end: i64, allowance: i32) -> i128 {
    (i128::from(end) - i128::from(start))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX))
        .clamp(0, i128::from(i32::MAX))
        .min(i128::from(allowance))
}

#[kani::proof]
fn saved_ruby_overhang_uses_actual_hulls_and_policy_caps() {
    use crate::axis::WideOffset;

    let base_start = kani::any::<i64>();
    let base_end = kani::any::<i64>();
    let reading_start = kani::any::<i64>();
    let reading_end = kani::any::<i64>();
    let base = kani::any::<bool>().then_some(super::RubyBodyInterval {
        start: WideOffset::from_wide(base_start),
        end: WideOffset::from_wide(base_end),
    });
    let reading = kani::any::<bool>().then_some(super::RubyBodyInterval {
        start: WideOffset::from_wide(reading_start),
        end: WideOffset::from_wide(reading_end),
    });
    let span = overhang_span(base, reading);
    let before = kani::any::<i32>();
    let after = kani::any::<i32>();
    let witness = super::RubyTraceWitness {
        id: span.key.id,
        before_allowance: crate::InlineExtent::from_units(before),
        after_allowance: crate::InlineExtent::from_units(after),
    };
    let expected_before = overhang_oracle(reading_start, base_start, before);
    let expected_after = overhang_oracle(base_end, reading_end, after);
    let narrowed = (
        i32::try_from(expected_before),
        i32::try_from(expected_after),
    );
    kani::assert(
        narrowed.0.is_ok() && narrowed.1.is_ok(),
        "jlreq-law-assertion:overhang-oracle-fits-reported-domain",
    );
    let (Ok(before_taken), Ok(after_taken)) = narrowed else {
        return;
    };
    let expected = base.zip(reading).map(|_| crate::trace::Fact::RubyOverhang {
        construct: 0,
        before_allowance: before,
        after_allowance: after,
        before_taken,
        after_taken,
    });
    kani::assert(
        super::actual_ruby_overhang(&span, &witness) == expected,
        "jlreq-law-assertion:overhang-taken-matches-actual-outward-distance-and-cap",
    );
    kani::cover!(base.is_none(), "jlreq-law-branch:missing-base-hull");
    kani::cover!(
        base.is_some() && reading.is_none(),
        "jlreq-law-branch:empty-reading-hull"
    );
    kani::cover!(
        base.is_some() && reading.is_some() && expected_before > 0 && expected_after > 0,
        "jlreq-law-branch:outward-on-both-sides"
    );
    kani::cover!(
        base.is_some() && reading.is_some() && before == 0 && after == 0,
        "jlreq-law-branch:zero-policy-allowance"
    );
    kani::cover!(
        base.is_some()
            && reading.is_some()
            && i128::from(base_start) - i128::from(reading_start) > i128::from(i64::MAX),
        "jlreq-law-branch:overhang-wide-subtraction-clamps"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ruby_trace_limit_preserves_one_bounded_truncation_witness() {
    let max_events = kani::any::<usize>();
    let widened = (u128::try_from(max_events), u128::try_from(usize::MAX));
    kani::assert(
        widened.0.is_ok() && widened.1.is_ok(),
        "jlreq-law-assertion:native-trace-limit-fits-the-wide-oracle",
    );
    let (Ok(requested), Ok(maximum)) = widened else {
        return;
    };
    let actual = super::ruby_trace_event_limit(max_events);
    let exact = requested + 1;
    kani::assert(
        u128::try_from(actual) == Ok(exact.min(maximum)),
        "jlreq-law-assertion:ruby-trace-retains-the-extra-truncation-witness",
    );
    kani::cover!(max_events == 0, "jlreq-law-branch:trace-zero-budget");
    kani::cover!(
        max_events > 0 && max_events < usize::MAX,
        "jlreq-law-branch:trace-positive-budget"
    );
    kani::cover!(
        max_events.checked_add(1) == Some(usize::MAX),
        "jlreq-law-branch:trace-final-fitting-witness"
    );
    kani::cover!(
        max_events == usize::MAX,
        "jlreq-law-branch:trace-saturated-maximum"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn source_join_placement(
    origin: crate::PlacementOrigin,
    size: crate::Size,
) -> crate::ClusterPlacement {
    crate::ClusterPlacement {
        origin,
        range: 0..0,
        inline: crate::InlineOffset::zero(),
        block: crate::BlockOffset::zero(),
        advance: crate::InlineExtent::zero(),
        size,
        frame: crate::Frame::Proportional,
        writing_mode: crate::WritingMode::HorizontalTb,
        transform: crate::CoordinateTransform::Identity,
    }
}

fn source_join_origin(identity: usize, cluster: bool) -> crate::PlacementOrigin {
    if cluster {
        crate::PlacementOrigin::Cluster(identity)
    } else {
        crate::PlacementOrigin::Construct(identity)
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn source_inline_joins_exact_first_cluster_site_and_refuses_cardinality_mismatch() {
    use crate::axis::WideOffset;
    use alloc::vec;

    const FIXTURE_EM: i32 = 1;
    let size = crate::Size::square(FIXTURE_EM);
    kani::assert(
        size.is_ok(),
        "jlreq-law-assertion:source-site-fixture-size-is-valid",
    );
    let Ok(size) = size else { return };
    let first_identity = kani::any::<usize>();
    let second_identity = kani::any::<usize>();
    let query = kani::any::<usize>();
    let first_cluster = kani::any::<bool>();
    let second_cluster = kani::any::<bool>();
    let first = WideOffset::from_wide(kani::any::<i64>());
    let second = WideOffset::from_wide(kani::any::<i64>());
    let first_origin = source_join_origin(first_identity, first_cluster);
    let second_origin = source_join_origin(second_identity, second_cluster);
    let mut body = super::PlacedBody {
        clusters: vec![
            source_join_placement(first_origin, size),
            source_join_placement(second_origin, size),
        ],
        exact_inline: vec![first, second],
    };
    let first_matches = first_cluster && first_identity == query;
    let second_matches = second_cluster && second_identity == query;
    let expected = if first_matches {
        Some(first)
    } else if second_matches {
        Some(second)
    } else {
        None
    };
    let actual = body.source_inline(query);
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:source-site-joins-first-exact-cluster-identity",
    );
    let duplicate = first_matches && second_matches && first != second;
    let construct_skipped = !first_cluster && first_identity == query && second_matches;
    let positive = first_matches && first > WideOffset::from_wide(i64::from(i32::MAX));
    let negative =
        second_matches && !first_matches && second < WideOffset::from_wide(i64::from(i32::MIN));
    kani::cover!(duplicate, "jlreq-law-branch:first-duplicate-site");
    kani::cover!(construct_skipped, "jlreq-law-branch:skip-construct-origin");
    kani::cover!(
        !first_matches && !second_matches,
        "jlreq-law-branch:missing-source-site"
    );
    kani::cover!(positive, "jlreq-law-branch:wide-positive-site");
    kani::cover!(negative, "jlreq-law-branch:wide-negative-site");
    body.exact_inline = vec![first];
    kani::assert(
        body.source_inline(query).is_none(),
        "jlreq-law-assertion:source-site-refuses-missing-exact-coordinate",
    );
    body.exact_inline = vec![first, second, first];
    kani::assert(
        body.source_inline(query).is_none(),
        "jlreq-law-assertion:source-site-refuses-extra-exact-coordinate",
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn wide_tab_pressure_preserves_ordered_distance_and_zero_charge() {
    use crate::axis::{WideExtent, WideOffset};

    let cursor = kani::any::<i64>();
    let target = kani::any::<i64>();
    let reservation = kani::any::<i32>();
    let charge = kani::any::<i64>();
    let actual = super::resolved_tab_advance_with_pressure(
        WideOffset::from_wide(cursor),
        WideOffset::from_wide(target),
        crate::InlineExtent::from_units(reservation),
        WideExtent::from_wide(charge),
    );
    let charged = i128::from(cursor) + i128::from(charge);
    let bounded_cursor = charged.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let reserved = i128::from(target) - i128::from(reservation);
    let bounded_target = reserved.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let difference = bounded_target - bounded_cursor;
    let bounded_difference = difference.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let gap = bounded_difference.max(0).min(i128::from(i32::MAX));
    let expected =
        (gap + i128::from(reservation)).clamp(i128::from(i32::MIN), i128::from(i32::MAX));
    kani::assert(
        i128::from(actual.units()) == expected,
        "jlreq-law-assertion:wide-tab-absorbs-charge-before-ordered-distance-clamps",
    );
    if charge == 0 {
        kani::assert(
            actual
                == super::resolved_tab_advance(
                    WideOffset::from_wide(cursor),
                    WideOffset::from_wide(target),
                    crate::InlineExtent::from_units(reservation),
                ),
            "jlreq-law-assertion:zero-wide-charge-preserves-legacy-tab-distance",
        );
    }
    kani::assert(
        reservation < 0 || actual >= crate::InlineExtent::from_units(reservation),
        "jlreq-law-assertion:wide-tab-retains-the-ordinary-reservation",
    );
    kani::cover!(charge == 0, "jlreq-law-branch:zero-wide-tab-charge");
    kani::cover!(
        charge > i64::from(i32::MAX),
        "jlreq-law-branch:tab-charge-exceeds-narrow-domain"
    );
    kani::cover!(
        charged > i128::from(i64::MAX),
        "jlreq-law-branch:charged-cursor-clamps-at-maximum"
    );
    kani::cover!(
        charged < i128::from(i64::MIN),
        "jlreq-law-branch:charged-cursor-clamps-at-minimum"
    );
    kani::cover!(
        charge > 0 && difference <= 0,
        "jlreq-law-branch:wide-pressure-exhausts-tab-gap"
    );
    kani::cover!(
        charge > 0 && difference > 0 && gap < i128::from(i32::MAX),
        "jlreq-law-branch:tab-gap-absorbs-wide-pressure"
    );
    kani::cover!(charge < 0, "jlreq-law-branch:scalar-negative-charge-domain");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn resolved_tab_distance_preserves_ordered_clamps_and_reservation() {
    let cursor = kani::any::<i64>();
    let target = kani::any::<i64>();
    let reservation = kani::any::<i32>();
    let actual = super::resolved_tab_advance(
        crate::axis::WideOffset::from_wide(cursor),
        crate::axis::WideOffset::from_wide(target),
        crate::InlineExtent::from_units(reservation),
    );
    let reserved = i128::from(target) - i128::from(reservation);
    let bounded_target = reserved.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let difference = bounded_target - i128::from(cursor);
    let bounded_difference = difference.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let nonnegative = bounded_difference.max(0);
    let narrowed = nonnegative.clamp(i128::from(i32::MIN), i128::from(i32::MAX));
    let sum = narrowed + i128::from(reservation);
    let expected = sum.clamp(i128::from(i32::MIN), i128::from(i32::MAX));
    kani::assert(
        i128::from(actual.units()) == expected,
        "jlreq-law-assertion:tab-distance-preserves-every-ordered-clamp",
    );
    kani::assert(
        reservation < 0 || actual >= crate::InlineExtent::from_units(reservation),
        "jlreq-law-assertion:tab-distance-retains-nonnegative-reservation",
    );
    kani::cover!(
        bounded_difference <= 0 && reservation > 0,
        "jlreq-law-branch:clamped-tab-gap-preserves-room"
    );
    kani::cover!(
        bounded_difference > 0 && sum < i128::from(i32::MAX),
        "jlreq-law-branch:positive-tab-distance"
    );
    kani::cover!(
        reserved < i128::from(i64::MIN),
        "jlreq-law-branch:reserved-target-underflows-wide-domain"
    );
    kani::cover!(
        reserved > i128::from(i64::MAX),
        "jlreq-law-branch:reserved-target-overflows-wide-domain"
    );
    kani::cover!(
        difference > i128::from(i64::MAX),
        "jlreq-law-branch:tab-difference-overflows-wide-domain"
    );
    kani::cover!(
        difference < i128::from(i64::MIN),
        "jlreq-law-branch:tab-difference-underflows-wide-domain"
    );
    kani::cover!(
        nonnegative > i128::from(i32::MAX),
        "jlreq-law-branch:tab-distance-narrows-at-native-maximum"
    );
    kani::cover!(
        sum > i128::from(i32::MAX),
        "jlreq-law-branch:reservation-addition-clamps-at-native-maximum"
    );
    kani::cover!(
        reservation < 0 && actual < crate::InlineExtent::zero(),
        "jlreq-law-branch:negative-reservation-retains-legacy-result"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn shaped_annotation_orientation_covers_every_mode_and_metrics_frame() {
    use crate::layout::CoordinateTransform;
    use crate::model::{Frame, WritingMode};
    let mode = if kani::any::<bool>() {
        WritingMode::HorizontalTb
    } else {
        WritingMode::VerticalRl
    };
    let frame = if kani::any::<bool>() {
        Frame::FullEm
    } else if kani::any::<bool>() {
        Frame::HalfEm
    } else {
        Frame::Proportional
    };
    let transform = annotation_transform(mode, frame);
    kani::assert(
        (transform == CoordinateTransform::RotateClockwise)
            == (mode == WritingMode::VerticalRl && frame == Frame::Proportional),
        "jlreq-law-assertion:only-vertical-proportional-shaped-annotations-rotate",
    );
    kani::assert(
        transform == CoordinateTransform::Identity
            || transform == CoordinateTransform::RotateClockwise,
        "jlreq-law-assertion:shaped-annotations-never-inherit-tate-chu-yoko",
    );
    kani::cover!(
        mode == WritingMode::HorizontalTb && frame == Frame::FullEm,
        "jlreq-law-branch:horizontal-full-em-annotation"
    );
    kani::cover!(
        mode == WritingMode::HorizontalTb && frame == Frame::HalfEm,
        "jlreq-law-branch:horizontal-half-em-annotation"
    );
    kani::cover!(
        mode == WritingMode::HorizontalTb && frame == Frame::Proportional,
        "jlreq-law-branch:horizontal-proportional-annotation"
    );
    kani::cover!(
        mode == WritingMode::VerticalRl && frame == Frame::FullEm,
        "jlreq-law-branch:vertical-full-em-annotation"
    );
    kani::cover!(
        mode == WritingMode::VerticalRl && frame == Frame::HalfEm,
        "jlreq-law-branch:vertical-half-em-annotation"
    );
    kani::cover!(
        mode == WritingMode::VerticalRl && frame == Frame::Proportional,
        "jlreq-law-branch:vertical-proportional-annotation"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn shares(total: i64, weights: [i32; 3], remainder: Remainder) -> [i32; 3] {
    match proportional_shares(total, &weights, remainder).as_slice() {
        [first, second, third] => [*first, *second, *third],
        _ => [i32::MIN; 3],
    }
}

fn near_exact(total: i64, weights: [i32; 3], assigned: [i32; 3]) -> bool {
    let weight_sum: i64 = weights
        .iter()
        .map(|weight| i64::from((*weight).max(0_i32)))
        .sum();
    if weight_sum == 0_i64 {
        return assigned.iter().all(|share| *share == 0_i32);
    }
    assigned.iter().zip(weights).all(|(share, weight)| {
        if weight <= 0_i32 {
            *share == 0_i32
        } else {
            let floor = total * i64::from(weight) / weight_sum;
            i64::from(*share) == floor || i64::from(*share) == floor + 1_i64
        }
    })
}

#[kani::proof]
#[kani::unwind(6)]
fn proportional_shares_preserve_total_quota_and_direction() {
    let total = kani::any::<u8>() & 31_u8;
    let first_positive = kani::any::<bool>();
    let second = kani::any::<u8>() & 7_u8;
    let third = kani::any::<u8>() & 7_u8;
    let trailing = kani::any::<bool>();
    let total = i64::from(total);
    let weights = [
        if first_positive { 1_i32 } else { -1_i32 },
        i32::from(second),
        i32::from(third),
    ];
    let remainder = if trailing {
        Remainder::Trailing
    } else {
        Remainder::Leading
    };
    let assigned = shares(total, weights, remainder);
    let weight_sum: i64 = weights
        .iter()
        .map(|weight| i64::from((*weight).max(0_i32)))
        .sum();
    let assigned_sum: i64 = assigned.iter().map(|share| i64::from(*share)).sum();
    // The weight domain includes the uniform triple for every total and both directions.
    let uniform = matches!(weights, [1, 1, 1]);
    let base = total / 3_i64;
    let left = total % 3_i64;
    let expected = if trailing {
        [
            base,
            base + i64::from(left > 1_i64),
            base + i64::from(left > 0_i64),
        ]
    } else {
        [
            base + i64::from(left > 0_i64),
            base + i64::from(left > 1_i64),
            base,
        ]
    };

    kani::assert(
        (weight_sum == 0_i64 && assigned_sum == 0_i64)
            || (weight_sum > 0_i64 && assigned_sum == total),
        "jlreq-law-assertion:proportional-shares-preserve-the-eligible-total",
    );
    kani::assert(
        near_exact(total, weights, assigned),
        "jlreq-law-assertion:proportional-shares-stay-within-one-of-exact",
    );
    kani::assert(
        !uniform
            || (i64::from(assigned[0]) == expected[0]
                && i64::from(assigned[1]) == expected[1]
                && i64::from(assigned[2]) == expected[2]),
        "jlreq-law-assertion:proportional-remainder-follows-the-chosen-direction",
    );
    // After scaling by the sum of weights, a positive difference means rounding up.
    let error =
        |weight: i32, share: i32| i64::from(share) * weight_sum - i64::from(weight.max(0)) * total;
    let first = error(weights[0], assigned[0]);
    let middle = error(weights[1], assigned[1]);
    let last = error(weights[2], assigned[2]);
    let (early, late) = if trailing {
        (last, first)
    } else {
        (first, last)
    };
    kani::assert(
        (early >= 0 || (middle <= 0 && late <= 0))
            && (middle >= 0 || late <= 0)
            && (weight_sum == 0
                || [first, middle, last]
                    .iter()
                    .all(|delta| delta.abs() < weight_sum)),
        "jlreq-law-assertion:fractional-sites-round-up-in-remainder-order",
    );
    kani::cover!(
        matches!(weights, [1, 1, 2]) && total == 2 && !trailing && first > 0 && middle < 0,
        "jlreq-law-branch:unequal-weights-leading"
    );
    kani::cover!(
        matches!(weights, [1, 1, 2]) && total == 2 && trailing && first < 0 && middle > 0,
        "jlreq-law-branch:unequal-weights-trailing"
    );
    kani::cover!(weight_sum == 0_i64, "jlreq-law-branch:no-positive-weight");
    kani::cover!(
        weights.iter().any(|weight| *weight <= 0_i32),
        "jlreq-law-branch:ignored-weight"
    );
    kani::cover!(
        uniform && left == 0_i64,
        "jlreq-law-branch:proportional-division-is-exact"
    );
    kani::cover!(
        uniform && left != 0_i64,
        "jlreq-law-branch:proportional-remainder"
    );
    kani::cover!(
        uniform && trailing && left != 0_i64,
        "jlreq-law-branch:proportional-trailing"
    );
    kani::cover!(
        uniform && !trailing && left != 0_i64,
        "jlreq-law-branch:proportional-leading"
    );
    kani::cover!(true, "jlreq-law-reached");
}

const HALF_DENOMINATOR: i128 = 2;

#[kani::proof]
fn field_anchor_offset_preserves_every_alignment_and_signed_native_extent() {
    use crate::axis::{Inline, WideExtent};
    use crate::paragraph::TabAlignment;

    let source_extent = kani::any::<i64>();
    let extent = WideExtent::<Inline>::from_wide(source_extent);
    let alignment = if kani::any::<bool>() {
        TabAlignment::Start
    } else if kani::any::<bool>() {
        TabAlignment::End
    } else if kani::any::<bool>() {
        TabAlignment::Center
    } else {
        TabAlignment::Character(kani::any::<char>())
    };
    let actual = super::field_anchor_offset(alignment, extent);
    let expected = match alignment {
        TabAlignment::Start => 0,
        TabAlignment::Center => i128::from(source_extent) / HALF_DENOMINATOR,
        TabAlignment::End | TabAlignment::Character(_) => i128::from(source_extent),
    };
    kani::assert(
        i64::try_from(expected).map(WideExtent::from_wide) == Ok(actual),
        "jlreq-law-assertion:field-anchor-offset-matches-every-alignment-and-native-extent",
    );
    kani::assert(
        !matches!(alignment, TabAlignment::End | TabAlignment::Character(_)) || actual == extent,
        "jlreq-law-assertion:end-and-character-offsets-retain-the-complete-signed-field-extent",
    );
    kani::assert(
        alignment != TabAlignment::Start || actual == WideExtent::zero(),
        "jlreq-law-assertion:start-anchor-never-charges-a-field-extent",
    );
    kani::cover!(
        alignment == TabAlignment::Start && source_extent != 0,
        "jlreq-law-branch:start-anchor-ignores-nonzero-field-extent"
    );
    kani::cover!(
        alignment == TabAlignment::End && source_extent < 0,
        "jlreq-law-branch:end-anchor-retains-negative-field-extent"
    );
    kani::cover!(
        matches!(alignment, TabAlignment::Character(_)) && source_extent > 0,
        "jlreq-law-branch:character-anchor-retains-positive-field-extent"
    );
    kani::cover!(
        alignment == TabAlignment::Character(char::MAX),
        "jlreq-law-branch:field-offset-accepts-maximum-unicode-marker"
    );
    kani::cover!(
        alignment == TabAlignment::Character('\0'),
        "jlreq-law-branch:field-offset-accepts-minimum-unicode-marker"
    );
    kani::cover!(
        alignment == TabAlignment::Center
            && source_extent > 0
            && i128::from(source_extent) % HALF_DENOMINATOR != 0,
        "jlreq-law-branch:center-anchor-truncates-positive-odd-extent"
    );
    kani::cover!(
        alignment == TabAlignment::Center
            && source_extent < 0
            && i128::from(source_extent) % HALF_DENOMINATOR != 0,
        "jlreq-law-branch:center-anchor-truncates-negative-odd-extent-toward-zero"
    );
    kani::cover!(
        alignment == TabAlignment::Center
            && source_extent != 0
            && i128::from(source_extent) % HALF_DENOMINATOR == 0,
        "jlreq-law-branch:center-anchor-retains-exact-even-halves"
    );
    kani::cover!(
        source_extent == 0,
        "jlreq-law-branch:zero-field-anchor-extent"
    );
    kani::cover!(
        alignment == TabAlignment::Center && source_extent == i64::MIN,
        "jlreq-law-branch:center-anchor-halves-minimum-native-extent"
    );
    kani::cover!(
        alignment == TabAlignment::Center && source_extent == i64::MAX,
        "jlreq-law-branch:center-anchor-halves-maximum-native-extent"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn line_unit_advance_preserves_all_ordered_native_clamps_and_wide_tails() {
    use crate::axis::{Inline, WideExtent, WideOffset};

    let cursor = kani::any::<i64>();
    let advance = kani::any::<i32>();
    let charge = kani::any::<i64>();
    let tail = kani::any::<i64>();
    let origin = WideOffset::<Inline>::from_wide(cursor);
    let extent = WideExtent::from_wide(i64::from(advance)).narrow();
    let actual = super::advance_line_unit(
        origin,
        extent,
        WideExtent::from_wide(charge),
        WideExtent::from_wide(tail),
    );
    let after_body = (i128::from(cursor) + i128::from(advance))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let after_charge =
        (after_body + i128::from(charge)).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let expected =
        (after_charge + i128::from(tail)).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    kani::assert(
        i64::try_from(expected).map(WideOffset::from_wide) == Ok(actual),
        "jlreq-law-assertion:line-unit-advance-preserves-every-ordered-native-clamp",
    );
    kani::assert(
        charge != 0 || tail != 0 || actual == origin.advanced_by(WideExtent::from_extent(extent)),
        "jlreq-law-assertion:zero-charge-and-tail-preserve-the-actual-body-advance",
    );
    kani::assert(
        advance != 0 || charge != 0 || tail != 0 || actual == origin,
        "jlreq-law-assertion:zero-unit-increments-preserve-the-native-origin",
    );
    kani::cover!(
        advance == 0 && charge == 0 && tail == 0,
        "jlreq-law-branch:zero-body-charge-and-tail"
    );
    kani::cover!(advance < 0, "jlreq-law-branch:signed-negative-body-advance");
    kani::cover!(charge < 0, "jlreq-law-branch:signed-negative-unit-charge");
    kani::cover!(tail < 0, "jlreq-law-branch:signed-negative-wide-unit-tail");
    kani::cover!(
        i128::from(cursor) + i128::from(advance) > i128::from(i64::MAX),
        "jlreq-law-branch:unit-body-step-clamps-at-native-maximum"
    );
    kani::cover!(
        i128::from(cursor) + i128::from(advance) < i128::from(i64::MIN),
        "jlreq-law-branch:unit-body-step-clamps-at-native-minimum"
    );
    kani::cover!(
        after_body + i128::from(charge) > i128::from(i64::MAX),
        "jlreq-law-branch:unit-charge-step-clamps-at-native-maximum"
    );
    kani::cover!(
        after_body + i128::from(charge) < i128::from(i64::MIN),
        "jlreq-law-branch:unit-charge-step-clamps-at-native-minimum"
    );
    kani::cover!(
        after_charge + i128::from(tail) > i128::from(i64::MAX),
        "jlreq-law-branch:wide-unit-tail-step-clamps-at-native-maximum"
    );
    kani::cover!(
        after_charge + i128::from(tail) < i128::from(i64::MIN),
        "jlreq-law-branch:wide-unit-tail-step-clamps-at-native-minimum"
    );
    kani::cover!(
        i128::from(cursor) + i128::from(advance) > i128::from(i64::MAX) && charge < 0,
        "jlreq-law-branch:negative-charge-after-body-saturation-observes-operation-order"
    );
    kani::cover!(
        after_body + i128::from(charge) < i128::from(i64::MIN) && tail > 0,
        "jlreq-law-branch:positive-tail-after-charge-saturation-observes-operation-order"
    );
    kani::cover!(
        tail > i64::from(i32::MAX) && after_charge == 0,
        "jlreq-law-branch:unit-tail-exceeds-narrow-positive-domain"
    );
    kani::cover!(
        tail < i64::from(i32::MIN) && after_charge == 0,
        "jlreq-law-branch:unit-tail-exceeds-narrow-negative-domain"
    );
    kani::cover!(
        tail == i64::MAX && after_charge == 0,
        "jlreq-law-branch:maximum-wide-unit-tail-is-retained"
    );
    kani::cover!(
        tail == i64::MIN && after_charge == 0,
        "jlreq-law-branch:minimum-wide-unit-tail-is-retained"
    );
    kani::cover!(
        advance == i32::MAX,
        "jlreq-law-branch:maximum-signed-native-body-advance"
    );
    kani::cover!(
        advance == i32::MIN,
        "jlreq-law-branch:minimum-signed-native-body-advance"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn field_content_extent_preserves_every_ordered_native_subtraction() {
    use crate::axis::{Inline, WideExtent, WideOffset};

    let cursor = kani::any::<i64>();
    let origin = kani::any::<i64>();
    let reservation = kani::any::<i32>();
    let meaning = kani::any::<i64>();
    let actual = super::field_content_extent(
        WideOffset::<Inline>::from_wide(cursor),
        WideOffset::from_wide(origin),
        WideExtent::from_wide(i64::from(reservation)).narrow(),
        WideExtent::from_wide(meaning),
    );
    let ordinary_subtraction = i128::from(cursor) - i128::from(reservation);
    let after_ordinary = ordinary_subtraction.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let wide_subtraction = after_ordinary - i128::from(meaning);
    let after_wide = wide_subtraction.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let difference = after_wide - i128::from(origin);
    let expected = difference.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    kani::assert(
        i64::try_from(expected).map(WideExtent::from_wide) == Ok(actual),
        "jlreq-law-assertion:field-content-extent-preserves-ordinary-wide-and-origin-clamps-in-order",
    );
    kani::assert(
        reservation != 0
            || meaning != 0
            || actual == WideOffset::from_wide(origin).extent_to(WideOffset::from_wide(cursor)),
        "jlreq-law-assertion:zero-reservations-retain-the-complete-native-field-distance",
    );
    kani::assert(
        cursor != origin || reservation != 0 || meaning != 0 || actual == WideExtent::zero(),
        "jlreq-law-assertion:unreserved-field-at-its-origin-has-zero-content-extent",
    );
    let swapped_first = (i128::from(cursor) - i128::from(meaning))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let swapped_second =
        (swapped_first - i128::from(reservation)).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let swapped_extent =
        (swapped_second - i128::from(origin)).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    kani::cover!(
        cursor == 0 && origin == 0 && reservation == 0 && meaning == 0,
        "jlreq-law-branch:zero-field-content-geometry"
    );
    kani::cover!(
        cursor == i64::MIN && origin == i64::MAX,
        "jlreq-law-branch:minimum-field-cursor-and-maximum-origin"
    );
    kani::cover!(
        cursor == i64::MAX && origin == i64::MIN,
        "jlreq-law-branch:maximum-field-cursor-and-minimum-origin"
    );
    kani::cover!(
        ordinary_subtraction < i128::from(i64::MIN),
        "jlreq-law-branch:ordinary-field-reservation-subtraction-clamps-at-native-minimum"
    );
    kani::cover!(
        ordinary_subtraction > i128::from(i64::MAX),
        "jlreq-law-branch:ordinary-field-reservation-subtraction-clamps-at-native-maximum"
    );
    kani::cover!(
        wide_subtraction < i128::from(i64::MIN),
        "jlreq-law-branch:wide-field-meaning-subtraction-clamps-at-native-minimum"
    );
    kani::cover!(
        wide_subtraction > i128::from(i64::MAX),
        "jlreq-law-branch:wide-field-meaning-subtraction-clamps-at-native-maximum"
    );
    kani::cover!(
        difference < i128::from(i64::MIN),
        "jlreq-law-branch:field-distance-from-origin-clamps-at-native-minimum"
    );
    kani::cover!(
        difference > i128::from(i64::MAX),
        "jlreq-law-branch:field-distance-from-origin-clamps-at-native-maximum"
    );
    kani::cover!(
        meaning > i64::from(i32::MAX),
        "jlreq-law-branch:positive-field-meaning-exceeds-narrow-domain"
    );
    kani::cover!(
        meaning < i64::from(i32::MIN),
        "jlreq-law-branch:negative-field-meaning-exceeds-narrow-domain"
    );
    kani::cover!(
        meaning == i64::MIN,
        "jlreq-law-branch:minimum-native-field-meaning"
    );
    kani::cover!(
        meaning == i64::MAX,
        "jlreq-law-branch:maximum-native-field-meaning"
    );
    kani::cover!(
        reservation == i32::MIN,
        "jlreq-law-branch:minimum-native-ordinary-field-reservation"
    );
    kani::cover!(
        reservation == i32::MAX,
        "jlreq-law-branch:maximum-native-ordinary-field-reservation"
    );
    kani::cover!(
        reservation > 0 && meaning < 0 && expected != swapped_extent,
        "jlreq-law-branch:negative-wide-meaning-after-positive-reservation-observes-subtraction-order"
    );
    kani::cover!(
        reservation < 0 && meaning > 0 && expected != swapped_extent,
        "jlreq-law-branch:positive-wide-meaning-after-negative-reservation-observes-subtraction-order"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
#[kani::unwind(5)]
fn three_native_tab_stops_preserve_selection_under_every_legal_prefix_advance() {
    use crate::axis::{Inline, WideExtent, WideOffset};
    use crate::paragraph::{TabAlignment, TabStop};

    let first_position = kani::any::<i32>();
    let middle_position = kani::any::<i32>();
    let last_position = kani::any::<i32>();
    kani::assume(first_position > 0 && middle_position > 0 && last_position > 0);
    let first = TabStop::new(
        WideExtent::<Inline>::from_wide(i64::from(first_position)).narrow(),
        TabAlignment::Start,
    );
    let middle = TabStop::new(
        WideExtent::<Inline>::from_wide(i64::from(middle_position)).narrow(),
        TabAlignment::Center,
    );
    let last = TabStop::new(
        WideExtent::<Inline>::from_wide(i64::from(last_position)).narrow(),
        TabAlignment::End,
    );
    kani::assert(
        first.is_ok() && middle.is_ok() && last.is_ok(),
        "jlreq-law-assertion:three-symbolic-positive-native-positions-construct-actual-tab-stops",
    );
    let (Ok(first), Ok(middle), Ok(last)) = (first, middle, last) else {
        return;
    };
    let stops = [first, middle, last];
    let next_stop = kani::any::<usize>();
    let cursor_amount = kani::any::<i64>();
    let amount = kani::any::<i64>();
    kani::assume(amount >= 0);
    let cursor = WideOffset::from_wide(cursor_amount);
    let selected = super::select_tab_stop(&stops, next_stop, cursor);
    if let Some((_, stop)) = selected {
        let margin = i128::from(stop.position_units()) - i128::from(cursor_amount) - 1;
        kani::assume(i128::from(amount) <= margin);
    }
    let moved = cursor.advanced_by(WideExtent::from_wide(amount));
    let after = super::select_tab_stop(&stops, next_stop, moved);
    kani::assert(
        moved >= cursor,
        "jlreq-law-assertion:nonnegative-full-wide-prefix-advance-never-moves-the-selector-backwards",
    );
    kani::assert(
        after == selected,
        "jlreq-law-assertion:actual-three-stop-selector-preserves-both-index-and-stop-identity-within-the-strict-margin",
    );
    kani::assert(
        selected.is_some() || after.is_none(),
        "jlreq-law-assertion:an-exhausted-three-stop-selector-remains-exhausted-after-forward-saturation",
    );
    kani::cover!(
        selected.is_none(),
        "jlreq-law-branch:three-stop-selector-has-no-remaining-stop"
    );
    kani::cover!(
        matches!(selected, Some((0, _))),
        "jlreq-law-branch:three-stop-selector-preserves-the-first-stop"
    );
    kani::cover!(
        matches!(selected, Some((1, _))),
        "jlreq-law-branch:three-stop-selector-preserves-the-middle-stop"
    );
    kani::cover!(
        matches!(selected, Some((2, _))),
        "jlreq-law-branch:three-stop-selector-preserves-the-last-stop"
    );
    kani::cover!(
        next_stop == usize::MAX,
        "jlreq-law-branch:three-stop-selector-retains-the-full-native-next-index-domain"
    );
    kani::cover!(
        amount == 0,
        "jlreq-law-branch:zero-prefix-retains-the-actual-three-stop-selection"
    );
    kani::cover!(
        selected.is_some_and(|(_, stop)| i128::from(amount)
            == i128::from(stop.position_units()) - i128::from(cursor_amount) - 1),
        "jlreq-law-branch:maximum-legal-prefix-reaches-exactly-one-unit-before-the-selected-stop"
    );
    kani::cover!(
        cursor_amount == i64::MIN && selected.is_some() && amount == i64::MAX,
        "jlreq-law-branch:three-stop-selector-covers-full-wide-negative-cursor-cancellation"
    );
    kani::cover!(
        cursor_amount == i64::MAX && amount == i64::MAX,
        "jlreq-law-branch:exhausted-three-stop-selection-survives-positive-wide-saturation"
    );
    kani::cover!(true, "jlreq-law-reached");
}
