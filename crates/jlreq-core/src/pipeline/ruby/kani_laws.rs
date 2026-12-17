// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::pipeline::distribution::{RemainderCandidate, RemainderRule};

use super::{
    PhoneticJukugoRun, RubySpacingContext, RubySpacingSlots, SourceBoundaries,
    phonetic_expansion_weight, ruby_internal_weight, ruby_source_range_is_valid,
    ruby_spacing_slots_by,
};

const NEIGHBOR_HALF_DIVISOR: i32 = 2;
const PHONETIC_TWO_RUN_COUNT: usize = 2;

struct PhoneticOracleRun {
    start: i128,
    end: i128,
    reading_units: i128,
    minimum: i128,
    maximum_end: i128,
}

struct PhoneticOracleSpace {
    failed_run: usize,
    lower_run: usize,
    upper_run: usize,
    lower: i128,
    upper: i128,
    cause: super::PhoneticRefusalCause,
}

enum PhoneticTwoOracle {
    Invalid,
    Ready([i128; PHONETIC_TWO_RUN_COUNT]),
    NeedsSpace(PhoneticOracleSpace),
}

fn phonetic_native(value: i128) -> i128 {
    value.clamp(i128::from(i64::MIN), i128::from(i64::MAX))
}

fn phonetic_site(value: crate::axis::WideOffset<crate::axis::Inline>) -> i128 {
    i128::from(crate::axis::WideOffset::zero().extent_to(value).units())
}

fn phonetic_oracle_run(
    run: &super::PhoneticActualRun,
    limit: &super::PhoneticReadingLimits,
) -> PhoneticOracleRun {
    PhoneticOracleRun {
        start: phonetic_site(run.body.start),
        end: phonetic_site(run.body.end),
        reading_units: i128::from(run.reading_width.units()),
        minimum: phonetic_site(limit.minimum),
        maximum_end: phonetic_site(limit.maximum_end),
    }
}

fn phonetic_oracle_space(
    indices: (usize, usize, usize),
    lower: i128,
    upper: i128,
    cause: super::PhoneticRefusalCause,
) -> PhoneticTwoOracle {
    PhoneticTwoOracle::NeedsSpace(PhoneticOracleSpace {
        failed_run: indices.0,
        lower_run: indices.1,
        upper_run: indices.2,
        lower,
        upper,
        cause,
    })
}

fn phonetic_two_run_oracle(input: &super::PhoneticPlacementInput<'_>) -> PhoneticTwoOracle {
    use super::PhoneticRefusalCause as Cause;
    let [first, second] = input.runs else {
        return PhoneticTwoOracle::Invalid;
    };
    let [first_limit, second_limit] = input.limits else {
        return PhoneticTwoOracle::Invalid;
    };
    let first = phonetic_oracle_run(first, first_limit);
    let second = phonetic_oracle_run(second, second_limit);
    if first.reading_units < 0
        || second.reading_units < 0
        || first.start > first.end
        || second.start > second.end
    {
        return PhoneticTwoOracle::Invalid;
    }
    let first_upper = phonetic_native(first.maximum_end - first.reading_units);
    let second_upper = phonetic_native(second.maximum_end - second.reading_units);
    let propagated = phonetic_native(second_upper - first.reading_units);
    let latest = first_upper.min(propagated);
    let upper_run = if propagated < first_upper { 1 } else { 0 };
    if latest < first.minimum {
        return phonetic_oracle_space((0, 0, upper_run), first.minimum, latest, Cause::RunMinimum);
    }
    if second_upper < second.minimum {
        return phonetic_oracle_space((1, 1, 1), second.minimum, second_upper, Cause::RunMinimum);
    }
    let first_start = first.start.max(first.minimum).min(latest);
    let first_end = phonetic_native(first_start + first.reading_units);
    if first_end > first.maximum_end {
        return phonetic_oracle_space((0, 0, 0), first_end, first.maximum_end, Cause::ReadingEnd);
    }
    let minimum = first_end.max(second.minimum);
    let second_start = second.start.max(minimum).min(second_upper);
    if second_start < minimum {
        let (lower_run, cause) = if first_end > second.minimum {
            (0, Cause::PreviousReadingEnd)
        } else {
            (1, Cause::RunMinimum)
        };
        return phonetic_oracle_space((1, lower_run, 1), minimum, second_upper, cause);
    }
    let second_end = phonetic_native(second_start + second.reading_units);
    if second_end > second.maximum_end {
        return phonetic_oracle_space((1, 1, 1), second_end, second.maximum_end, Cause::ReadingEnd);
    }
    PhoneticTwoOracle::Ready([first_start, second_start])
}

fn phonetic_outcome_matches_oracle(
    actual: &Result<super::PhoneticPlacement, crate::ComposeError>,
    oracle: &PhoneticTwoOracle,
) -> bool {
    match (actual, oracle) {
        (
            Err(crate::ComposeError::Invariant(crate::InvariantId::ClusterSourceInvalid)),
            PhoneticTwoOracle::Invalid,
        ) => true,
        (Ok(super::PhoneticPlacement::Ready(starts)), PhoneticTwoOracle::Ready(expected)) => {
            let [first, second] = starts.as_slice() else {
                return false;
            };
            let [first_expected, second_expected] = expected;
            phonetic_site(*first) == *first_expected && phonetic_site(*second) == *second_expected
        },
        (
            Ok(super::PhoneticPlacement::NeedsSpace(space)),
            PhoneticTwoOracle::NeedsSpace(expected),
        ) => {
            space.failed_run == expected.failed_run
                && space.lower_run == expected.lower_run
                && space.upper_run == expected.upper_run
                && space.cause == expected.cause
                && space.boundaries == (expected.lower_run..expected.upper_run + 1)
                && phonetic_site(space.lower) == expected.lower
                && phonetic_site(space.upper) == expected.upper
                && i128::from(space.deficit.units())
                    == (expected.lower - expected.upper).clamp(0, i128::from(i64::MAX))
        },
        _ => false,
    }
}

