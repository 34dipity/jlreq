// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::pipeline::composition::{DistributionScratch, ReductionSite};
use crate::pipeline::distribution::hand_out_remainder;
use crate::style::Remainder;

use super::{distribute_reduction_with_scratch, weighted_shares_into};

#[kani::proof]
#[kani::unwind(5)]
fn bounded_and_residual_expansion_use_only_remaining_room() {
    let [current, bound, requested, weight] = kani::any::<[i32; 4]>();
    kani::assume(current >= 0 && requested > 0);
    let capped = kani::any::<bool>();
    let missing = kani::any::<bool>();
    let mut adjustments = [current];
    let mut scratch = DistributionScratch::new();
    let amount = i64::from(requested);
    let sites = [(usize::from(missing), weight, capped.then_some(bound))];
    super::distribute_adjustment_with_scratch(
        amount,
        &sites,
        Remainder::Leading,
        super::AdjustmentAllocation {
            adjustments: &mut adjustments,
            scratch: &mut scratch,
        },
    );
    let available = (i64::from(bound) - i64::from(current)).max(0);
    let extra = if missing {
        0
    } else if capped {
        available.min(amount)
    } else {
        amount
    };
    let end = (i64::from(current) + extra).min(i64::from(i32::MAX));
    let [occupied] = adjustments;
    kani::assert(
        i64::from(occupied) == end,
        "jlreq-law-assertion:expansion-uses-exact-room",
    );
    kani::cover!(missing && requested > 0, "jlreq-law-branch:missing-slot");
    kani::cover!(
        !missing && capped && available < amount && available > 0,
        "jlreq-law-branch:partial-room"
    );
    kani::cover!(
        !missing && capped && available == 0,
        "jlreq-law-branch:full-slot"
    );
    kani::cover!(
        !missing && !capped && extra > available,
        "jlreq-law-branch:uncapped-room"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn third_em_ceiling_is_the_least_integer_bound_at_every_positive_size() {
    use crate::spec::ClassPair;
    use crate::style::{JapaneseLatinExpansionCeiling, Style};

    let size = kani::any::<i32>();
    kani::assume(size > 0);
    let forward = kani::any::<bool>();
    let pair = if forward {
        ClassPair::new(19, 27)
    } else {
        ClassPair::new(27, 19)
    };
    let policy = Style::builder()
        .japanese_latin_expansion_ceiling(JapaneseLatinExpansionCeiling::ThirdEm)
        .build();
    kani::assert(
        policy.is_ok(),
        "jlreq-law-assertion:third-em-style-is-admitted",
    );
    let Ok(style) = policy else { return };
    let ceiling = i64::from(super::expansion_ceiling(&style, pair, size, 0));
    let scaled = ceiling * 3;
    kani::assert(
        i64::from(size) <= scaled && scaled < i64::from(size) + 3,
        "jlreq-law-assertion:third-em-is-the-least-upper-bound",
    );
    kani::cover!(forward && size == i32::MAX, "jlreq-law-branch:largest-size");
    kani::cover!(
        !forward && scaled == i64::from(size),
        "jlreq-law-branch:exact-third"
    );
    let half = kani::any::<bool>();
    let selection = if half {
        JapaneseLatinExpansionCeiling::HalfEm
    } else {
        JapaneseLatinExpansionCeiling::Rigid
    };
    let alternative = Style::builder()
        .japanese_latin_expansion_ceiling(selection)
        .build();
    kani::assert(
        alternative.is_ok(),
        "jlreq-law-assertion:other-expansion-styles-are-admitted",
    );
    let Ok(other) = alternative else { return };
    let limit = i64::from(super::expansion_ceiling(&other, pair, size, 0));
    kani::assert(
        if half {
            i64::from(size) <= limit * 2 && limit * 2 < i64::from(size) + 2
        } else {
            i64::from(size) <= limit * 4 && limit * 4 < i64::from(size) + 4
        },
        "jlreq-law-assertion:other-expansion-limits-are-exact",
    );
    kani::cover!(half && size == 1, "jlreq-law-branch:half-em");
    kani::cover!(!half && size == i32::MAX, "jlreq-law-branch:rigid-quarter");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn ruby_partitions_spare_every_endpoint_and_only_the_interiors_are_solid() {
    use crate::construct::RubyRun;

    let [start, middle, end, offset] = kani::any::<[usize; 4]>();
    kani::assume(start < middle && middle < end);
    let runs = [
        RubyRun::new(start..middle, 0..1),
        RubyRun::new(middle..end, 1..2),
    ];
    let solid = super::ruby_run_crosses(&runs, offset);
    kani::assert(
        solid == (start < offset && offset < end && offset != middle),
        "jlreq-law-assertion:only-ruby-interiors-are-solid",
    );
    kani::cover!(solid && offset < middle, "jlreq-law-branch:first-run");
    kani::cover!(solid && offset > middle, "jlreq-law-branch:last-run");
    kani::cover!(!solid && offset == middle, "jlreq-law-branch:shared-end");
    kani::cover!(!solid && offset > end, "jlreq-law-branch:after-runs");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(10)]
fn final_dot_reduces_both_quarters_together_at_step_three() {
    use crate::spec::MIDDLE_DOT;
    use crate::style::ReductionTable;

    let previous = kani::any::<i32>();
    let quarter = kani::any::<i32>();
    kani::assume(previous > 0 && quarter > 0);
    let comma = kani::any::<bool>();
    let prior = ReductionSite {
        boundary: 0,
        weight: previous,
        capacity: previous,
        stage: if comma { 5 } else { 4 },
        discrete: false,
    };
    let incoming = ReductionSite {
        weight: quarter,
        capacity: quarter,
        stage: 4,
        ..prior
    };
    let cell = crate::spec::reduction_cell(ReductionTable::Table3, MIDDLE_DOT, 0);
    kani::assert(
        cell.is_some_and(|cell| cell.limit == Some(0)),
        "jlreq-law-assertion:final-dot-solid-floor",
    );
    let Some(cell) = cell else { return };
    let trailing = ReductionSite {
        boundary: 1,
        stage: cell.stage,
        discrete: cell.two_valued,
        ..incoming
    };
    let mut sites = [prior, incoming];
    super::pair_final_dot(&mut sites, MIDDLE_DOT, trailing);
    let [left, right] = sites;
    kani::assert(
        left == prior,
        "jlreq-law-assertion:previous-component-keeps-its-step",
    );
    let shortage = i64::from(kani::any::<u32>());
    let earlier = i64::from(kani::any::<u32>());
    let need = shortage - earlier;
    let mut adjustments = [0_i32; 2];
    let rest = super::apply_discrete_stage(3, &[left, right, trailing], need, &mut adjustments);
    let [before, after] = adjustments;
    kani::assert(
        if shortage <= earlier {
            before == 0 && after == 0 && rest.is_none()
        } else {
            before == -quarter && after == -quarter && rest == Some(need - 2 * i64::from(quarter))
        },
        "jlreq-law-assertion:final-dot-paired-reduction",
    );
    kani::cover!(
        need == 1 && quarter > 1 && comma,
        "jlreq-law-branch:below-one-quarter"
    );
    kani::cover!(
        need == 0 && !comma,
        "jlreq-law-branch:earlier-steps-suffice"
    );
    kani::cover!(
        need > 2 * i64::from(quarter),
        "jlreq-law-branch:later-steps-needed"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn rendered_unit_priority_keeps_the_first_actual_head() {
    let furiwake = kani::any::<bool>();
    let warichu = kani::any::<bool>();
    let turned = kani::any::<bool>();
    let range = kani::any::<usize>()..kani::any::<usize>();
    let first = furiwake.then(|| super::ParallelUnit::Furiwake {
        source: range.clone(),
        range: range.clone(),
        columns: kani::any(),
        gap: crate::BlockExtent::zero(),
    });
    let selected = super::preferred_parallel_unit(
        first,
        || {
            warichu.then(|| super::ParallelUnit::Warichu {
                source: range.clone(),
                range: range.clone(),
            })
        },
        || turned.then(|| super::ParallelUnit::TateChuYoko(range.clone())),
    );
    let correct = match selected {
        Some(super::ParallelUnit::Furiwake { range: actual, .. }) => furiwake && actual == range,
        Some(super::ParallelUnit::Warichu { range: actual, .. }) => {
            !furiwake && warichu && actual == range
        },
        Some(super::ParallelUnit::TateChuYoko(actual)) => {
            !furiwake && !warichu && turned && actual == range
        },
        None => !furiwake && !warichu && !turned,
    };
    kani::assert(
        correct,
        "jlreq-law-assertion:render-unit-priority-is-furiwake-warichu-turned",
    );
    kani::cover!(
        furiwake && warichu && turned,
        "jlreq-law-branch:all-heads-furiwake-wins"
    );
    kani::cover!(
        !furiwake && warichu && turned,
        "jlreq-law-branch:warichu-precedes-turned"
    );
    kani::cover!(
        !furiwake && !warichu && turned,
        "jlreq-law-branch:turned-head"
    );
    kani::cover!(
        !furiwake && !warichu && !turned,
        "jlreq-law-branch:ordinary-head"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn rendered_unit_steps_are_nonempty_contained_and_strictly_forward() {
    let cursor = kani::any::<usize>();
    let unit = kani::any::<usize>()..kani::any::<usize>();
    let line = kani::any::<usize>()..kani::any::<usize>();
    let result = super::checked_unit_end(cursor, &unit, &line);
    let valid =
        line.start <= cursor && cursor == unit.start && cursor < unit.end && unit.end <= line.end;
    kani::assert(
        result.is_ok() == valid,
        "jlreq-law-assertion:render-unit-step-admission-is-exact",
    );
    match result {
        Ok(next) => kani::assert(
            next == unit.end && next > cursor && next <= line.end,
            "jlreq-law-assertion:render-unit-step-progress-is-strict",
        ),
        Err(_) => kani::assert(
            !valid,
            "jlreq-law-assertion:render-unit-invalid-state-is-refused",
        ),
    }
    kani::cover!(valid, "jlreq-law-branch:valid-render-unit-step");
    kani::cover!(
        unit.start == unit.end,
        "jlreq-law-branch:empty-render-unit-refused"
    );
    kani::cover!(
        unit.end < unit.start,
        "jlreq-law-branch:reversed-render-unit-refused"
    );
    kani::cover!(
        unit.end > line.end,
        "jlreq-law-branch:unclipped-render-unit-refused"
    );
    kani::cover!(
        valid && unit.end == usize::MAX,
        "jlreq-law-branch:maximum-render-unit-end"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ruby_outer_clearance_is_charged_only_to_the_unit_head() {
    let ordinal = kani::any::<usize>();
    let start = kani::any::<usize>();
    let end = kani::any::<usize>();
    let range = start..end;
    let result = super::ruby_charge_boundary(ordinal, Some(&range));
    kani::assert(
        result.is_some() == (ordinal == start && start < end),
        "jlreq-law-assertion:only-a-valid-unit-head-consumes-clearance",
    );
    if let Some(boundary) = result {
        kani::assert(
            boundary.checked_add(1) == Some(end),
            "jlreq-law-assertion:unit-head-consumes-its-outer-end-boundary",
        );
    }
    kani::assert(
        super::ruby_charge_boundary(ordinal, None) == Some(ordinal),
        "jlreq-law-assertion:ordinary-members-retain-their-own-boundary",
    );
    kani::cover!(
        ordinal == start && start < end,
        "jlreq-law-branch:unit-head-charges"
    );
    kani::cover!(
        start < ordinal && ordinal < end,
        "jlreq-law-branch:interior-member-does-not-charge"
    );
    kani::cover!(start == end, "jlreq-law-branch:empty-unit-is-refused");
    kani::cover!(
        ordinal == start && end == usize::MAX && start < end,
        "jlreq-law-branch:maximum-end-is-valid"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn source_member_projection_preserves_body_metrics() {
    let advance = kani::any::<i32>();
    let trim = kani::any::<i32>();
    let inline = kani::any::<i32>();
    let block = kani::any::<i32>();
    let shaped = super::SourceMemberBody::Shaped {
        advance: crate::InlineExtent::from_units(advance),
        trim: crate::InlineExtent::from_units(trim),
    }
    .inline_extent();
    let formula = super::SourceMemberBody::Formula {
        inline: crate::InlineExtent::from_units(inline),
    }
    .inline_extent();
    let turned = super::SourceMemberBody::Turned {
        block: crate::BlockExtent::from_units(block),
    }
    .inline_extent();
    let line_tab = super::SourceMemberBody::LineTab.inline_extent();
    kani::assert(
        line_tab == crate::InlineExtent::zero(),
        "jlreq-law-assertion:line-tab-has-no-visible-body",
    );
    let exact = i64::from(advance) - i64::from(trim);
    let bounded = exact.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    kani::assert(
        i64::from(shaped.units()) == bounded,
        "jlreq-law-assertion:source-shaped-body-retains-frame-trim",
    );
    kani::assert(
        formula.units() == inline,
        "jlreq-law-assertion:source-math-body-retains-inline-em",
    );
    kani::assert(
        turned.units() == block,
        "jlreq-law-assertion:source-turned-member-retains-block-projection",
    );
    kani::cover!(
        exact < i64::from(i32::MIN),
        "jlreq-law-branch:body-underflow"
    );
    kani::cover!(
        exact > i64::from(i32::MAX),
        "jlreq-law-branch:body-overflow"
    );
    kani::cover!(
        trim > 0 && shaped.is_positive(),
        "jlreq-law-branch:trimmed-body"
    );
    kani::cover!(inline != block, "jlreq-law-branch:unequal-source-axes");
    kani::cover!(
        advance != 0 && line_tab == crate::InlineExtent::zero(),
        "jlreq-law-branch:line-tab-ignores-shaped-advance"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn round_robin(amount: i64, capacities: [i64; 3], remainder: Remainder) -> [i64; 3] {
    let mut scratch = DistributionScratch::new();
    scratch.weights.extend([1_i32; 3]);
    scratch.capacities.extend(capacities);
    weighted_shares_into(amount, remainder, &mut scratch);
    match scratch.assigned.as_slice() {
        [first, second, third] => [*first, *second, *third],
        _ => [i64::MIN; 3],
    }
}

fn bounded(shares: [i64; 3], capacities: [i64; 3]) -> bool {
    shares
        .iter()
        .zip(capacities)
        .all(|(share, capacity)| 0_i64 <= *share && *share <= capacity)
}

fn fair_pair(left: i64, left_capacity: i64, right: i64, right_capacity: i64) -> bool {
    left >= left_capacity || right >= right_capacity || (left - right).abs() <= 1_i64
}

fn fair(shares: [i64; 3], capacities: [i64; 3]) -> bool {
    let [first, second, third] = shares;
    let [first_capacity, second_capacity, third_capacity] = capacities;
    fair_pair(first, first_capacity, second, second_capacity)
        && fair_pair(first, first_capacity, third, third_capacity)
        && fair_pair(second, second_capacity, third, third_capacity)
}

#[kani::proof]
#[kani::unwind(6)]
fn capped_round_robin_preserves_capacity_and_fairness() {
    let amount = i64::from(kani::any::<u8>());
    let capacities = [
        i64::from(kani::any::<u8>() & 63_u8),
        i64::from(kani::any::<u8>() & 63_u8),
        i64::from(kani::any::<u8>() & 63_u8),
    ];
    let trailing = kani::any::<bool>();
    let remainder = if trailing {
        Remainder::Trailing
    } else {
        Remainder::Leading
    };
    let assigned = round_robin(amount, capacities, remainder);
    let held = capacities[0] + capacities[1] + capacities[2];
    let target = amount.min(held);

    kani::assert(
        assigned[0] + assigned[1] + assigned[2] == target,
        "jlreq-law-assertion:round-robin-preserves-the-held-total",
    );
    kani::assert(
        bounded(assigned, capacities),
        "jlreq-law-assertion:round-robin-respects-every-capacity",
    );
    kani::assert(
        fair(assigned, capacities),
        "jlreq-law-assertion:unsaturated-round-robin-shares-differ-by-at-most-one",
    );
    kani::cover!(amount > held, "jlreq-law-branch:capacity-exhausted");
    kani::cover!(
        capacities[0] == 0_i64 || capacities[1] == 0_i64 || capacities[2] == 0_i64,
        "jlreq-law-branch:zero-capacity"
    );
    kani::cover!(
        assigned[0] != assigned[2],
        "jlreq-law-branch:unequal-round-robin-shares"
    );
    kani::cover!(trailing, "jlreq-law-branch:round-robin-trailing");
    kani::cover!(!trailing, "jlreq-law-branch:round-robin-leading");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn remainder_distribution_follows_direction() {
    let left = i128::from(kani::any::<u8>() & 3_u8);
    let trailing = kani::any::<bool>();
    let remainder = if trailing {
        Remainder::Trailing
    } else {
        Remainder::Leading
    };
    let mut shares = [10_i64, 20_i64, 30_i64, 40_i64];
    let complete = hand_out_remainder(&mut shares, &[true, false, true, true], left, remainder);
    let expected = if trailing {
        [
            10_i64 + i64::from(left > 2_i128),
            20_i64,
            30_i64 + i64::from(left > 1_i128),
            40_i64 + i64::from(left > 0_i128),
        ]
    } else {
        [
            10_i64 + i64::from(left > 0_i128),
            20_i64,
            30_i64 + i64::from(left > 1_i128),
            40_i64 + i64::from(left > 2_i128),
        ]
    };

    kani::assert(
        complete
            && shares[0] == expected[0]
            && shares[1] == expected[1]
            && shares[2] == expected[2]
            && shares[3] == expected[3],
        "jlreq-law-assertion:remainder-units-follow-the-chosen-direction",
    );
    kani::cover!(left == 0_i128, "jlreq-law-branch:no-remainder-unit");
    kani::cover!(
        left == 3_i128,
        "jlreq-law-branch:every-eligible-site-receives-one"
    );
    kani::cover!(trailing, "jlreq-law-branch:remainder-trailing");
    kani::cover!(!trailing, "jlreq-law-branch:remainder-leading");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn reduction_distribution_is_exact_bounded_and_local() {
    let amount = kani::any::<u8>() & 63_u8;
    let first_capacity = kani::any::<u8>() & 15_u8;
    let second_capacity = kani::any::<u8>() & 15_u8;
    let third_capacity = kani::any::<u8>() & 15_u8;
    let trailing = kani::any::<bool>();
    let capacities = [
        i64::from(first_capacity),
        i64::from(second_capacity),
        i64::from(third_capacity),
    ];
    let sites = [
        ReductionSite {
            boundary: 0,
            weight: 1_i32,
            capacity: i32::from(first_capacity),
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 2,
            weight: 2_i32,
            capacity: i32::from(second_capacity),
            stage: 1,
            discrete: false,
        },
        ReductionSite {
            boundary: 4,
            weight: 3_i32,
            capacity: i32::from(third_capacity),
            stage: 1,
            discrete: false,
        },
    ];
    let mut adjustments = [100_i32, 17_i32, 100_i32, 23_i32, 100_i32];
    let mut scratch = DistributionScratch::new();
    let remainder = if trailing {
        Remainder::Trailing
    } else {
        Remainder::Leading
    };
    distribute_reduction_with_scratch(
        i64::from(amount),
        &sites,
        remainder,
        super::AdjustmentAllocation {
            adjustments: &mut adjustments,
            scratch: &mut scratch,
        },
    );
    let shares = [
        i64::from(100_i32 - adjustments[0]),
        i64::from(100_i32 - adjustments[2]),
        i64::from(100_i32 - adjustments[4]),
    ];
    let held = capacities[0] + capacities[1] + capacities[2];
    let target = i64::from(amount).min(held);

    kani::assert(
        shares[0] + shares[1] + shares[2] == target,
        "jlreq-law-assertion:reduction-preserves-the-held-total",
    );
    kani::assert(
        bounded(shares, capacities),
        "jlreq-law-assertion:reduction-respects-every-capacity",
    );
    kani::assert(
        adjustments[1] == 17_i32 && adjustments[3] == 23_i32,
        "jlreq-law-assertion:reduction-touches-only-listed-boundaries",
    );
    kani::cover!(trailing, "jlreq-law-branch:trailing-reduction");
    kani::cover!(!trailing, "jlreq-law-branch:leading-reduction");
    kani::cover!(
        i64::from(amount) > held,
        "jlreq-law-branch:reduction-capped"
    );
    kani::cover!(
        shares[0] != shares[1],
        "jlreq-law-branch:weighted-reduction"
    );
    kani::cover!(true, "jlreq-law-reached");
}
