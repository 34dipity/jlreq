// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::cmp::Ordering;

use crate::axis::{Inline, WideExtent, WideOffset};
use crate::limits::{ComposeError, InvariantId};

use super::{
    PressureSite, Repair, RubyBodyInterval, RubyEnclosure, apply_pressure, checked_pressure,
    join_pressure_demand, join_repairs, retained_space, ruby_enclosure,
};

const REPAIR_COUNT: usize = 3;
const PRESSURE_CELLS: usize = 2;
const ONE_PARTITION: usize = 1;
const TWO_DISTINCT_KEYS: usize = 2;
const LARGEST_NEGATIVE_DEMAND: i64 = -1;

const fn wide(value: i64) -> WideExtent<Inline> {
    WideExtent::from_wide(value)
}

fn arbitrary_site() -> PressureSite {
    if kani::any::<bool>() {
        PressureSite::Leading
    } else {
        PressureSite::After {
            head: kani::any(),
            tail: kani::any(),
        }
    }
}

#[kani::proof]
fn pressure_demand_join_is_the_nonnegative_maximum() {
    let first = kani::any::<i64>();
    let second = kani::any::<i64>();
    let third = kani::any::<i64>();
    let actual = join_pressure_demand(wide(first), wide(second));
    let expected = if first < 0 || second < 0 {
        Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid))
    } else {
        Ok(wide(first.max(second)))
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:pressure-join-exact-validity-and-max",
    );
    kani::assert(
        actual == join_pressure_demand(wide(second), wide(first)),
        "jlreq-law-assertion:pressure-join-commutative-including-refusals",
    );
    let repeated = join_pressure_demand(wide(first), wide(first));
    kani::assert(
        repeated
            == if first < 0 {
                Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid))
            } else {
                Ok(wide(first))
            },
        "jlreq-law-assertion:pressure-join-idempotent-on-admitted-values",
    );
    let left = actual.and_then(|joined| join_pressure_demand(joined, wide(third)));
    let right = join_pressure_demand(wide(second), wide(third))
        .and_then(|joined| join_pressure_demand(wide(first), joined));
    kani::assert(
        left == right,
        "jlreq-law-assertion:pressure-join-associative-including-refusals",
    );
    kani::cover!(
        first < 0 || second < 0,
        "jlreq-law-branch:negative-demand-refused"
    );
    kani::cover!(first == 0 && second == 0, "jlreq-law-branch:zero-demand");
    kani::cover!(
        first > 0 && first < second,
        "jlreq-law-branch:larger-new-demand"
    );
    kani::cover!(
        first > second && second >= 0,
        "jlreq-law-branch:existing-demand-retained"
    );
    kani::cover!(
        first == i64::MAX && second == i64::MAX,
        "jlreq-law-branch:maximum-demand-not-added"
    );
    kani::cover!(true, "jlreq-law-reached");
}

type Demand = (PressureSite, i64);

fn repair((site, amount): Demand) -> Repair {
    Repair {
        site,
        amount: wide(amount),
    }
}

fn repair_vector([first, second, third]: [Demand; REPAIR_COUNT]) -> alloc::vec::Vec<Repair> {
    alloc::vec![repair(first), repair(second), repair(third)]
}

fn expected_demand(
    demands: &[Demand; REPAIR_COUNT],
    query: PressureSite,
) -> Option<WideExtent<Inline>> {
    demands
        .iter()
        .filter(|(site, amount)| *site == query && *amount > 0)
        .map(|(_, amount)| wide(*amount))
        .max()
}

fn arbitrary_demands() -> [Demand; REPAIR_COUNT] {
    [
        (arbitrary_site(), kani::any::<i64>()),
        (arbitrary_site(), kani::any::<i64>()),
        (arbitrary_site(), kani::any::<i64>()),
    ]
}

const fn negative_amount(value: i64) -> i64 {
    value | i64::MIN
}

