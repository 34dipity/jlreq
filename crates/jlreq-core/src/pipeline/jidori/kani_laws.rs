// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{TailEquation, TailInfluence, tail_reservation};

const CONSUMED_FIELD_COUNT: usize = 3;

#[kani::proof]
fn unit_contributions_preserve_nonnegative_wide_totals() {
    use crate::axis::InlineExtent;
    use crate::axis::WideExtent;
    let held = kani::any::<i64>();
    let step_units = kani::any::<i32>();
    let actual = super::sum_unit_contribution(
        WideExtent::from_wide(held),
        InlineExtent::from_units(step_units),
    );
    let admitted = held >= 0 && step_units >= 0;
    let exact = (i128::from(held) + i128::from(step_units)).min(i128::from(i64::MAX));
    kani::assert(
        actual.is_ok() == admitted,
        "jlreq-law-assertion:unit-contribution-validates-native-domain",
    );
    match actual {
        Ok(total) => kani::assert(
            i128::from(total.units()) == exact,
            "jlreq-law-assertion:unit-contribution-keeps-wide-sum",
        ),
        Err(error) => kani::assert(
            error == crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
            "jlreq-law-assertion:unit-contribution-retains-source-refusal",
        ),
    }
    kani::cover!(
        admitted && held > i64::from(i32::MAX),
        "jlreq-law-branch:wide-total-not-narrowed"
    );
    kani::cover!(
        admitted && exact == i128::from(i64::MAX),
        "jlreq-law-branch:wide-total-clamped"
    );
    kani::cover!(
        admitted && step_units == 0,
        "jlreq-law-branch:zero-contribution"
    );
    kani::cover!(held < 0, "jlreq-law-branch:negative-held-total-refused");
    kani::cover!(
        step_units < 0,
        "jlreq-law-branch:negative-contribution-refused"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn frozen_unit_demands_join_by_maximum_and_charge_only_the_increment() {
    use crate::axis::WideExtent;
    let held = kani::any::<i64>();
    let required = kani::any::<i64>();
    let actual =
        super::join_unit_demand(WideExtent::from_wide(held), WideExtent::from_wide(required));
    let admitted = held >= 0 && required >= 0;
    kani::assert(
        actual.is_ok() == admitted,
        "jlreq-law-assertion:frozen-unit-join-validates-native-domain",
    );
    match actual {
        Ok(joined) => {
            let expected = held.max(required);
            kani::assert(
                joined.total == WideExtent::from_wide(expected)
                    && i128::from(joined.additional.units())
                        == i128::from(expected) - i128::from(held),
                "jlreq-law-assertion:frozen-unit-join-retains-max-and-exact-increment",
            );
        },
        Err(error) => kani::assert(
            error == crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
            "jlreq-law-assertion:frozen-unit-join-keeps-source-refusal",
        ),
    }
    kani::cover!(
        admitted && held == required && held > 0,
        "jlreq-law-branch:duplicate-positive-demand"
    );
    kani::cover!(
        admitted && held > required,
        "jlreq-law-branch:smaller-request-reuses-held-padding"
    );
    kani::cover!(
        admitted && held < required,
        "jlreq-law-branch:larger-request-charges-difference"
    );
    kani::cover!(
        held == i64::MAX && required == i64::MAX,
        "jlreq-law-branch:maximum-request-not-added"
    );
    kani::cover!(!admitted, "jlreq-law-branch:negative-demand-refused");
    kani::cover!(true, "jlreq-law-reached");
}

struct SharedUnitOracle<'a> {
    advances: &'a [i32; CONSUMED_FIELD_COUNT],
    reservations: &'a [i32; CONSUMED_FIELD_COUNT],
    demand: &'a super::UnitDemand,
    increment: i128,
    admitted: bool,
}

fn shared_unit_fields_match(planned: &super::PlannedLine, oracle: &SharedUnitOracle<'_>) -> bool {
    if planned.advances.len() != CONSUMED_FIELD_COUNT
        || planned.reservations.len() != CONSUMED_FIELD_COUNT
    {
        return false;
    }
    for (index, ((advance, reserve), (before_advance, before_reserve))) in planned
        .advances
        .iter()
        .zip(&planned.reservations)
        .zip(oracle.advances.iter().zip(oracle.reservations))
        .enumerate()
    {
        let charge_delta = if oracle.admitted && index == oracle.demand.slots.charge {
            oracle.increment
        } else {
            0
        };
        let reserve_delta = if oracle.admitted && Some(index) == oracle.demand.slots.meaning {
            oracle.increment
        } else {
            0
        };
        let clamp = |before: i32, delta: i128| {
            (i128::from(before) + delta).clamp(i128::from(i32::MIN), i128::from(i32::MAX))
        };
        if i128::from(advance.units()) != clamp(*before_advance, charge_delta)
            || i128::from(reserve.units()) != clamp(*before_reserve, reserve_delta)
        {
            return false;
        }
    }
    true
}

struct SharedUnitSample {
    advances: [i32; CONSUMED_FIELD_COUNT],
    reservations: [i32; CONSUMED_FIELD_COUNT],
    held_units: i64,
    demand_units: i64,
    demand: super::UnitDemand,
    metadata: ExtraMetadata,
}

fn shared_unit_sample() -> SharedUnitSample {
    let demand_units = kani::any::<i64>();
    SharedUnitSample {
        advances: [kani::any::<i32>(), kani::any::<i32>(), kani::any::<i32>()],
        reservations: [kani::any::<i32>(), kani::any::<i32>(), kani::any::<i32>()],
        held_units: kani::any::<i64>(),
        demand_units,
        demand: super::UnitDemand {
            slots: super::ConsumedExtraSlots {
                charge: kani::any::<usize>(),
                meaning: kani::any::<bool>().then_some(kani::any::<usize>()),
            },
            required: crate::axis::WideExtent::from_wide(demand_units),
        },
        metadata: ExtraMetadata {
            natural: kani::any::<i64>(),
            opened: kani::any::<usize>(),
            extra: kani::any::<i32>(),
        },
    }
}

fn shared_unit_admitted(sample: &SharedUnitSample) -> bool {
    sample.held_units >= 0
        && sample.demand_units >= 0
        && sample.demand.slots.charge < CONSUMED_FIELD_COUNT
        && sample
            .demand
            .slots
            .meaning
            .is_some_and(|tail| sample.demand.slots.charge <= tail && tail < CONSUMED_FIELD_COUNT)
}

fn shared_unit_oracle<'a>(sample: &'a SharedUnitSample, admitted: bool) -> SharedUnitOracle<'a> {
    SharedUnitOracle {
        advances: &sample.advances,
        reservations: &sample.reservations,
        demand: &sample.demand,
        increment: i128::from(sample.held_units.max(sample.demand_units))
            - i128::from(sample.held_units),
        admitted,
    }
}