fn arbitrary_phonetic_run(source: core::ops::Range<usize>) -> super::PhoneticActualRun {
    super::PhoneticActualRun {
        source,
        body: super::RubyBodyInterval {
            start: crate::axis::WideOffset::from_wide(kani::any::<i64>()),
            end: crate::axis::WideOffset::from_wide(kani::any::<i64>()),
        },
        reading_width: crate::axis::WideExtent::from_wide(kani::any::<i64>()),
    }
}

fn arbitrary_phonetic_limits() -> super::PhoneticReadingLimits {
    super::PhoneticReadingLimits {
        minimum: crate::axis::WideOffset::from_wide(kani::any::<i64>()),
        maximum_end: crate::axis::WideOffset::from_wide(kani::any::<i64>()),
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn actual_phonetic_positions_preserve_supplied_geometry_and_refusal_witnesses() {
    use super::{PhoneticPlacement as Placement, PhoneticRefusalCause as Cause};
    let runs = [
        arbitrary_phonetic_run(0..1),
        arbitrary_phonetic_run(1..PHONETIC_TWO_RUN_COUNT),
    ];
    let limits = [arbitrary_phonetic_limits(), arbitrary_phonetic_limits()];
    let input = super::PhoneticPlacementInput {
        runs: &runs,
        limits: &limits,
    };
    let actual = super::place_phonetic_readings(&input);
    kani::assert(
        phonetic_outcome_matches_oracle(&actual, &phonetic_two_run_oracle(&input)),
        "jlreq-law-assertion:actual-phonetic-starts-and-witnesses-follow-supplied-geometry",
    );
    let space = match &actual {
        Ok(Placement::NeedsSpace(space)) => Some(space),
        _ => None,
    };
    kani::cover!(
        matches!(actual, Ok(Placement::Ready(_))),
        "jlreq-law-branch:actual-runs-place"
    );
    kani::cover!(
        actual.is_err(),
        "jlreq-law-branch:invalid-actual-run-is-refused"
    );
    kani::cover!(
        space.is_some_and(
            |space| space.cause == Cause::RunMinimum && space.upper_run > space.failed_run
        ),
        "jlreq-law-branch:later-upper-bound-causes-earlier-refusal"
    );
    kani::cover!(
        space.is_some_and(
            |space| space.cause == Cause::RunMinimum && space.upper_run == space.failed_run
        ),
        "jlreq-law-branch:own-upper-bound-refuses-run"
    );
    kani::cover!(
        space.is_some_and(|space| space.cause == Cause::PreviousReadingEnd),
        "jlreq-law-branch:forward-native-nonoverlap-refusal"
    );
    kani::cover!(
        space.is_some_and(|space| space.cause == Cause::ReadingEnd),
        "jlreq-law-branch:saturated-end-escape-is-refused"
    );
    let [first_limit, _] = &limits;
    kani::assert(
        super::place_phonetic_readings(&super::PhoneticPlacementInput {
            runs: &runs,
            limits: core::slice::from_ref(first_limit),
        })
        .is_err(),
        "jlreq-law-assertion:phonetic-run-limit-cardinality-is-checked",
    );
    kani::assert(
        matches!(super::place_phonetic_readings(&super::PhoneticPlacementInput {
            runs: &[], limits: &[],
        }), Ok(Placement::Ready(starts)) if starts.is_empty()),
        "jlreq-law-assertion:empty-phonetic-census-retains-empty-success",
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ruby_boundary_never_crosses_the_cluster_count() {
    let before = kani::any::<usize>();
    let length = kani::any::<usize>();
    let window = super::boundary_window(before, length);
    kani::assert(
        window.is_ok() == (before < length),
        "jlreq-law-assertion:preceding-member",
    );
    match window {
        Ok((next, end)) => {
            kani::assert(
                next.checked_sub(1) == Some(before) && end <= length,
                "jlreq-law-assertion:within-members",
            );
            kani::assert(
                if next == length {
                    end == length
                } else {
                    end.checked_sub(1) == Some(next)
                },
                "jlreq-law-assertion:following-member",
            );
        },
        Err(error) => kani::assert(
            matches!(
                error,
                crate::ComposeError::Invariant(crate::InvariantId::ClusterSourceInvalid)
            ),
            "jlreq-law-assertion:invalid-ordinal",
        ),
    }
    kani::cover!(before == usize::MAX, "jlreq-law-branch:missing-predecessor");
    kani::cover!(before == 0 && length == 1, "jlreq-law-branch:single-member");
    kani::cover!(before == 1 && length > 2, "jlreq-law-branch:interior");
    kani::cover!(
        before.checked_add(1) == Some(usize::MAX) && length == usize::MAX,
        "jlreq-law-branch:largest-end"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn base_members_preserve_both_shaped_endpoints() {
    use crate::axis::InlineExtent;
    use crate::model::{Cluster, Frame, ShapedText, Size};
    let text = ShapedText {
        source: "日本".into(),
        frame: Frame::FullEm,
        size: Size::square(500).expect("positive em"),
        clusters: alloc::vec![
            Cluster::new(0..3, InlineExtent::zero()),
            Cluster::new(3..6, InlineExtent::zero())
        ],
    };
    let start = kani::any::<usize>();
    let end = kani::any::<usize>();
    kani::assume(start < end);
    let actual = super::base_members(&text, &(start..end));
    let expected = match (start, end) {
        (0, 3) => Ok(0..1),
        (0, 6) => Ok(0..2),
        (3, 6) => Ok(1..2),
        _ => Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid,
        )),
    };
    kani::assert(actual == expected, "jlreq-law-assertion:exact-base-members");
    kani::cover!(start == 0 && end == 6, "jlreq-law-branch:whole-source");
    kani::cover!(start == 3 && end == 6, "jlreq-law-branch:second-member");
    kani::cover!(start == 1 && end == 3, "jlreq-law-branch:split-start");
    kani::cover!(start == 0 && end == 4, "jlreq-law-branch:split-end");
    kani::cover!(end == usize::MAX, "jlreq-law-branch:beyond-source");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn half_matches_truncation_plus_the_signed_remainder() {
    let value = kani::any::<i32>();
    let magnitude = i64::from(value);
    let nearest = (magnitude + magnitude.signum()) / 2;
    kani::assert(
        i64::from(super::half_rounded_up(value)) == nearest,
        "jlreq-law-assertion:round-away-from-zero",
    );
    kani::cover!(value == i32::MIN, "jlreq-law-branch:lowest-even");
    kani::cover!(value == i32::MAX, "jlreq-law-branch:largest-odd");
    kani::cover!(value == -1, "jlreq-law-branch:negative-odd");
    kani::cover!(value == 0, "jlreq-law-branch:zero");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(9)]
fn classification_reads_only_nonempty_utf8_boundaries() {
    use crate::axis::InlineExtent;
    use crate::model::{Cluster, Frame, ShapedText, Size};
    let start = kani::any::<usize>();
    let end = kani::any::<usize>();
    let index = kani::any::<usize>();
    let text = ShapedText {
        source: "日 ".into(),
        frame: Frame::Proportional,
        size: Size::square(500).expect("positive em"),
        clusters: alloc::vec![Cluster::new(start..end, InlineExtent::zero())],
    };
    let piece = super::cluster_source(&text, index).map(|(_, piece)| piece);
    let expected = match (index, start, end) {
        (0, 0, 3) => Some("日"),
        (0, 0, 4) => Some("日 "),
        (0, 3, 4) => Some(" "),
        _ => None,
    };
    kani::assert(
        piece == expected,
        "jlreq-law-assertion:exact-nonempty-cluster",
    );
    kani::cover!(piece == Some(" "), "jlreq-law-branch:space");
    kani::cover!(piece == Some("日 "), "jlreq-law-branch:two-scalars");
    kani::cover!(piece == Some("日"), "jlreq-law-branch:one-scalar");
    kani::cover!(
        start == 1 && end == 3 && index == 0,
        "jlreq-law-branch:split"
    );
    kani::cover!(index == usize::MAX, "jlreq-law-branch:limit");
    kani::cover!(true, "jlreq-law-reached");
}

fn ruby_neighbor_policy_case() -> (super::RubySide, super::RubyNeighborShape) {
    let side = if kani::any::<bool>() {
        super::RubySide::Leading
    } else {
        super::RubySide::Trailing
    };
    let shape = match (kani::any::<bool>(), kani::any::<bool>()) {
        (false, false) => super::RubyNeighborShape::Opening,
        (false, true) => super::RubyNeighborShape::Closing,
        (true, false) => super::RubyNeighborShape::MiddleDot,
        (true, true) => super::RubyNeighborShape::Other,
    };
    (side, shape)
}

fn ruby_neighbor_policy_oracle(side: super::RubySide, metrics: &super::RubyNeighborMetrics) -> i64 {
    use super::{RubyNeighborShape as Shape, RubySide as Side};
    let body = i64::from(metrics.body.units());
    let space = i64::from(metrics.space.units());
    let em = i64::from(metrics.em.units());
    let half_divisor = i64::from(NEIGHBOR_HALF_DIVISOR);
    let punctuation = match (side, metrics.shape) {
        (Side::Leading, Shape::Opening) | (Side::Trailing, Shape::Closing) => em.min(body),
        (Side::Leading, Shape::Closing) | (Side::Trailing, Shape::Opening) => em.min(space),
        (Side::Leading | Side::Trailing, Shape::MiddleDot | Shape::Other) => 0,
    };
    if punctuation != 0 {
        punctuation
    } else if matches!(metrics.shape, Shape::MiddleDot) {
        em.min(
            (space + em / half_divisor + em % half_divisor)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)),
        )
    } else if metrics.body_allowed {
        em.min(body)
    } else {
        0
    }
}

#[kani::proof]
fn ruby_neighbor_allowance_preserves_native_policy_and_spacing() {
    use super::{RubyNeighborShape as Shape, RubySide as Side};
    let body = kani::any::<i32>();
    let space = kani::any::<i32>();
    let em = kani::any::<i32>();
    let (side, shape) = ruby_neighbor_policy_case();
    let metrics = super::RubyNeighborMetrics {
        body: crate::InlineExtent::from_units(body),
        space: crate::InlineExtent::from_units(space),
        em: crate::InlineExtent::from_units(em),
        shape,
        body_allowed: kani::any::<bool>(),
    };
    let actual = super::ruby_neighbor_allowance_from_metrics(side, &metrics);
    kani::assert(
        i64::from(actual.units()) == ruby_neighbor_policy_oracle(side, &metrics),
        "jlreq-law-assertion:neighbor-allowance-retains-native-policy-and-spacing",
    );
    kani::cover!(matches!(shape, Shape::Opening), "jlreq-law-branch:opening");
    kani::cover!(matches!(shape, Shape::Closing), "jlreq-law-branch:closing");
    kani::cover!(
        matches!(shape, Shape::MiddleDot),
        "jlreq-law-branch:middle-dot"
    );
    kani::cover!(matches!(shape, Shape::Other), "jlreq-law-branch:other");
    kani::cover!(matches!(side, Side::Leading), "jlreq-law-branch:leading");
    kani::cover!(matches!(side, Side::Trailing), "jlreq-law-branch:trailing");
    let space_punctuation = matches!(
        (side, shape),
        (Side::Leading, Shape::Closing) | (Side::Trailing, Shape::Opening)
    );
    kani::cover!(
        space_punctuation && em.min(space) == 0 && metrics.body_allowed && em.min(body) != 0,
        "jlreq-law-branch:zero-punctuation-body-fallthrough"
    );
    let middle = matches!(shape, Shape::MiddleDot);
    let half_divisor = i64::from(NEIGHBOR_HALF_DIVISOR);
    let exact_middle =
        i64::from(space) + i64::from(em) / half_divisor + i64::from(em) % half_divisor;
    kani::cover!(
        middle && exact_middle > i64::from(i32::MAX),
        "jlreq-law-branch:middle-space-upper-clamp"
    );
    kani::cover!(
        middle && exact_middle < i64::from(i32::MIN),
        "jlreq-law-branch:middle-space-lower-clamp"
    );
    kani::cover!(
        middle && em < 0 && em % NEIGHBOR_HALF_DIVISOR != 0 && exact_middle < i64::from(em),
        "jlreq-law-branch:negative-odd-half"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn serial_owner_matches_oracle(
    start: i64,
    end: i64,
    charge: i32,
    boundary: super::SerialOwnerBoundary,
) -> bool {
    use crate::axis::{InlineExtent, WideOffset};
    let body = super::RubyBodyInterval {
        start: WideOffset::from_wide(start),
        end: WideOffset::from_wide(end),
    };
    let expected_end = match boundary {
        super::SerialOwnerBoundary::Interior => i128::from(end),
        super::SerialOwnerBoundary::LineEnd | super::SerialOwnerBoundary::SuppressedHead => {
            (i128::from(start) + i128::from(charge))
                .clamp(i128::from(i64::MIN), i128::from(i64::MAX))
        },
    };
    let owner = body.single_serial_owner(InlineExtent::from_units(charge), boundary);
    owner.start == body.start
        && i128::from(WideOffset::zero().extent_to(owner.end).units()) == expected_end
}

#[kani::proof]
fn serial_owner_clearance_preserves_charge_and_remainder() {
    use crate::axis::WideExtent;
    let start = kani::any::<i64>();
    let end = kani::any::<i64>();
    let charge = kani::any::<i32>();
    let terminal = kani::any::<bool>();
    let suppressed = kani::any::<bool>();
    let boundary = if terminal {
        super::SerialOwnerBoundary::LineEnd
    } else if suppressed {
        super::SerialOwnerBoundary::SuppressedHead
    } else {
        super::SerialOwnerBoundary::Interior
    };
    kani::assert(
        serial_owner_matches_oracle(start, end, charge, boundary),
        "jlreq-law-assertion:serial-owner-uses-selected-line-charge",
    );
    kani::cover!(
        suppressed && charge == 0 && end > start,
        "jlreq-law-branch:zero-charge"
    );
    kani::cover!(terminal && charge > 0, "jlreq-law-branch:terminal-charge");
    kani::cover!(!terminal && !suppressed, "jlreq-law-branch:interior-owner");
    let annotation = kani::any::<i64>();
    let projected_leading = kani::any::<i64>();
    let projected_trailing = kani::any::<i64>();
    let leading_remainder = kani::any::<bool>();
    let remainder = if leading_remainder {
        crate::style::Remainder::Leading
    } else {
        crate::style::Remainder::Trailing
    };
    let actual = super::RubyClearance {
        leading: WideExtent::from_wide(projected_leading),
        trailing: WideExtent::from_wide(projected_trailing),
    }
    .preserve_serial_remainder(
        WideExtent::from_wide(end),
        WideExtent::from_wide(annotation),
        remainder,
    );
    let surplus = (i128::from(annotation) - i128::from(end)).clamp(0, i128::from(i64::MAX));
    let half = surplus / 2;
    let odd = surplus % 2;
    let expected_leading =
        (half + if leading_remainder { odd } else { 0 }).max(i128::from(projected_leading));
    let expected_trailing =
        (half + if leading_remainder { 0 } else { odd }).max(i128::from(projected_trailing));
    kani::assert(
        i128::from(actual.leading.units()) == expected_leading
            && i128::from(actual.trailing.units()) == expected_trailing,
        "jlreq-law-assertion:serial-clearance-retains-remainder-and-owner-excess",
    );
    kani::cover!(
        leading_remainder && odd == 1,
        "jlreq-law-branch:leading-odd"
    );
    kani::cover!(
        !leading_remainder && odd == 1,
        "jlreq-law-branch:trailing-odd"
    );
    kani::cover!(
        surplus == 0 && projected_trailing > 0,
        "jlreq-law-branch:short-overflow"
    );
    kani::cover!(
        i128::from(annotation) - i128::from(end) > i128::from(i64::MAX),
        "jlreq-law-branch:clamped-surplus"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ruby_body_envelopes_and_owner_clearance_are_exact() {
    use crate::axis::WideOffset;
    let first_start = kani::any::<i64>();
    let first_end = kani::any::<i64>();
    let second_start = kani::any::<i64>();
    let second_end = kani::any::<i64>();
    let first = super::RubyBodyInterval {
        start: WideOffset::from_wide(first_start),
        end: WideOffset::from_wide(first_end),
    };
    let second = super::RubyBodyInterval {
        start: WideOffset::from_wide(second_start),
        end: WideOffset::from_wide(second_end),
    };
    let envelope = first.include(second);
    kani::assert(
        envelope.start == first.start.min(second.start)
            && envelope.end == first.end.max(second.end),
        "jlreq-law-assertion:ruby-envelope-covers-both-source-intervals",
    );
    let clearance = first.clearance_outside(second);
    let exact_difference = (i128::from(first_end) - i128::from(first_start))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    kani::assert(
        i128::from(first.inline_extent().units()) == exact_difference,
        "jlreq-law-assertion:ruby-body-width-retains-native-saturation",
    );
    let leading =
        (i128::from(second_start) - i128::from(first_start)).clamp(0, i128::from(i64::MAX));
    let trailing = (i128::from(first_end) - i128::from(second_end)).clamp(0, i128::from(i64::MAX));
    kani::assert(
        i128::from(clearance.leading.units()) == leading
            && i128::from(clearance.trailing.units()) == trailing,
        "jlreq-law-assertion:ruby-clearance-is-exact-native-saturated-outer-excess",
    );
    kani::cover!(
        first.start < second.start,
        "jlreq-law-branch:reading-before-owner"
    );
    kani::cover!(
        first.end > second.end,
        "jlreq-law-branch:reading-after-owner"
    );
    kani::cover!(
        first.start >= second.start && first.end <= second.end,
        "jlreq-law-branch:reading-within-owner"
    );
    kani::cover!(
        i128::from(second_start) - i128::from(first_start) > i128::from(i64::MAX),
        "jlreq-law-branch:wide-clearance-saturates"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn a_wrapped_dividing_mark_keeps_one_em_exactly_when_it_fits() {
    use crate::axis::inline_extent;

    let occupied = kani::any::<i64>();
    let measure = kani::any::<i32>();
    let em = kani::any::<i32>();
    kani::assume(occupied >= 0 && measure > 0 && em > 0);
    let Ok(size) = crate::model::Size::square(em) else {
        return;
    };
    let (resolved, trailing) = super::fit_sentence_space(occupied, inline_extent(measure), size);
    let total = i128::from(occupied) + i128::from(em);
    let limit = i128::from(measure);
    kani::assert(
        if total <= limit {
            i128::from(resolved) == total && trailing == inline_extent(em)
        } else {
            resolved == occupied && trailing == crate::axis::InlineExtent::zero()
        },
        "jlreq-law-assertion:whole-em-exactly-when-it-fits",
    );
    kani::cover!(total == limit, "jlreq-law-branch:exact-fit");
    kani::cover!(
        total == limit + 1 && measure == i32::MAX,
        "jlreq-law-branch:one-unit-too-long"
    );
    kani::cover!(
        total > i128::from(i64::MAX),
        "jlreq-law-branch:wide-addition-overflow"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(12)]
fn mono_ruby_uses_the_leading_edge_only_for_vertical_katatsuki() {
    use crate::axis::{WideExtent, inline_extent};
    use crate::model::{Cluster, Frame, ShapedText, Size, WritingMode};
    use crate::style::{RubyAlignment, Style};

    let vertical = kani::any::<bool>();
    let shoulder = kani::any::<bool>();
    let base = kani::any::<i32>();
    let reading = kani::any::<i32>();
    kani::assume(0 < reading && reading <= base);
    let mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    let style = Style {
        ruby_alignment: if shoulder {
            RubyAlignment::Katatsuki
        } else {
            RubyAlignment::Nakatsuki
        },
        ..Style::jlreq_2020()
    };
    let text = ShapedText::new(
        "ち",
        Size::square(reading).expect("positive reading size"),
        Frame::FullEm,
        [Cluster::new(0..3, inline_extent(reading))],
    )
    .expect("one hiragana");
    let plan = super::ruby_reading_plan(
        &style,
        mode,
        super::RubyReading {
            text: &text,
            range: &(0..3),
            distribution: None,
        },
        WideExtent::from_wide(i64::from(base)),
    )
    .expect("one fitting ruby character");
    let spare = i64::from(base) - i64::from(reading);
    kani::assert(
        if vertical && shoulder {
            plan.leading == WideExtent::zero()
        } else {
            plan.leading == WideExtent::from_wide(spare / 2)
        },
        "jlreq-law-assertion:mono-ruby-direction-and-rounding",
    );
    kani::assert(
        plan.gaps.is_empty() && plan.extent == WideExtent::from_wide(i64::from(reading)),
        "jlreq-law-assertion:mono-ruby-preserves-the-single-advance",
    );
    kani::cover!(
        !vertical && shoulder && spare == 501,
        "jlreq-law-branch:horizontal-odd-spare"
    );
    kani::cover!(
        vertical && shoulder && spare == 500,
        "jlreq-law-branch:vertical-shoulder"
    );
    kani::cover!(
        vertical && !shoulder && spare > 1,
        "jlreq-law-branch:vertical-center"
    );
    kani::cover!(base == reading, "jlreq-law-branch:equal-mono-ruby-widths");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ruby_reading_offsets_keep_center_leading_and_distributed_modes() {
    use crate::axis::WideExtent;
    let difference = kani::any::<i64>();
    let distributed = kani::any::<i32>();
    kani::assert(
        i128::from(
            super::RubyReadingOffset::Centered
                .apply(WideExtent::from_wide(difference))
                .units(),
        ) == i128::from(difference) / 2,
        "jlreq-law-assertion:ruby-center-retains-signed-truncation",
    );
    kani::assert(
        super::RubyReadingOffset::Leading.apply(WideExtent::from_wide(difference))
            == WideExtent::zero(),
        "jlreq-law-assertion:ruby-leading-offset-is-zero",
    );
    kani::assert(
        super::RubyReadingOffset::Distributed(crate::InlineExtent::from_units(distributed))
            .apply(WideExtent::from_wide(difference))
            .units()
            == i64::from(distributed),
        "jlreq-law-assertion:ruby-distributed-offset-retains-actual-share",
    );
    kani::cover!(difference < 0, "jlreq-law-branch:reading-longer-than-base");
    kani::cover!(difference > 0, "jlreq-law-branch:reading-shorter-than-base");
    kani::cover!(
        difference == i64::MIN,
        "jlreq-law-branch:minimum-signed-difference"
    );
    kani::cover!(
        distributed != 0,
        "jlreq-law-branch:nonzero-distributed-share"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn fixed_parallel_ruby_never_enters_serial_expansion() {
    let fixed = kani::any::<bool>();
    let topology = if fixed {
        super::RubyBaseTopology::FixedParallel
    } else {
        super::RubyBaseTopology::Serial
    };
    let members = kani::any::<usize>();
    let kind = if kani::any::<bool>() {
        crate::RubyKind::Jukugo
    } else if kani::any::<bool>() {
        crate::RubyKind::Group
    } else {
        crate::RubyKind::Mono
    };
    let phonetic = kani::any::<bool>();
    let policy = if phonetic {
        crate::style::JukugoRubyLayout::Phonetic
    } else {
        crate::style::JukugoRubyLayout::Group
    };
    kani::assert(
        topology.permits_distribution(members) == (!fixed && members > 1),
        "jlreq-law-assertion:only-multiple-serial-members-open-base-slots",
    );
    kani::assert(
        topology.uses_phonetic_solver(kind, policy)
            == (!fixed && phonetic && kind == crate::RubyKind::Jukugo),
        "jlreq-law-assertion:phonetic-solver-requires-serial-jukugo-topology",
    );
    kani::cover!(
        fixed && phonetic && kind == crate::RubyKind::Jukugo,
        "jlreq-law-branch:fixed-parallel-retains-materialization-policy"
    );
    kani::cover!(
        !fixed && phonetic && kind == crate::RubyKind::Jukugo,
        "jlreq-law-branch:serial-phonetic-is-retained"
    );
    kani::cover!(
        !fixed && members > 1,
        "jlreq-law-branch:serial-distribution-is-retained"
    );
    kani::cover!(
        members == 1,
        "jlreq-law-branch:singleton-base-has-no-interior-slot"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ruby_source_ranges_refuse_empty_uncovered_and_split_endpoints() {
    let start: usize = kani::any();
    let end: usize = kani::any();
    let source: usize = kani::any();
    let start_boundary: bool = kani::any();
    let end_boundary: bool = kani::any();
    let accepted = ruby_source_range_is_valid(
        &(start..end),
        source,
        SourceBoundaries {
            start: start_boundary,
            end: end_boundary,
        },
    );
    kani::assert(
        accepted == (start < end && end <= source && start_boundary && end_boundary),
        "jlreq-law-assertion:ruby-source-range-validation-is-exact",
    );
    kani::assert(
        !accepted || start < end && end <= source,
        "jlreq-law-assertion:every-ruby-source-range-is-nonempty-and-covered",
    );
    kani::assert(
        !accepted || start_boundary && end_boundary,
        "jlreq-law-assertion:every-ruby-source-range-has-utf8-endpoints",
    );
    kani::cover!(
        accepted,
        "jlreq-law-branch:a-valid-ruby-source-range-is-admitted"
    );
    kani::cover!(
        !accepted && start == end,
        "jlreq-law-branch:an-empty-ruby-source-range-is-refused"
    );
    kani::cover!(
        !accepted && start > end,
        "jlreq-law-branch:an-inverted-ruby-source-range-is-refused"
    );
    kani::cover!(
        !accepted && end > source,
        "jlreq-law-branch:an-uncovered-ruby-source-range-is-refused"
    );
    kani::cover!(
        !accepted && !start_boundary,
        "jlreq-law-branch:a-split-ruby-source-start-is-refused"
    );
    kani::cover!(
        !accepted && !end_boundary,
        "jlreq-law-branch:a-split-ruby-source-end-is-refused"
    );
    kani::cover!(
        accepted && end == usize::MAX,
        "jlreq-law-branch:the-largest-ruby-source-end-is-reachable"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn western_ruby_internal_slots_preserve_supplied_word_spacing() {
    let before = kani::any::<u8>();
    let after = kani::any::<u8>();
    let ordinary = kani::any::<i32>();
    let weight = ruby_internal_weight(before, after, ordinary);
    let protected = (before == 27 && after == 27) || (before == 24 && after == 24);
    kani::assert(
        weight >= 0,
        "jlreq-law-assertion:ruby-slot-weights-are-nonnegative",
    );
    kani::assert(
        !protected || weight == 0,
        "jlreq-law-assertion:western-and-numeral-pairs-have-no-distribution-slot",
    );
    kani::assert(
        protected || weight == ordinary.max(0),
        "jlreq-law-assertion:other-ruby-pairs-retain-their-distribution-weight",
    );
    kani::cover!(
        before == 27 && after == 27 && ordinary > 0,
        "jlreq-law-branch:western-pair-protected"
    );
    kani::cover!(
        before == 24 && after == 24 && ordinary > 0,
        "jlreq-law-branch:grouped-numeral-pair-protected"
    );
    kani::cover!(
        before == 27 && after == 19 && ordinary > 0,
        "jlreq-law-branch:mixed-japanese-boundary-retained"
    );
    kani::cover!(
        before == 26 && after == 27 && ordinary > 0,
        "jlreq-law-branch:word-space-remains-a-slot"
    );
    kani::cover!(
        ordinary < 0,
        "jlreq-law-branch:negative-weights-are-clamped"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn proof_classification(mode: crate::model::WritingMode) -> crate::spec::Classification {
    let style = crate::style::Style::jlreq_2020();
    crate::spec::Classification {
        frame: crate::model::Frame::Proportional,
        role: None,
        writing_mode: mode,
        unlisted: style.unlisted_code_point(),
        ambiguous: style.ambiguous_context(),
        grouped: style.grouped_numeral_qualification(),
    }
}

fn ruby_source_class(piece: &str) -> Option<u8> {
    match piece {
        "c" | "m" => Some(crate::spec::WESTERN_CHARACTER),
        "日" | "本" => Some(crate::spec::IDEOGRAPH),
        _ => None,
    }
}

fn source_mode() -> crate::model::WritingMode {
    if kani::any::<bool>() {
        crate::model::WritingMode::HorizontalTb
    } else {
        crate::model::WritingMode::VerticalRl
    }
}

#[kani::proof]
#[kani::unwind(14)]
fn ruby_source_classes_for_latin() {
    use crate::model::WritingMode;
    let mode = source_mode();
    let context = proof_classification(mode);
    let first = crate::spec::class_of("c", context);
    let second = crate::spec::class_of("m", context);
    kani::assert(
        ruby_source_class("c") == Some(first) && ruby_source_class("m") == Some(second),
        "jlreq-law-assertion:latin-source-classes-match-the-production-classifier",
    );
    kani::cover!(
        mode == WritingMode::HorizontalTb,
        "jlreq-law-branch:horizontal-source-class"
    );
    kani::cover!(
        mode == WritingMode::VerticalRl,
        "jlreq-law-branch:vertical-source-class"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(14)]
fn ruby_source_classes_for_ideographs() {
    use crate::model::WritingMode;
    let mode = source_mode();
    let context = proof_classification(mode);
    let first = crate::spec::class_of("日", context);
    let second = crate::spec::class_of("本", context);
    kani::assert(
        ruby_source_class("日") == Some(first) && ruby_source_class("本") == Some(second),
        "jlreq-law-assertion:ideographs-source-classes-match-the-production-classifier",
    );
    kani::cover!(
        mode == WritingMode::HorizontalTb,
        "jlreq-law-branch:horizontal-source-class"
    );
    kani::cover!(
        mode == WritingMode::VerticalRl,
        "jlreq-law-branch:vertical-source-class"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(5)]
fn ruby_spacing_slots_use_the_actual_text_class_before_role_overrides() {
    use crate::axis::InlineExtent;
    use crate::model::{Cluster, ClusterRole, Frame, ShapedText, Size, WritingMode};
    use crate::style::Style;
    let mode = source_mode();
    let role = if kani::any::<bool>() {
        ClusterRole::UnitSymbol
    } else {
        ClusterRole::QuantitySymbol
    };
    let latin = kani::any::<bool>();
    let (text, range) = if latin {
        (
            ShapedText::new(
                "cm",
                Size::square(500).expect("positive proof size"),
                Frame::Proportional,
                [
                    Cluster::new(0..1, InlineExtent::from_units(500)).with_role(role),
                    Cluster::new(1..2, InlineExtent::from_units(500)).with_role(role),
                ],
            ),
            0..2,
        )
    } else {
        (
            ShapedText::new(
                "日本",
                Size::square(500).expect("positive proof size"),
                Frame::Proportional,
                [
                    Cluster::new(0..3, InlineExtent::from_units(500)),
                    Cluster::new(3..6, InlineExtent::from_units(500)),
                ],
            ),
            0..6,
        )
    };
    let text = text.expect("valid proof text");
    let context = proof_classification(mode);
    let mut remaining = (if latin { ["c", "m"] } else { ["日", "本"] }).into_iter();
    let mut exact = true;
    let slots = ruby_spacing_slots_by(
        &text,
        &range,
        RubySpacingContext {
            style: &Style::jlreq_2020(),
            mode,
            ordinary: 2,
        },
        |piece, input| {
            exact &= remaining.next() == Some(piece)
                && input.frame == context.frame
                && input.role == context.role
                && input.writing_mode == context.writing_mode
                && input.unlisted == context.unlisted
                && input.ambiguous == context.ambiguous
                && input.grouped == context.grouped;
            ruby_source_class(piece).expect("source with a checked class")
        },
    )
    .expect("valid proof source");
    kani::assert(
        exact && remaining.next().is_none(),
        "jlreq-law-assertion:slot-classes-apply-to-the-exact-characters-and-context",
    );
    if latin {
        kani::assert(
            matches!(slots, RubySpacingSlots::Solid),
            "jlreq-law-assertion:actual-latin-text-slots-ignore-structural-role-labels",
        );
    } else {
        kani::assert(
            matches!(slots, RubySpacingSlots::Distributable(weights) if weights == [2]),
            "jlreq-law-assertion:japanese-text-keeps-a-slot-under-proportional-metrics",
        );
    }
    kani::cover!(
        mode == WritingMode::HorizontalTb,
        "jlreq-law-branch:actual-text-horizontal"
    );
    kani::cover!(
        mode == WritingMode::VerticalRl,
        "jlreq-law-branch:actual-text-vertical"
    );
    kani::cover!(
        latin && role == ClusterRole::UnitSymbol,
        "jlreq-law-branch:actual-unit-symbol-roles"
    );
    kani::cover!(
        latin && role == ClusterRole::QuantitySymbol,
        "jlreq-law-branch:actual-quantity-symbol-roles"
    );
    kani::cover!(latin, "jlreq-law-branch:actual-latin-text");
    kani::cover!(!latin, "jlreq-law-branch:actual-japanese-text");
    kani::cover!(true, "jlreq-law-reached");
}

fn run(ordinal: usize, value: i32, qualifies: bool) -> PhoneticJukugoRun {
    const QUALIFYING_READING_COUNT: usize = 3;
    const SHORT_READING_COUNT: usize = 2;
    PhoneticJukugoRun {
        base: ordinal..ordinal + 1,
        base_source: ordinal..ordinal + 1,
        annotation: ordinal..ordinal + 1,
        base_start: 0,
        base_end: 0,
        annotation_start: 0,
        annotation_width: i64::from(value),
        ruby_em: 1,
        annotation_count: if qualifies {
            QUALIFYING_READING_COUNT
        } else {
            SHORT_READING_COUNT
        },
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn phonetic_and_proportional_remainder_rules_agree_on_their_shared_domain() {
    let total = kani::any::<u8>() & 31_u8;
    let first_width = 2_u8;
    let second_width = (kani::any::<u8>() & 7_u8) + 1_u8;
    let third_width = (kani::any::<u8>() & 7_u8) + 1_u8;
    let first_qualifies = kani::any::<bool>();
    let second_qualifies = true;
    let third_qualifies = true;
    let trailing = kani::any::<bool>();
    let weights = [
        if first_qualifies {
            i32::from(first_width)
        } else {
            0_i32
        },
        if second_qualifies {
            i32::from(second_width)
        } else {
            0_i32
        },
        if third_qualifies {
            i32::from(third_width)
        } else {
            0_i32
        },
    ];
    let weight_sum: i64 = weights.iter().map(|weight| i64::from(*weight)).sum();
    let total = i64::from(total);
    let floor_sum: i64 = weights
        .iter()
        .map(|weight| total * i64::from(*weight) / weight_sum)
        .sum();
    kani::assume(
        floor_sum == total
            || weights
                .iter()
                .all(|weight| *weight == 0_i32 || total * i64::from(*weight) % weight_sum != 0_i64),
    );
    let runs = [
        run(0, i32::from(first_width), first_qualifies),
        run(1, i32::from(second_width), second_qualifies),
        run(2, i32::from(third_width), third_qualifies),
    ];
    let derived = [
        phonetic_expansion_weight(&runs[0]),
        phonetic_expansion_weight(&runs[1]),
        phonetic_expansion_weight(&runs[2]),
    ];
    let fractional = [
        weights[0] > 0_i32 && total * i64::from(weights[0]) % weight_sum != 0_i64,
        weights[1] > 0_i32 && total * i64::from(weights[1]) % weight_sum != 0_i64,
        weights[2] > 0_i32 && total * i64::from(weights[2]) % weight_sum != 0_i64,
    ];
    let order = if trailing {
        [2_usize, 1_usize, 0_usize]
    } else {
        [0_usize, 1_usize, 2_usize]
    };
    let policies_agree = |index: usize| {
        let candidate = RemainderCandidate::new(i128::from(weights[index]), fractional[index]);
        RemainderRule::PositiveWeights.accepts(candidate)
            == RemainderRule::FractionalShares.accepts(candidate)
    };

    kani::assert(
        derived[0] == i64::from(weights[0])
            && derived[1] == i64::from(weights[1])
            && derived[2] == i64::from(weights[2]),
        "jlreq-law-assertion:phonetic-and-proportional-apportionment-use-the-same-weights",
    );
    kani::assert(
        floor_sum == total
            || (policies_agree(order[0]) && policies_agree(order[1]) && policies_agree(order[2])),
        "jlreq-law-assertion:phonetic-and-proportional-remainder-rules-agree-on-their-shared-domain",
    );
    kani::cover!(
        floor_sum == total,
        "jlreq-law-branch:phonetic-division-is-exact"
    );
    kani::cover!(
        floor_sum != total,
        "jlreq-law-branch:every-eligible-share-is-fractional"
    );
    kani::cover!(
        weights.contains(&0_i32),
        "jlreq-law-branch:short-phonetic-run-is-excluded"
    );
    kani::cover!(trailing, "jlreq-law-branch:phonetic-trailing");
    kani::cover!(!trailing, "jlreq-law-branch:phonetic-leading");
    kani::cover!(true, "jlreq-law-reached");
}