const fn nonnegative_amount(value: i64) -> i64 {
    value & i64::MAX
}

#[kani::proof]
fn signed_demand_generators_cover_every_native_value_in_their_domains() {
    let value = kani::any::<i64>();
    let negative = negative_amount(value);
    let nonnegative = nonnegative_amount(value);
    kani::assert(
        negative < 0 && nonnegative >= 0,
        "jlreq-law-assertion:sign-generators-only-admit-their-stated-domains",
    );
    kani::assert(
        (value >= 0 || negative == value) && (value < 0 || nonnegative == value),
        "jlreq-law-assertion:sign-generators-fix-every-admitted-value",
    );
    kani::cover!(
        negative == i64::MIN,
        "jlreq-law-branch:minimum-negative-demand-generated"
    );
    kani::cover!(
        negative == LARGEST_NEGATIVE_DEMAND,
        "jlreq-law-branch:last-negative-demand-generated"
    );
    kani::cover!(nonnegative == 0, "jlreq-law-branch:zero-demand-generated");
    kani::cover!(
        nonnegative == i64::MAX,
        "jlreq-law-branch:maximum-demand-generated"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[derive(Clone, Copy)]
enum RepairPartition {
    FirstNegative,
    SecondNegative,
    ThirdNegative,
    EqualSites,
    FirstTwoEqual,
    OuterEqual,
    LastTwoEqual,
    DistinctSites,
}

fn demands_admitted([first, second, third]: &[Demand; REPAIR_COUNT]) -> bool {
    first.1 >= 0 && second.1 >= 0 && third.1 >= 0
}

fn in_partition(demands: &[Demand; REPAIR_COUNT], partition: RepairPartition) -> bool {
    let [first, second, third] = *demands;
    let admitted = demands_admitted(demands);
    match partition {
        RepairPartition::FirstNegative => first.1 < 0,
        RepairPartition::SecondNegative => first.1 >= 0 && second.1 < 0,
        RepairPartition::ThirdNegative => first.1 >= 0 && second.1 >= 0 && third.1 < 0,
        RepairPartition::EqualSites => admitted && first.0 == second.0 && second.0 == third.0,
        RepairPartition::FirstTwoEqual => admitted && first.0 == second.0 && first.0 != third.0,
        RepairPartition::OuterEqual => admitted && first.0 == third.0 && first.0 != second.0,
        RepairPartition::LastTwoEqual => admitted && second.0 == third.0 && first.0 != second.0,
        RepairPartition::DistinctSites => {
            admitted && first.0 != second.0 && first.0 != third.0 && second.0 != third.0
        },
    }
}

fn partition_count(demands: &[Demand; REPAIR_COUNT]) -> usize {
    usize::from(in_partition(demands, RepairPartition::FirstNegative))
        + usize::from(in_partition(demands, RepairPartition::SecondNegative))
        + usize::from(in_partition(demands, RepairPartition::ThirdNegative))
        + usize::from(in_partition(demands, RepairPartition::EqualSites))
        + usize::from(in_partition(demands, RepairPartition::FirstTwoEqual))
        + usize::from(in_partition(demands, RepairPartition::OuterEqual))
        + usize::from(in_partition(demands, RepairPartition::LastTwoEqual))
        + usize::from(in_partition(demands, RepairPartition::DistinctSites))
}

fn positive_source_keys([first, second, third]: &[Demand; REPAIR_COUNT]) -> usize {
    let first_positive = first.1 > 0;
    let second_positive = second.1 > 0 && !(first_positive && first.0 == second.0);
    let third_positive = third.1 > 0
        && !(first_positive && first.0 == third.0)
        && !(second.1 > 0 && second.0 == third.0);
    usize::from(first_positive) + usize::from(second_positive) + usize::from(third_positive)
}

/// Strict order and exact cardinality exclude duplicate, missing, and extra sites.
fn exact_demands(demands: &[Demand; REPAIR_COUNT], joined: &[Repair]) -> bool {
    let present = |item: &Repair| expected_demand(demands, item.site) == Some(item.amount);
    joined.len() == positive_source_keys(demands)
        && match joined {
            [] => true,
            [a] => present(a),
            [a, b] => a.site < b.site && present(a) && present(b),
            [a, b, c] => {
                a.site < b.site && b.site < c.site && present(a) && present(b) && present(c)
            },
            _ => false,
        }
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repair_partitions_are_exhaustive_and_keep_the_oracle_permutations() {
    let demands = arbitrary_demands();
    let [first, second, third] = demands;
    let query = arbitrary_site();
    let expected = expected_demand(&demands, query);
    let swapped = [second, first, third];
    let rotated = [second, third, first];
    kani::assert(
        partition_count(&demands) == ONE_PARTITION,
        "jlreq-law-assertion:three-repair-partitions-exactly-cover-native-inputs",
    );
    kani::assert(
        expected == expected_demand(&swapped, query)
            && expected == expected_demand(&rotated, query)
            && demands_admitted(&demands) == demands_admitted(&swapped)
            && demands_admitted(&demands) == demands_admitted(&rotated),
        "jlreq-law-assertion:three-demands-oracle-permutation-generators-preserve-contract",
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::FirstNegative),
        "jlreq-law-branch:first-negative-partition"
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::SecondNegative),
        "jlreq-law-branch:second-negative-partition"
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::ThirdNegative),
        "jlreq-law-branch:third-negative-partition"
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::EqualSites),
        "jlreq-law-branch:all-equal-partition"
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::FirstTwoEqual),
        "jlreq-law-branch:first-two-equal-partition"
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::OuterEqual),
        "jlreq-law-branch:outer-equal-partition"
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::LastTwoEqual),
        "jlreq-law-branch:last-two-equal-partition"
    );
    kani::cover!(
        in_partition(&demands, RepairPartition::DistinctSites),
        "jlreq-law-branch:all-distinct-partition"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn after_slots(site: PressureSite) -> Option<(usize, usize)> {
    match site {
        PressureSite::Leading => None,
        PressureSite::After { head, tail } => Some((head, tail)),
    }
}

fn expected_site_order(left: PressureSite, right: PressureSite) -> Ordering {
    match (after_slots(left), after_slots(right)) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some((first_head, first_tail)), Some((second_head, second_tail))) => {
            if first_head < second_head || (first_head == second_head && first_tail < second_tail) {
                Ordering::Less
            } else if first_head == second_head && first_tail == second_tail {
                Ordering::Equal
            } else {
                Ordering::Greater
            }
        },
    }
}