fn unit_application_outcome(admitted: bool) -> Result<(), crate::ComposeError> {
    if admitted {
        Ok(())
    } else {
        Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ))
    }
}

#[kani::proof]
#[kani::unwind(8)]
fn frozen_unit_application_is_atomic_and_preserves_wide_increment_clamps() {
    use crate::axis::WideExtent;
    let sample = shared_unit_sample();
    let admitted = shared_unit_admitted(&sample);
    let mut planned = extra_fixture(sample.advances, sample.reservations, &sample.metadata);
    let mut held = WideExtent::from_wide(sample.held_units);
    let actual = super::apply_shared_unit_demand(&mut planned, &mut held, &sample.demand);
    kani::assert(
        actual == unit_application_outcome(admitted),
        "jlreq-law-assertion:frozen-unit-application-checks-all-fields-before-write",
    );
    kani::assert(
        shared_unit_fields_match(&planned, &shared_unit_oracle(&sample, admitted)),
        "jlreq-law-assertion:frozen-unit-application-keeps-atomic-native-clamps",
    );
    kani::assert(
        held == WideExtent::from_wide(if admitted {
            sample.held_units.max(sample.demand_units)
        } else {
            sample.held_units
        }) && extra_metadata_matches(&planned, &sample.metadata),
        "jlreq-law-assertion:frozen-unit-application-retains-ledger-and-metadata-on-refusal",
    );
    kani::cover!(
        admitted && shared_unit_oracle(&sample, admitted).increment > i128::from(i32::MAX),
        "jlreq-law-branch:increment-exceeds-native-width"
    );
    kani::cover!(
        admitted && sample.demand_units == sample.held_units && sample.demand_units > 0,
        "jlreq-law-branch:duplicate-is-physical-no-op"
    );
    kani::cover!(
        admitted && sample.advances.iter().any(|value| *value < 0),
        "jlreq-law-branch:negative-native-baseline"
    );
    kani::cover!(
        sample.demand.slots.charge < CONSUMED_FIELD_COUNT
            && sample
                .demand
                .slots
                .meaning
                .is_some_and(|tail| tail >= CONSUMED_FIELD_COUNT),
        "jlreq-law-branch:missing-meaning-refuses-before-charge-write"
    );
    kani::cover!(
        sample.demand.slots.meaning.is_none(),
        "jlreq-law-branch:serial-demand-refused-by-shared-unit-boundary"
    );
    kani::cover!(
        sample.held_units < 0 || sample.demand_units < 0,
        "jlreq-law-branch:negative-ledger-refused"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn staged_span_oracle(selected: i64, owner: i64, step_units: i32, pressure: i64) -> i128 {
    let lower = i128::from(i64::MIN);
    let upper = i128::from(i64::MAX);
    let charged = (i128::from(owner) + i128::from(step_units)).clamp(lower, upper);
    let end = (charged + i128::from(pressure)).clamp(lower, upper);
    (end - i128::from(selected)).clamp(lower, upper)
}

fn span_is_contained(
    source: &core::ops::Range<usize>,
    line: &core::ops::Range<usize>,
    owner: &core::ops::Range<usize>,
) -> bool {
    let Some(last) = source.end.checked_sub(1) else {
        return false;
    };
    source.start < source.end
        && line.start <= source.start
        && source.end <= line.end
        && line.start <= owner.start
        && owner.end <= line.end
        && owner.start <= last
        && last < owner.end
}

#[kani::proof]
fn consumed_source_span_preserves_validity_and_ordered_wide_geometry() {
    use crate::axis::{InlineExtent, WideExtent, WideOffset};
    let source = kani::any::<usize>()..kani::any::<usize>();
    let line = kani::any::<usize>()..kani::any::<usize>();
    let owner = kani::any::<usize>()..kani::any::<usize>();
    let selected_start = kani::any::<i64>();
    let owner_start = kani::any::<i64>();
    let advance = kani::any::<i32>();
    let pressure = kani::any::<i64>();
    let contained = span_is_contained(&source, &line, &owner);
    let admitted = contained && pressure >= 0;
    let actual = super::consumed_span_extent(&super::ConsumedSpanGeometry {
        source: &source,
        line: &line,
        owner: &owner,
        selected_start: WideOffset::from_wide(selected_start),
        owner_start: WideOffset::from_wide(owner_start),
        advance: InlineExtent::from_units(advance),
        pressure: WideExtent::from_wide(pressure),
    });
    kani::assert(
        actual.is_ok() == admitted,
        "jlreq-law-assertion:consumed-source-span-validates-source-owner-and-pressure",
    );
    match actual {
        Ok(extent) => kani::assert(
            i128::from(extent.units())
                == staged_span_oracle(selected_start, owner_start, advance, pressure),
            "jlreq-law-assertion:consumed-source-span-keeps-selected-site-and-ordered-clamps",
        ),
        Err(error) => kani::assert(
            error == crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
            "jlreq-law-assertion:consumed-source-span-retains-invalid-source-refusal",
        ),
    }
    kani::cover!(
        admitted && source.start > owner.start && selected_start > owner_start,
        "jlreq-law-branch:offset-interior-source-start"
    );
    kani::cover!(
        admitted && source.start == owner.start,
        "jlreq-law-branch:source-at-consumed-head"
    );
    kani::cover!(
        admitted && advance < 0,
        "jlreq-law-branch:negative-native-advance"
    );
    kani::cover!(
        admitted && owner_start == i64::MAX && advance > 0 && pressure == i64::MAX,
        "jlreq-law-branch:staged-positive-saturation"
    );
    kani::cover!(
        admitted
            && owner_start == i64::MIN
            && advance < 0
            && selected_start == i64::MAX
            && pressure == 0,
        "jlreq-law-branch:negative-extent-saturation"
    );
    kani::cover!(
        contained && pressure < 0,
        "jlreq-law-branch:negative-pressure-refused"
    );
    kani::cover!(!contained, "jlreq-law-branch:invalid-source-owner-refused");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn consumed_extra_slots_charge_head_and_reserve_parallel_unit_end() {
    let member = kani::any::<usize>();
    let line = kani::any::<usize>()..kani::any::<usize>();
    let unit = kani::any::<usize>()..kani::any::<usize>();
    let consumed = kani::any::<bool>().then_some(&unit);
    let admitted = line.contains(&member)
        && consumed.is_none_or(|unit| {
            !unit.is_empty()
                && line.start <= unit.start
                && unit.end <= line.end
                && unit.contains(&member)
        });
    let actual = super::consumed_extra_slots(member, &line, consumed);
    kani::assert(
        actual.is_ok() == admitted,
        "jlreq-law-assertion:consumed-extra-slots-validate-source-ownership",
    );
    match actual {
        Ok(slots) => {
            let head = consumed.map_or(member, |unit| unit.start);
            let tail = consumed
                .and_then(|unit| unit.end.checked_sub(1))
                .and_then(|last| last.checked_sub(line.start));
            kani::assert(
                slots.charge.checked_add(line.start) == Some(head) && slots.meaning == tail,
                "jlreq-law-assertion:consumed-extra-charges-head-and-reserves-unit-end",
            );
        },
        Err(error) => kani::assert(
            error == crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
            "jlreq-law-assertion:consumed-extra-invalid-source-error-retained",
        ),
    }
    kani::cover!(
        admitted && consumed.is_none(),
        "jlreq-law-branch:serial-extra"
    );
    kani::cover!(
        admitted && consumed.is_some() && member.checked_add(1) != Some(unit.end),
        "jlreq-law-branch:interior-member-reserves-unit-end"
    );
    kani::cover!(
        admitted && consumed.is_some() && member == unit.start,
        "jlreq-law-branch:head-member-reserves-unit-end"
    );
    kani::cover!(
        admitted && line.end == usize::MAX,
        "jlreq-law-branch:maximum-source-end"
    );
    kani::cover!(!admitted, "jlreq-law-branch:invalid-extra-owner");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn tabbed_jidori_boundaries_exclude_actual_consumed_unit_interiors() {
    let after = kani::any::<usize>();
    let run_end = kani::any::<usize>();
    let unit_end = kani::any::<usize>();
    let consumed_end = kani::any::<bool>().then_some(unit_end);
    let left_tab = kani::any::<bool>();
    let right_tab = kani::any::<bool>();
    let legal = kani::any::<bool>();
    let actual = super::usable_tabbed_boundary(
        after,
        run_end,
        consumed_end,
        super::TabBoundaryFlags {
            left_tab,
            right_tab,
            legal,
        },
    );
    let outside_unit = consumed_end.is_none_or(|end| !(after < end));
    kani::assert(
        actual == (after < run_end && !left_tab && !right_tab && outside_unit && legal),
        "jlreq-law-assertion:tabbed-jidori-uses-only-legal-exterior-boundaries",
    );
    kani::assert(
        consumed_end.is_none_or(|end| after >= end) || !actual,
        "jlreq-law-assertion:tabbed-jidori-never-opens-inside-consumed-unit",
    );
    kani::cover!(
        actual && consumed_end.is_none(),
        "jlreq-law-branch:serial-boundary"
    );
    kani::cover!(
        actual && consumed_end == Some(after),
        "jlreq-law-branch:unit-end-boundary"
    );
    kani::cover!(
        after < run_end
            && after < unit_end
            && legal
            && !left_tab
            && !right_tab
            && consumed_end.is_some(),
        "jlreq-law-branch:otherwise-legal-unit-interior"
    );
    kani::cover!(left_tab && !actual, "jlreq-law-branch:before-tab");
    kani::cover!(right_tab && !actual, "jlreq-law-branch:after-tab");
    kani::cover!(
        after == usize::MAX && !actual,
        "jlreq-law-branch:maximum-boundary"
    );
    kani::cover!(true, "jlreq-law-reached");
}

struct ExtraOracle<'a> {
    advances: &'a [i32; CONSUMED_FIELD_COUNT],
    reservations: &'a [i32; CONSUMED_FIELD_COUNT],
    slots: &'a super::ConsumedExtraSlots,
    added: i32,
    admitted: bool,
}

struct ExtraMetadata {
    natural: i64,
    opened: usize,
    extra: i32,
}

fn extra_fixture(
    advances: [i32; CONSUMED_FIELD_COUNT],
    reservations: [i32; CONSUMED_FIELD_COUNT],
    metadata: &ExtraMetadata,
) -> super::PlannedLine {
    use crate::axis::InlineExtent;
    super::PlannedLine {
        advances: advances.map(InlineExtent::from_units).to_vec(),
        reservations: reservations.map(InlineExtent::from_units).to_vec(),
        runs: alloc::vec![super::JidoriPlan {
            range: 0..1,
            extra_after: alloc::vec![metadata.extra],
            opened: metadata.opened,
            natural: metadata.natural,
        }],
    }
}

fn extra_metadata_matches(planned: &super::PlannedLine, metadata: &ExtraMetadata) -> bool {
    match planned.runs.as_slice() {
        [run] => {
            run.range == (0..1)
                && run.extra_after.as_slice() == [metadata.extra]
                && run.opened == metadata.opened
                && run.natural == metadata.natural
        },
        _ => false,
    }
}

fn extra_fields_match(planned: &super::PlannedLine, oracle: &ExtraOracle<'_>) -> bool {
    if planned.advances.len() != CONSUMED_FIELD_COUNT
        || planned.reservations.len() != CONSUMED_FIELD_COUNT
    {
        return false;
    }
    for (index, ((advance, reservation), (before_advance, before_reservation))) in planned
        .advances
        .iter()
        .zip(&planned.reservations)
        .zip(oracle.advances.iter().zip(oracle.reservations))
        .enumerate()
    {
        let advance_delta = if oracle.admitted && oracle.slots.charge == index {
            i64::from(oracle.added)
        } else {
            0
        };
        let reserve_delta = if oracle.admitted && oracle.slots.meaning == Some(index) {
            i64::from(oracle.added)
        } else {
            0
        };
        let expected_advance = (i64::from(*before_advance) + advance_delta)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        let expected_reservation = (i64::from(*before_reservation) + reserve_delta)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        if i64::from(advance.units()) != expected_advance
            || i64::from(reservation.units()) != expected_reservation
        {
            return false;
        }
    }
    true
}

#[kani::proof]
#[kani::unwind(8)]
fn consumed_extra_application_is_atomic_and_preserves_native_clamps() {
    use crate::axis::InlineExtent;
    let advances = [kani::any::<i32>(), kani::any::<i32>(), kani::any::<i32>()];
    let reservations = [kani::any::<i32>(), kani::any::<i32>(), kani::any::<i32>()];
    let added = kani::any::<i32>();
    let slots = super::ConsumedExtraSlots {
        charge: kani::any::<usize>(),
        meaning: kani::any::<bool>().then_some(kani::any::<usize>()),
    };
    let admitted = slots.charge < CONSUMED_FIELD_COUNT
        && slots
            .meaning
            .is_none_or(|meaning| meaning < CONSUMED_FIELD_COUNT);
    let metadata = ExtraMetadata {
        natural: kani::any::<i64>(),
        opened: kani::any::<usize>(),
        extra: kani::any::<i32>(),
    };
    let mut planned = extra_fixture(advances, reservations, &metadata);
    let actual = super::apply_consumed_extra(&mut planned, &slots, InlineExtent::from_units(added));
    let expected = if admitted {
        Ok(())
    } else {
        Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ))
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:extra-application-validates-both-destinations-before-write",
    );
    kani::assert(
        extra_fields_match(
            &planned,
            &ExtraOracle {
                advances: &advances,
                reservations: &reservations,
                slots: &slots,
                added,
                admitted,
            },
        ),
        "jlreq-law-assertion:extra-application-is-atomic-and-keeps-native-clamps",
    );
    kani::assert(
        extra_metadata_matches(&planned, &metadata),
        "jlreq-law-assertion:extra-application-retains-jidori-plan-metadata",
    );
    kani::cover!(
        admitted && slots.meaning.is_none(),
        "jlreq-law-branch:charge-only"
    );
    kani::cover!(
        admitted && slots.meaning.is_some(),
        "jlreq-law-branch:charge-and-reserve"
    );
    kani::cover!(
        slots.charge < CONSUMED_FIELD_COUNT
            && slots
                .meaning
                .is_some_and(|slot| slot >= CONSUMED_FIELD_COUNT),
        "jlreq-law-branch:missing-reservation-refuses-before-charge-write"
    );
    kani::cover!(
        slots.charge >= CONSUMED_FIELD_COUNT,
        "jlreq-law-branch:missing-charge"
    );
    kani::cover!(
        admitted && added < 0,
        "jlreq-law-branch:negative-native-extra"
    );
    kani::cover!(
        admitted && added == i32::MAX,
        "jlreq-law-branch:maximum-native-extra"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn terminal_member_correction_preserves_ordered_native_clamps() {
    use crate::axis::InlineExtent;
    let current = kani::any::<i32>();
    let baseline = kani::any::<i32>();
    let body = kani::any::<i32>();
    let outer =
        (i128::from(baseline) - i128::from(body)).clamp(i128::from(i32::MIN), i128::from(i32::MAX));
    let exact = (i128::from(current) - outer).clamp(i128::from(i32::MIN), i128::from(i32::MAX));
    let actual = super::terminal_member_advance(
        InlineExtent::from_units(current),
        InlineExtent::from_units(baseline),
        InlineExtent::from_units(body),
    );
    kani::assert(
        i128::from(actual.units()) == exact,
        "jlreq-law-assertion:jidori-terminal-correction-keeps-both-native-clamps",
    );
    kani::cover!(
        i128::from(baseline) - i128::from(body) > i128::from(i32::MAX),
        "jlreq-law-branch:terminal-outside-positive-clamp"
    );
    kani::cover!(
        i128::from(baseline) - i128::from(body) < i128::from(i32::MIN),
        "jlreq-law-branch:terminal-outside-negative-clamp"
    );
    kani::cover!(
        i128::from(current) - outer > i128::from(i32::MAX),
        "jlreq-law-branch:terminal-result-positive-clamp"
    );
    kani::cover!(
        i128::from(current) - outer < i128::from(i32::MIN),
        "jlreq-law-branch:terminal-result-negative-clamp"
    );
    kani::cover!(
        baseline == body,
        "jlreq-law-branch:terminal-no-outside-space"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn reservation_slots_separate_consumed_charge_from_source_meaning() {
    let member = kani::any::<usize>();
    let line = kani::any::<usize>()..kani::any::<usize>();
    let unit = kani::any::<usize>()..kani::any::<usize>();
    let consumed = kani::any::<bool>().then_some(&unit);
    let admitted = line.contains(&member)
        && consumed.is_none_or(|range| {
            !range.is_empty()
                && line.start <= range.start
                && range.end <= line.end
                && range.contains(&member)
        });
    let result = super::reservation_slots(member, &line, consumed);
    kani::assert(
        result.is_ok() == admitted,
        "jlreq-law-assertion:reservation-slots-refuse-invalid-ownership",
    );
    match result {
        Ok(slots) => {
            let head = consumed.map_or(member, |range| range.start);
            kani::assert(
                slots.charge.checked_add(line.start) == Some(head),
                "jlreq-law-assertion:reservation-charge-is-consumed-unit-head",
            );
            kani::assert(
                slots.meaning.checked_add(line.start) == Some(member),
                "jlreq-law-assertion:reservation-meaning-keeps-source-member",
            );
            kani::assert(
                slots.charge <= slots.meaning,
                "jlreq-law-assertion:reservation-owner-does-not-follow-member",
            );
        },
        Err(error) => kani::assert(
            error == crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
            "jlreq-law-assertion:reservation-invalid-source-error-retained",
        ),
    }
    kani::cover!(
        admitted && consumed.is_none(),
        "jlreq-law-branch:serial-slot"
    );
    kani::cover!(
        admitted && consumed.is_some() && member == unit.start,
        "jlreq-law-branch:unit-head-slot"
    );
    kani::cover!(
        admitted && consumed.is_some() && member > unit.start,
        "jlreq-law-branch:unit-tail-meaning"
    );
    kani::cover!(
        !admitted && line.is_empty(),
        "jlreq-law-branch:invalid-line"
    );
    kani::cover!(
        !admitted && consumed.is_some() && unit.is_empty(),
        "jlreq-law-branch:invalid-unit"
    );
    kani::cover!(
        !admitted && member == usize::MAX,
        "jlreq-law-branch:maximum-member"
    );
    kani::cover!(
        admitted && line.end == usize::MAX,
        "jlreq-law-branch:maximum-line-end"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn extent_growth(equation: TailEquation, influence: TailInfluence, tail: u128) -> u128 {
    let floor = tail.checked_sub(u128::from(equation.gap)).unwrap_or(0);
    match influence {
        TailInfluence::Outside => tail,
        TailInfluence::Whole => floor,
        TailInfluence::Half => {
            floor.max((tail >> 1) + if equation.odd_field { 0 } else { tail & 1 })
        },
    }
}

#[kani::proof]
fn reserved_tail_preserves_extent_and_minimizes_tab_advance() {
    let influence = if kani::any::<bool>() {
        TailInfluence::Outside
    } else if kani::any::<bool>() {
        TailInfluence::Whole
    } else {
        TailInfluence::Half
    };
    let equation = TailEquation {
        shortfall: kani::any(),
        gap: kani::any(),
        odd_field: kani::any(),
    };
    let result = tail_reservation(equation, influence);
    kani::assert(
        result <= u128::from(u64::MAX) * 2,
        "jlreq-law-assertion:tail-stays-within-two-wide-extents",
    );
    let actual = extent_growth(equation, influence, result);
    kani::assert(
        actual == u128::from(equation.shortfall),
        "jlreq-law-assertion:reserved-tail-reaches-exact-required-extent",
    );
    kani::assert(
        equation.shortfall > 0 || result == 0,
        "jlreq-law-assertion:zero-surplus-preserves-natural-placement",
    );
    let alternative = kani::any::<u128>();
    if equation.shortfall > 0 && extent_growth(equation, influence, alternative) == actual {
        kani::assert(
            result >= alternative,
            "jlreq-law-assertion:reserved-tail-selects-minimum-tab-advance",
        );
    }
    kani::cover!(
        equation.shortfall == 0,
        "jlreq-law-branch:no-natural-shortfall"
    );
    kani::cover!(
        equation.shortfall > 0
            && result == u128::from(equation.shortfall) + u128::from(equation.gap),
        "jlreq-law-branch:alignment-clamps-at-zero"
    );
    kani::cover!(
        matches!(influence, TailInfluence::Outside),
        "jlreq-law-branch:reservation-outside-field"
    );
    kani::cover!(
        matches!(influence, TailInfluence::Whole),
        "jlreq-law-branch:reservation-inside-whole-alignment"
    );
    kani::cover!(
        matches!(influence, TailInfluence::Half),
        "jlreq-law-branch:reservation-inside-center-alignment"
    );
    kani::cover!(true, "jlreq-law-reached");
}