#[kani::proof]
fn complete_pressure_site_equality_and_order_match_every_native_component() {
    let left = arbitrary_site();
    let right = arbitrary_site();
    let expected = expected_site_order(left, right);
    let actual = left.cmp(&right);
    let afters = after_slots(left).zip(after_slots(right));
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:complete-site-order-is-native-lexicographic",
    );
    kani::assert(
        (left == right) == (expected == Ordering::Equal),
        "jlreq-law-assertion:complete-site-equality-matches-both-components",
    );
    kani::assert(
        (left == right) == (actual == Ordering::Equal),
        "jlreq-law-assertion:complete-site-eq-and-ord-agree",
    );
    kani::cover!(
        matches!(
            (left, right),
            (PressureSite::Leading, PressureSite::Leading)
        ),
        "jlreq-law-branch:both-leading-sites"
    );
    kani::cover!(
        matches!(
            (left, right),
            (PressureSite::Leading, PressureSite::After { .. })
        ),
        "jlreq-law-branch:leading-before-after-site"
    );
    kani::cover!(
        matches!(
            (left, right),
            (PressureSite::After { .. }, PressureSite::Leading)
        ),
        "jlreq-law-branch:after-site-after-leading"
    );
    kani::cover!(
        afters.is_some_and(|(first, second)| first == second),
        "jlreq-law-branch:both-after-components-equal"
    );
    kani::cover!(
        afters.is_some_and(|(first, second)| first.0 == second.0 && first.1 != second.1),
        "jlreq-law-branch:equal-head-distinct-tail"
    );
    kani::cover!(
        afters.is_some_and(|(first, second)| first.0 != second.0 && first.1 == second.1),
        "jlreq-law-branch:distinct-head-equal-tail"
    );
    kani::cover!(
        afters.is_some_and(|(first, second)| first.0 != second.0 && first.1 != second.1),
        "jlreq-law-branch:both-after-components-distinct"
    );
    kani::cover!(
        afters.is_some_and(|(first, _)| first.0 == usize::MAX && first.1 == 0),
        "jlreq-law-branch:maximum-and-reversed-slots-admitted"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_refuse_the_first_negative_demand() {
    let [(site, amount), second, third] = arbitrary_demands();
    let demands = [(site, negative_amount(amount)), second, third];
    let actual = join_repairs(repair_vector(demands));
    let refused = actual
        .as_ref()
        .is_err_and(|error| *error == ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    kani::assert(
        refused,
        "jlreq-law-assertion:first-negative-repair-has-exact-refusal",
    );
    kani::cover!(refused, "jlreq-law-branch:first-negative-refusal-reached");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_refuse_the_second_negative_demand() {
    let demands = arbitrary_demands();
    kani::assume(in_partition(&demands, RepairPartition::SecondNegative));
    let actual = join_repairs(repair_vector(demands));
    let refused = actual
        .as_ref()
        .is_err_and(|error| *error == ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    kani::assert(
        refused,
        "jlreq-law-assertion:second-negative-repair-has-exact-refusal",
    );
    kani::cover!(refused, "jlreq-law-branch:second-negative-refusal-reached");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_refuse_the_third_negative_demand() {
    let demands = arbitrary_demands();
    kani::assume(in_partition(&demands, RepairPartition::ThirdNegative));
    let actual = join_repairs(repair_vector(demands));
    let refused = actual
        .as_ref()
        .is_err_and(|error| *error == ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    kani::assert(
        refused,
        "jlreq-law-assertion:third-negative-repair-has-exact-refusal",
    );
    kani::cover!(refused, "jlreq-law-branch:third-negative-refusal-reached");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_join_equal_sites_by_the_exact_positive_maximum() {
    let demands = arbitrary_demands();
    let [first, second, third] = demands;
    kani::assume(in_partition(&demands, RepairPartition::EqualSites));
    let actual = join_repairs(repair_vector(demands));
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| exact_demands(&demands, joined)),
        "jlreq-law-assertion:equal-sites-have-exact-maxima-and-cardinality",
    );
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| joined.len() <= REPAIR_COUNT),
        "jlreq-law-assertion:equal-sites-stay-within-source-cardinality",
    );
    kani::cover!(
        first.1 > 0 && second.1 > first.1,
        "jlreq-law-branch:duplicate-key-keeps-greater-demand"
    );
    kani::cover!(
        first.1 == 0 && second.1 == 0 && third.1 == 0,
        "jlreq-law-branch:all-zero-demands-omit-map-entries"
    );
    kani::cover!(
        first.1 == i64::MAX && second.1 == i64::MAX,
        "jlreq-law-branch:maximum-duplicate-demand-not-added"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_join_the_first_two_equal_sites_exactly() {
    let demands = arbitrary_demands();
    kani::assume(in_partition(&demands, RepairPartition::FirstTwoEqual));
    let actual = join_repairs(repair_vector(demands));
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| exact_demands(&demands, joined)),
        "jlreq-law-assertion:first-two-equal-sites-have-exact-maxima-and-cardinality",
    );
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| joined.len() <= REPAIR_COUNT),
        "jlreq-law-assertion:first-two-equal-sites-stay-within-source-cardinality",
    );
    kani::cover!(
        positive_source_keys(&demands) == TWO_DISTINCT_KEYS,
        "jlreq-law-branch:first-two-equal-sites-retain-both-positive-keys"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_join_the_outer_equal_sites_exactly() {
    let demands = arbitrary_demands();
    let [first, _, third] = demands;
    kani::assume(in_partition(&demands, RepairPartition::OuterEqual));
    let actual = join_repairs(repair_vector(demands));
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| exact_demands(&demands, joined)),
        "jlreq-law-assertion:outer-equal-sites-have-exact-maxima-and-cardinality",
    );
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| joined.len() <= REPAIR_COUNT),
        "jlreq-law-assertion:outer-equal-sites-stay-within-source-cardinality",
    );
    kani::cover!(
        first.1 == 0 && third.1 > 0,
        "jlreq-law-branch:outer-duplicate-zero-before-positive-demand"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_join_the_last_two_equal_sites_exactly() {
    let demands = arbitrary_demands();
    let [_, second, third] = demands;
    kani::assume(in_partition(&demands, RepairPartition::LastTwoEqual));
    let actual = join_repairs(repair_vector(demands));
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| exact_demands(&demands, joined)),
        "jlreq-law-assertion:last-two-equal-sites-have-exact-maxima-and-cardinality",
    );
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| joined.len() <= REPAIR_COUNT),
        "jlreq-law-assertion:last-two-equal-sites-stay-within-source-cardinality",
    );
    kani::cover!(
        second.1 == 0 && third.1 > 0,
        "jlreq-law-branch:last-duplicate-zero-before-positive-demand"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn three_repairs_join_distinct_complete_sites_exactly() {
    let demands = arbitrary_demands();
    let [first, second, third] = demands;
    kani::assume(in_partition(&demands, RepairPartition::DistinctSites));
    let actual = join_repairs(repair_vector(demands));
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| exact_demands(&demands, joined)),
        "jlreq-law-assertion:distinct-sites-have-exact-maxima-and-cardinality",
    );
    kani::assert(
        actual
            .as_ref()
            .is_ok_and(|joined| joined.len() <= REPAIR_COUNT),
        "jlreq-law-assertion:distinct-sites-stay-within-source-cardinality",
    );
    kani::cover!(
        first.1 > 0 && second.1 > 0 && third.1 > 0,
        "jlreq-law-branch:three-independent-demand-sites"
    );
    kani::cover!(
        after_slots(first.0)
            .zip(after_slots(second.0))
            .is_some_and(|(left, right)| left.0 == right.0 && left.1 != right.1)
            && first.1 > 0
            && second.1 > 0,
        "jlreq-law-branch:same-head-distinct-meaning-tail"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PressureState {
    leading: WideExtent<Inline>,
    charges: [WideExtent<Inline>; PRESSURE_CELLS],
    reservations: [WideExtent<Inline>; PRESSURE_CELLS],
}

fn independent_growth(
    old: WideExtent<Inline>,
    amount: i64,
) -> Result<WideExtent<Inline>, ComposeError> {
    if old.units() < 0 || amount < 0 {
        return Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    }
    i64::try_from(i128::from(old.units()) + i128::from(amount))
        .map(wide)
        .map_err(|_| ComposeError::invariant(InvariantId::InlineReservationOverflow))
}

fn expected_application(
    state: &mut PressureState,
    lengths: (usize, usize),
    demand: Demand,
) -> Result<(), ComposeError> {
    let (site, amount) = demand;
    if amount < 0 {
        return Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    }
    match site {
        PressureSite::Leading => state.leading = independent_growth(state.leading, amount)?,
        PressureSite::After { head, tail } => {
            if head > tail || head >= lengths.0 || tail >= lengths.1 {
                return Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid));
            }
            let (Some(charge), Some(reservation)) = (
                state.charges.get_mut(head),
                state.reservations.get_mut(tail),
            ) else {
                return Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid));
            };
            let next_charge = independent_growth(*charge, amount)?;
            let next_reservation = independent_growth(*reservation, amount)?;
            *charge = next_charge;
            *reservation = next_reservation;
        },
    }
    Ok(())
}

fn second_growth_fails(
    state: &PressureState,
    lengths: (usize, usize),
    (site, amount): Demand,
) -> bool {
    let PressureSite::After { head, tail } = site else {
        return false;
    };
    head <= tail
        && head < lengths.0
        && tail < lengths.1
        && amount > 0
        && state
            .charges
            .get(head)
            .is_some_and(|charge| independent_growth(*charge, amount).is_ok())
        && state
            .reservations
            .get(tail)
            .is_some_and(|reservation| independent_growth(*reservation, amount).is_err())
}

#[kani::proof]
#[kani::unwind(4)]
fn two_cell_pressure_application_preserves_atomicity_and_frames() {
    let original = PressureState {
        leading: wide(kani::any()),
        charges: [wide(kani::any()), wide(kani::any())],
        reservations: [wide(kani::any()), wide(kani::any())],
    };
    let charge_count = usize::from(kani::any::<bool>()) + usize::from(kani::any::<bool>());
    let reservation_count = usize::from(kani::any::<bool>()) + usize::from(kani::any::<bool>());
    let demand = (arbitrary_site(), kani::any::<i64>());
    let mut actual_state = original;
    let mut expected_state = original;
    let (charges, _) = actual_state.charges.split_at_mut(charge_count);
    let (reservations, _) = actual_state.reservations.split_at_mut(reservation_count);
    let actual = apply_pressure(
        &mut actual_state.leading,
        charges,
        reservations,
        &repair(demand),
    );
    let expected = expected_application(
        &mut expected_state,
        (charge_count, reservation_count),
        demand,
    );
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:two-cell-pressure-exact-result-and-error-precedence",
    );
    kani::assert(
        actual_state == expected_state,
        "jlreq-law-assertion:two-cell-pressure-exact-growth-and-untouched-frame",
    );
    kani::assert(
        actual.is_ok() || actual_state == original,
        "jlreq-law-assertion:two-cell-pressure-refusal-is-atomic",
    );
    kani::cover!(
        actual.is_ok() && demand.1 > 0 && matches!(demand.0, PressureSite::Leading),
        "jlreq-law-branch:leading-pressure-growth"
    );
    kani::cover!(
        actual.is_ok()
            && demand.1 > 0
            && matches!(demand.0, PressureSite::After {head, tail} if head < tail),
        "jlreq-law-branch:distinct-charge-and-meaning-slots"
    );
    kani::cover!(
        actual.is_ok() && demand.1 == 0,
        "jlreq-law-branch:zero-application-preserves-state"
    );
    kani::cover!(
        charge_count == 0 && matches!(demand.0, PressureSite::After { .. }),
        "jlreq-law-branch:missing-charge-slot"
    );
    kani::cover!(
        reservation_count == 0 && matches!(demand.0, PressureSite::After { .. }),
        "jlreq-law-branch:missing-reservation-slot"
    );
    kani::cover!(
        matches!(demand.0, PressureSite::After {head, tail} if head > tail),
        "jlreq-law-branch:reversed-pressure-slots"
    );
    kani::cover!(demand.1 < 0, "jlreq-law-branch:negative-application-demand");
    kani::cover!(
        actual
            == Err(ComposeError::invariant(
                InvariantId::InlineReservationOverflow
            )),
        "jlreq-law-branch:application-wide-overflow"
    );
    kani::cover!(
        actual.is_err()
            && expected_state == original
            && second_growth_fails(&original, (charge_count, reservation_count), demand),
        "jlreq-law-branch:second-growth-refusal-keeps-first-slot"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn joint_clearance_and_pressure_keep_native_bounds_and_refusals() {
    let old = kani::any::<i64>();
    let amount = kani::any::<i64>();
    let sum = i128::from(old) + i128::from(amount);
    let wide_sum = WideExtent::<Inline>::from_wide(old)
        .checked_add(WideExtent::from_wide(amount))
        .map(WideExtent::units);
    let expected_sum = match i64::try_from(sum) {
        Ok(value) => Some(value),
        Err(_) => None,
    };
    kani::assert(
        wide_sum == expected_sum,
        "jlreq-law-assertion:joint-wide-sum-is-exact-or-unrepresentable",
    );
    let actual = checked_pressure(WideExtent::from_wide(old), WideExtent::from_wide(amount));
    let expected = if old < 0 || amount < 0 {
        Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid))
    } else if sum > i128::from(i64::MAX) {
        Err(ComposeError::invariant(
            InvariantId::InlineReservationOverflow,
        ))
    } else {
        i64::try_from(sum)
            .map(WideExtent::<Inline>::from_wide)
            .map_err(|_| ComposeError::invariant(InvariantId::InlineReservationOverflow))
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:joint-pressure-exact-nonnegative-or-typed-refusal",
    );
    let nominal = kani::any::<i32>();
    let gap = kani::any::<i64>();
    let kept = retained_space(nominal, WideExtent::from_wide(gap));
    let wanted = i128::from(nominal).max(0).min(i128::from(gap).max(0));
    kani::assert(
        i128::from(kept.units()) == wanted,
        "jlreq-law-assertion:joint-spacing-retains-only-existing-nominal-space",
    );
    let start = kani::any::<i64>();
    let end = kani::any::<i64>();
    let minimum = kani::any::<i64>();
    let maximum = kani::any::<i64>();
    let reading = RubyBodyInterval {
        start: WideOffset::from_wide(start),
        end: WideOffset::from_wide(end),
    };
    let limits = RubyBodyInterval {
        start: WideOffset::from_wide(minimum),
        end: WideOffset::from_wide(maximum),
    };
    let leading = (i128::from(minimum) - i128::from(start)).clamp(0, i128::from(i64::MAX));
    let trailing = (i128::from(end) - i128::from(maximum)).clamp(0, i128::from(i64::MAX));
    match ruby_enclosure(reading, limits) {
        RubyEnclosure::Enclosed => kani::assert(
            start >= minimum && end <= maximum,
            "jlreq-law-assertion:joint-ready-enclosure-satisfies-both-actual-limits",
        ),
        RubyEnclosure::Clearance {
            leading: before,
            trailing: after,
        } => kani::assert(
            i128::from(before.units()) == leading
                && i128::from(after.units()) == trailing
                && (leading > 0 || trailing > 0),
            "jlreq-law-assertion:joint-clearance-is-exact-positive-native-deficit",
        ),
    }
    kani::cover!(
        old >= 0 && amount > 0 && sum <= i128::from(i64::MAX),
        "jlreq-law-branch:joint-positive-pressure"
    );
    kani::cover!(
        old < 0 || amount < 0,
        "jlreq-law-branch:joint-invalid-pressure"
    );
    kani::cover!(
        old >= 0 && amount >= 0 && sum > i128::from(i64::MAX),
        "jlreq-law-branch:joint-pressure-overflow"
    );
    kani::cover!(
        gap > i64::from(i32::MAX) && nominal > 0,
        "jlreq-law-branch:joint-wide-retained-space"
    );
    kani::cover!(
        start >= minimum && end <= maximum,
        "jlreq-law-branch:joint-enclosed"
    );
    kani::cover!(
        leading > 0 && trailing > 0,
        "jlreq-law-branch:joint-both-clearances"
    );
    kani::cover!(
        leading == i128::from(i64::MAX),
        "jlreq-law-branch:joint-wide-deficit-clamp"
    );
    kani::cover!(true, "jlreq-law-reached");
}
