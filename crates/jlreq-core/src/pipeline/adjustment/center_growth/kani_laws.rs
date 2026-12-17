// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::{Inline, InlineExtent, WideExtent, WideOffset};
use crate::paragraph::TabAlignment;
use crate::pipeline::placement::{
    advance_line_unit, field_anchor_offset, field_content_extent,
    resolved_tab_advance_with_pressure,
};

use super::CenterGrowth;

const EXPECTED_GAIN_SCALE: i128 = 2;
const MINIMUM_POSITIVE_GAIN: i64 = 1;
const HALF_DENOMINATOR: i64 = 2;
const EVEN_FIELD_PARITY: i64 = 0;
const ODD_FIELD_PARITY: i64 = 1;
const EXPECTED_PARTITION_MEMBERS: u8 = 1;

#[kani::proof]
#[kani::solver(minisat)]
fn positive_finite_tab_frame_normalization_preserves_origin_for_every_signed_target() {
    let cursor_amount = kani::any::<i32>();
    let charge_amount = kani::any::<i32>();
    let reservation_amount = kani::any::<i32>();
    let target_amount = kani::any::<i32>();
    kani::assume(cursor_amount >= 0 && charge_amount >= 0 && reservation_amount >= 0);
    let floor_amount =
        i64::from(cursor_amount) + i64::from(charge_amount) + i64::from(reservation_amount);
    kani::assume(floor_amount <= i64::from(i32::MAX));
    let cursor = WideOffset::from_wide(i64::from(cursor_amount));
    let charge = WideExtent::from_wide(i64::from(charge_amount));
    let reservation = WideExtent::from_wide(i64::from(reservation_amount)).narrow();
    let target = WideOffset::from_wide(i64::from(target_amount));
    let tab = resolved_tab_advance_with_pressure(cursor, target, reservation, charge);
    let origin = advance_line_unit(cursor, tab, charge, WideExtent::zero());
    let floor_point = WideOffset::from_wide(floor_amount);
    let normalized_tab = resolved_tab_advance_with_pressure(
        floor_point,
        target,
        InlineExtent::zero(),
        WideExtent::zero(),
    );
    let normalized_origin = advance_line_unit(
        floor_point,
        normalized_tab,
        WideExtent::zero(),
        WideExtent::zero(),
    );
    kani::assert(
        origin == WideOffset::from_wide(floor_amount.max(i64::from(target_amount))),
        "jlreq-law-assertion:positive-finite-tab-origin-is-exactly-the-floor-or-signed-target",
    );
    kani::assert(
        normalized_origin == origin,
        "jlreq-law-assertion:positive-finite-frame-normalization-preserves-origin-at-the-fixed-target",
    );
    kani::cover!(
        target_amount == i32::MIN,
        "jlreq-law-branch:positive-finite-frame-admits-the-minimum-signed-target"
    );
    kani::cover!(
        target_amount == i32::MAX,
        "jlreq-law-branch:positive-finite-frame-admits-the-maximum-signed-target"
    );
    kani::cover!(
        floor_amount == i64::from(i32::MAX),
        "jlreq-law-branch:positive-finite-frame-admits-the-maximum-finite-floor"
    );
    kani::cover!(
        i64::from(target_amount) < floor_amount,
        "jlreq-law-branch:positive-finite-tab-origin-is-held-at-the-floor"
    );
    kani::cover!(
        i64::from(target_amount) > floor_amount,
        "jlreq-law-branch:positive-finite-tab-origin-attains-the-target-above-the-floor"
    );
    kani::cover!(
        tab != normalized_tab,
        "jlreq-law-branch:equal-normalized-origins-can-have-distinct-tab-advances"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn native_representative_center_end_matches_its_exact_integer_model() {
    let cursor_amount = kani::any::<i32>();
    let stop_amount = kani::any::<i32>();
    let content_amount = kani::any::<i32>();
    let terminal_reservation = kani::any::<i32>();
    let terminal_meaning = kani::any::<i32>();
    kani::assume(
        cursor_amount >= 0
            && content_amount >= 0
            && terminal_reservation >= 0
            && terminal_meaning >= 0,
    );
    let field = CenterField {
        cursor: WideOffset::from_wide(i64::from(cursor_amount)),
        stop: WideOffset::from_wide(i64::from(stop_amount)),
        anchor_extent: WideExtent::from_wide(i64::from(content_amount)),
        reservation: InlineExtent::zero(),
        charge: WideExtent::zero(),
        terminal_reservation: WideExtent::from_wide(i64::from(terminal_reservation)).narrow(),
        terminal_meaning: WideExtent::from_wide(i64::from(terminal_meaning)),
    };
    let expected_target = i64::from(stop_amount) - i64::from(content_amount) / HALF_DENOMINATOR;
    let expected_origin = i64::from(cursor_amount).max(expected_target);
    let actual_target = field.target(field.anchor_extent);
    let actual_origin = field.origin(field.anchor_extent);
    let actual_end = field.end_from(actual_origin, field.anchor_extent);
    kani::assert(
        actual_target == WideOffset::from_wide(expected_target),
        "jlreq-law-assertion:representative-center-source-target-matches-the-positive-content-integer-model",
    );
    kani::assert(
        actual_origin == WideOffset::from_wide(expected_origin),
        "jlreq-law-assertion:representative-center-source-origin-is-the-exact-floor-or-target",
    );
    kani::assert(
        actual_end
            == WideOffset::from_wide(
                expected_origin
                    + i64::from(content_amount)
                    + i64::from(terminal_reservation)
                    + i64::from(terminal_meaning),
            ),
        "jlreq-law-assertion:representative-center-source-end-is-the-exact-integer-model-with-both-exclusions",
    );
    kani::cover!(
        actual_origin == actual_target && actual_target > field.cursor,
        "jlreq-law-branch:representative-end-model-covers-the-attained-positive-target"
    );
    kani::cover!(
        actual_origin > actual_target,
        "jlreq-law-branch:representative-end-model-covers-the-tab-distance-floor"
    );
    kani::cover!(
        stop_amount == i32::MIN,
        "jlreq-law-branch:representative-end-model-covers-the-minimum-signed-stop"
    );
    kani::cover!(
        cursor_amount == i32::MAX
            && stop_amount == i32::MAX
            && content_amount == i32::MAX
            && terminal_reservation == i32::MAX
            && terminal_meaning == i32::MAX,
        "jlreq-law-branch:representative-end-model-covers-every-maximum-positive-native-component"
    );
    kani::cover!(
        i64::from(content_amount) % HALF_DENOMINATOR == ODD_FIELD_PARITY,
        "jlreq-law-branch:representative-end-model-keeps-positive-odd-content-truncation"
    );
    kani::cover!(
        content_amount == 0,
        "jlreq-law-branch:representative-end-model-covers-zero-content"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn native_positive_center_frame_floor_and_gap_match_the_exact_integer_model() {
    let cursor_amount = kani::any::<i32>();
    let charge_amount = kani::any::<i32>();
    let reservation_amount = kani::any::<i32>();
    let content_amount = kani::any::<i32>();
    let stop_amount = kani::any::<i32>();
    kani::assume(
        cursor_amount >= 0 && charge_amount >= 0 && reservation_amount >= 0 && content_amount >= 0,
    );
    let expected_floor =
        i64::from(cursor_amount) + i64::from(charge_amount) + i64::from(reservation_amount);
    kani::assume(expected_floor <= i64::from(i32::MAX));
    let expected_gap =
        i64::from(stop_amount) - i64::from(content_amount) / HALF_DENOMINATOR - expected_floor;
    let field = CenterField {
        cursor: WideOffset::from_wide(i64::from(cursor_amount)),
        stop: WideOffset::from_wide(i64::from(stop_amount)),
        anchor_extent: WideExtent::from_wide(i64::from(content_amount)),
        reservation: WideExtent::from_wide(i64::from(reservation_amount)).narrow(),
        charge: WideExtent::from_wide(i64::from(charge_amount)),
        terminal_reservation: InlineExtent::zero(),
        terminal_meaning: WideExtent::zero(),
    };
    let actual_floor = field.floor_point();
    let actual_gap = field.gap();
    kani::assert(
        actual_floor == WideOffset::from_wide(expected_floor)
            && WideOffset::from_offset(actual_floor.narrow()) == actual_floor,
        "jlreq-law-assertion:positive-center-source-floor-preserves-the-exact-finite-native-frame-sum",
    );
    kani::assert(
        actual_gap == WideExtent::from_wide(expected_gap),
        "jlreq-law-assertion:positive-center-source-gap-is-the-exact-model-target-minus-frame-floor",
    );
    kani::cover!(
        cursor_amount > 0 && charge_amount > 0 && reservation_amount > 0,
        "jlreq-law-branch:center-floor-refinement-retains-all-positive-frame-components"
    );
    kani::cover!(
        expected_floor == i64::from(i32::MAX),
        "jlreq-law-branch:center-floor-refinement-includes-the-maximum-finite-floor"
    );
    kani::cover!(
        actual_gap < WideExtent::zero(),
        "jlreq-law-branch:center-gap-refinement-also-preserves-negative-model-gaps"
    );
    kani::cover!(
        actual_gap == WideExtent::zero(),
        "jlreq-law-branch:center-gap-refinement-preserves-the-zero-gap-boundary"
    );
    kani::cover!(
        actual_gap > WideExtent::zero(),
        "jlreq-law-branch:center-gap-refinement-preserves-positive-removable-gaps"
    );
    kani::cover!(
        stop_amount == i32::MIN && content_amount == i32::MAX,
        "jlreq-law-branch:center-gap-refinement-includes-the-extreme-signed-target"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn center_growth_has_exact_native_admission_parity_and_saturating_inverse() {
    let source_amount = kani::any::<i64>();
    let gap = kani::any::<i64>();
    let need = kani::any::<i64>();
    let anchor_extent = WideExtent::<Inline>::from_wide(source_amount);
    let field_gap = WideExtent::from_wide(gap);
    let actual = CenterGrowth::new(anchor_extent, field_gap);
    let admitted = source_amount >= 0 && gap >= 0;
    kani::assert(
        actual.is_some() == admitted,
        "jlreq-law-assertion:center-growth-accepts-exactly-nonnegative-native-width-and-gap",
    );
    match actual {
        Some(growth) => {
            let parity = i128::from(source_amount) % EXPECTED_GAIN_SCALE;
            let center =
                EXPECTED_GAIN_SCALE * i128::from(need) + parity - i128::from(MINIMUM_POSITIVE_GAIN);
            let floor = i128::from(need) + i128::from(gap);
            let expected = if need <= 0 {
                i128::from(need)
            } else {
                center.min(floor).min(i128::from(i64::MAX))
            };
            let spacing = growth.spacing_for(need);
            kani::assert(
                growth.parity == WideExtent::from_wide(source_amount % HALF_DENOMINATOR)
                    && growth.gap == field_gap,
                "jlreq-law-assertion:center-growth-keeps-exact-native-parity-and-gap-frame",
            );
            kani::assert(
                i128::from(spacing) == expected,
                "jlreq-law-assertion:center-growth-spacing-is-the-exact-saturating-center-floor-inverse",
            );
            kani::assert(
                need > 0 || spacing == need,
                "jlreq-law-assertion:center-growth-preserves-every-nonpositive-demand",
            );
            kani::assert(
                need <= 0 || spacing >= need,
                "jlreq-law-assertion:center-growth-positive-spacing-never-understates-demand",
            );
            kani::cover!(
                need > 0 && center < floor,
                "jlreq-law-branch:center-inverse-precedes-floor-inverse"
            );
            kani::cover!(
                need > 0 && floor < center,
                "jlreq-law-branch:floor-inverse-precedes-center-inverse"
            );
            kani::cover!(
                need > 0 && center == floor,
                "jlreq-law-branch:center-and-floor-inverses-meet"
            );
            kani::cover!(
                need == MINIMUM_POSITIVE_GAIN && parity == 0,
                "jlreq-law-branch:minimum-gain-with-even-field-width"
            );
            kani::cover!(
                need == MINIMUM_POSITIVE_GAIN && parity != 0,
                "jlreq-law-branch:minimum-gain-with-odd-field-width"
            );
            kani::cover!(gap == 0, "jlreq-law-branch:zero-center-tab-gap");
            kani::cover!(
                source_amount == 0,
                "jlreq-law-branch:zero-center-field-width"
            );
            kani::cover!(
                source_amount == i64::MAX && gap == i64::MAX && need == i64::MAX,
                "jlreq-law-branch:maximum-native-width-gap-and-demand"
            );
            kani::cover!(
                need > 0 && center > i128::from(i64::MAX) && floor > i128::from(i64::MAX),
                "jlreq-law-branch:both-positive-inverses-saturate"
            );
            kani::cover!(need == 0, "jlreq-law-branch:zero-demand-is-preserved");
            kani::cover!(
                need == i64::MIN,
                "jlreq-law-branch:minimum-native-demand-is-preserved"
            );
        },
        None => kani::assert(
            !admitted,
            "jlreq-law-assertion:center-growth-refuses-only-negative-source-geometry",
        ),
    }
    kani::cover!(
        source_amount < 0 && gap >= 0,
        "jlreq-law-branch:negative-center-field-width-is-refused"
    );
    kani::cover!(
        source_amount >= 0 && gap < 0,
        "jlreq-law-branch:negative-center-tab-gap-is-refused"
    );
    kani::cover!(
        source_amount == i64::MIN && gap == i64::MIN,
        "jlreq-law-branch:minimum-native-width-and-gap-are-refused"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CenterInputs {
    cursor: i64,
    charge: i64,
    reservation: i32,
    source_amount: i64,
    stop: i32,
    measure: i32,
    terminal_reservation: i32,
    terminal_meaning: i64,
}

impl CenterInputs {
    fn excluded(self) -> i128 {
        i128::from(self.terminal_reservation) + i128::from(self.terminal_meaning)
    }

    fn natural_end(self) -> i128 {
        i128::from(self.stop)
            + i128::from(self.source_amount) / EXPECTED_GAIN_SCALE
            + i128::from(self.source_amount) % EXPECTED_GAIN_SCALE
            + self.excluded()
    }

    fn admitted(self) -> bool {
        let floor =
            i128::from(self.cursor) + i128::from(self.charge) + i128::from(self.reservation);
        let target = i128::from(self.stop) - i128::from(self.source_amount) / EXPECTED_GAIN_SCALE;
        self.cursor >= 0
            && self.charge >= 0
            && self.reservation >= 0
            && self.source_amount >= 0
            && self.stop > 0
            && self.terminal_reservation >= 0
            && self.terminal_meaning >= 0
            && floor <= target
            && self.natural_end() < i128::from(self.measure)
    }

    fn projected(self) -> Result<FiniteCenterInputs, core::num::TryFromIntError> {
        Ok(FiniteCenterInputs {
            cursor: i32::try_from(self.cursor)?,
            charge: i32::try_from(self.charge)?,
            reservation: self.reservation,
            source_amount: i32::try_from(self.source_amount)?,
            stop: self.stop,
            measure: self.measure,
            terminal_reservation: self.terminal_reservation,
            terminal_meaning: i32::try_from(self.terminal_meaning)?,
        })
    }

    fn field(self) -> CenterField {
        CenterField {
            cursor: WideOffset::from_wide(self.cursor),
            stop: WideOffset::from_wide(i64::from(self.stop)),
            anchor_extent: WideExtent::from_wide(self.source_amount),
            reservation: WideExtent::from_wide(i64::from(self.reservation)).narrow(),
            charge: WideExtent::from_wide(self.charge),
            terminal_reservation: WideExtent::from_wide(i64::from(self.terminal_reservation))
                .narrow(),
            terminal_meaning: WideExtent::from_wide(self.terminal_meaning),
        }
    }
}

#[derive(Clone, Copy)]
struct CenterFacts {
    excluded: i64,
    natural_end: i64,
    gap: i64,
    need: i64,
    center: i64,
    floor: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FiniteCenterInputs {
    cursor: i32,
    charge: i32,
    reservation: i32,
    source_amount: i32,
    stop: i32,
    measure: i32,
    terminal_reservation: i32,
    terminal_meaning: i32,
}

impl FiniteCenterInputs {
    fn arbitrary_representative() -> Self {
        Self {
            cursor: kani::any(),
            charge: 0,
            reservation: 0,
            source_amount: kani::any(),
            stop: kani::any(),
            measure: kani::any(),
            terminal_reservation: kani::any(),
            terminal_meaning: kani::any(),
        }
    }

    fn arbitrary() -> Self {
        Self {
            cursor: kani::any(),
            charge: kani::any(),
            reservation: kani::any(),
            source_amount: kani::any(),
            stop: kani::any(),
            measure: kani::any(),
            terminal_reservation: kani::any(),
            terminal_meaning: kani::any(),
        }
    }

    fn widened(self) -> CenterInputs {
        CenterInputs {
            cursor: i64::from(self.cursor),
            charge: i64::from(self.charge),
            reservation: self.reservation,
            source_amount: i64::from(self.source_amount),
            stop: self.stop,
            measure: self.measure,
            terminal_reservation: self.terminal_reservation,
            terminal_meaning: i64::from(self.terminal_meaning),
        }
    }

    fn representative(self) -> Result<Self, core::num::TryFromIntError> {
        let floor_amount =
            i64::from(self.cursor) + i64::from(self.charge) + i64::from(self.reservation);
        Ok(Self {
            cursor: i32::try_from(floor_amount)?,
            charge: 0,
            reservation: 0,
            ..self
        })
    }

    fn facts(self) -> CenterFacts {
        let half = i64::from(self.source_amount) / HALF_DENOMINATOR;
        let parity = i64::from(self.source_amount) % HALF_DENOMINATOR;
        let excluded = i64::from(self.terminal_reservation) + i64::from(self.terminal_meaning);
        let origin_floor =
            i64::from(self.cursor) + i64::from(self.charge) + i64::from(self.reservation);
        let target = i64::from(self.stop) - half;
        let natural_end = i64::from(self.stop) + half + parity + excluded;
        let gap = target - origin_floor;
        let need = i64::from(self.measure) - natural_end;
        let center = HALF_DENOMINATOR * need + parity - MINIMUM_POSITIVE_GAIN;
        let floor = need + gap;
        CenterFacts {
            excluded,
            natural_end,
            gap,
            need,
            center,
            floor,
        }
    }

    fn admitted(self, facts: CenterFacts) -> bool {
        self.cursor >= 0
            && self.charge >= 0
            && self.reservation >= 0
            && self.source_amount >= 0
            && self.stop > 0
            && self.terminal_reservation >= 0
            && self.terminal_meaning >= 0
            && facts.gap >= 0
            && facts.natural_end < i64::from(self.measure)
    }
}

#[kani::proof]
#[kani::solver(minisat)]
fn admitted_finite_center_frame_has_an_exact_checked_representative() {
    let input = FiniteCenterInputs::arbitrary();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    let projected = input.representative();
    kani::assert(
        projected.is_ok(),
        "jlreq-law-assertion:every-original-admitted-finite-frame-has-a-checked-representative",
    );
    let Ok(representative) = projected else {
        return;
    };
    let represented = representative.facts();
    kani::assert(
        representative.cursor >= 0
            && i64::from(representative.cursor)
                == i64::from(input.cursor) + i64::from(input.charge) + i64::from(input.reservation)
            && representative.charge == 0
            && representative.reservation == 0,
        "jlreq-law-assertion:checked-center-representative-keeps-the-exact-positive-frame-floor",
    );
    kani::assert(
        representative.source_amount == input.source_amount
            && representative.stop == input.stop
            && representative.measure == input.measure
            && representative.terminal_reservation == input.terminal_reservation
            && representative.terminal_meaning == input.terminal_meaning,
        "jlreq-law-assertion:checked-center-representative-keeps-all-nonframe-source-inputs",
    );
    kani::assert(
        represented.excluded == facts.excluded
            && represented.natural_end == facts.natural_end
            && represented.gap == facts.gap
            && represented.need == facts.need
            && represented.center == facts.center
            && represented.floor == facts.floor,
        "jlreq-law-assertion:checked-center-representative-preserves-every-original-geometry-fact",
    );
    kani::assert(
        representative.admitted(represented),
        "jlreq-law-assertion:checked-center-representative-preserves-original-admission",
    );
    kani::cover!(
        input.cursor > 0 && input.charge > 0 && input.reservation > 0,
        "jlreq-law-branch:checked-center-representation-preserves-all-three-positive-frame-components"
    );
    kani::cover!(
        facts.center == facts.floor,
        "jlreq-law-branch:checked-center-representation-preserves-the-equal-candidate-boundary"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn admitted_center_target_after_every_fitting_amount_embeds_in_signed_native_range() {
    let input = FiniteCenterInputs::arbitrary();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    let amount = kani::any::<i64>();
    kani::assume(amount >= 0);
    kani::assume(
        i128::from(input.source_amount) + i128::from(amount) + i128::from(facts.excluded)
            <= i128::from(input.measure),
    );
    let field = input.widened().field();
    let expanded = field
        .anchor_extent
        .clamped_add(WideExtent::from_wide(amount));
    let target = field.target(expanded);
    kani::assert(
        expanded == WideExtent::from_wide(i64::from(input.source_amount) + amount)
            && WideExtent::from_extent(expanded.narrow()) == expanded,
        "jlreq-law-assertion:every-fitting-center-amount-expands-source-content-exactly-in-native-range",
    );
    kani::assert(
        WideOffset::from_offset(target.narrow()) == target,
        "jlreq-law-assertion:every-fitting-center-amount-has-an-exact-signed-native-source-target",
    );
    kani::cover!(
        target < WideOffset::zero(),
        "jlreq-law-branch:fitting-center-expansion-can-have-a-negative-source-target"
    );
    kani::cover!(
        amount == 0,
        "jlreq-law-branch:source-target-embedding-includes-zero-physical-spacing"
    );
    kani::cover!(
        input.measure == i32::MAX,
        "jlreq-law-branch:source-target-embedding-includes-the-maximum-finite-measure"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn checked_center_representative_preserves_source_origin_and_end_for_every_fitting_amount() {
    let input = FiniteCenterInputs::arbitrary();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    let amount = kani::any::<i64>();
    kani::assume(amount >= 0);
    kani::assume(
        i128::from(input.source_amount) + i128::from(amount) + i128::from(facts.excluded)
            <= i128::from(input.measure),
    );
    let projected = input.representative();
    kani::assert(
        projected.is_ok(),
        "jlreq-law-assertion:every-fitting-source-expansion-has-a-checked-frame-representative",
    );
    let Ok(representative) = projected else {
        return;
    };
    let field = input.widened().field();
    let represented = representative.widened().field();
    let expanded = field
        .anchor_extent
        .clamped_add(WideExtent::from_wide(amount));
    let origin = field.origin(expanded);
    let represented_origin = represented.origin(expanded);
    kani::assert(
        origin == represented_origin,
        "jlreq-law-assertion:checked-center-representation-preserves-the-actual-expanded-source-origin",
    );
    kani::assert(
        field.end_from(origin, expanded) == represented.end_from(represented_origin, expanded),
        "jlreq-law-assertion:checked-center-representation-preserves-the-actual-expanded-terminal-end",
    );
    kani::cover!(
        origin > field.target(expanded),
        "jlreq-law-branch:checked-source-representation-preserves-floor-limited-expansion"
    );
    kani::cover!(
        origin == field.target(expanded),
        "jlreq-law-branch:checked-source-representation-preserves-target-attained-expansion"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn finite_center_generator_preserves_every_admitted_native_geometry() {
    let input = CenterInputs {
        cursor: kani::any(),
        charge: kani::any(),
        reservation: kani::any(),
        source_amount: kani::any(),
        stop: kani::any(),
        measure: kani::any(),
        terminal_reservation: kani::any(),
        terminal_meaning: kani::any(),
    };
    let admitted = input.admitted();
    if admitted {
        let measure = i64::from(input.measure);
        kani::assert(
            input.cursor < measure
                && input.charge < measure
                && input.source_amount < measure
                && input.terminal_meaning < measure,
            "jlreq-law-assertion:finite-center-admission-bounds-every-original-wide-component",
        );
        kani::assert(
            i128::from(input.source_amount) + input.excluded() <= input.natural_end(),
            "jlreq-law-assertion:attained-center-natural-end-bounds-the-full-body-content",
        );
        kani::assert(
            input.projected().map(FiniteCenterInputs::widened) == Ok(input),
            "jlreq-law-assertion:finite-center-generator-fixes-every-admitted-native-geometry",
        );
    }
    match input.projected() {
        Ok(projected) => kani::assert(
            projected.widened() == input && projected.widened().admitted() == admitted,
            "jlreq-law-assertion:checked-center-projection-preserves-original-fields-and-admission",
        ),
        Err(_) => kani::assert(
            !admitted,
            "jlreq-law-assertion:unrepresentable-center-input-is-outside-the-original-admitted-domain",
        ),
    }
    let generated = FiniteCenterInputs::arbitrary();
    kani::assert(
        generated.widened().projected() == Ok(generated),
        "jlreq-law-assertion:full-signed-finite-center-generator-has-an-exact-native-roundtrip",
    );
    kani::cover!(
        admitted && input.measure == i32::MAX,
        "jlreq-law-branch:maximum-finite-measure-remains-in-the-original-center-domain"
    );
    kani::cover!(
        admitted && input.source_amount == 0 && input.terminal_meaning > 0,
        "jlreq-law-branch:zero-center-content-with-excluded-terminal-meaning-is-preserved"
    );
    kani::cover!(
        input.cursor == i64::MIN && !admitted,
        "jlreq-law-branch:minimum-native-cursor-is-refused-by-the-original-center-domain"
    );
    kani::cover!(
        input.source_amount == i64::MAX && !admitted,
        "jlreq-law-branch:maximum-wide-center-content-is-refused-by-the-original-finite-measure"
    );
    kani::cover!(
        input.charge == i64::MAX && input.terminal_meaning == i64::MAX && !admitted,
        "jlreq-law-branch:maximum-wide-pressure-and-terminal-meaning-are-refused"
    );
    kani::cover!(
        generated.cursor < 0 && !generated.widened().admitted(),
        "jlreq-law-branch:negative-generated-cursor-keeps-the-original-refusal"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn finite_center_facts_preserve_full_signed_geometry_and_exact_partition() {
    let input = FiniteCenterInputs::arbitrary();
    let facts = input.facts();
    let widened = input.widened();
    let excluded = widened.excluded();
    let natural_end = widened.natural_end();
    let gap = i128::from(widened.stop)
        - i128::from(widened.source_amount) / EXPECTED_GAIN_SCALE
        - i128::from(widened.cursor)
        - i128::from(widened.charge)
        - i128::from(widened.reservation);
    let need = i128::from(widened.measure) - natural_end;
    let center = EXPECTED_GAIN_SCALE * need
        + i128::from(widened.source_amount) % EXPECTED_GAIN_SCALE
        - i128::from(MINIMUM_POSITIVE_GAIN);
    let floor = need + gap;
    kani::assert(
        input.admitted(facts) == widened.admitted(),
        "jlreq-law-assertion:full-signed-finite-center-admission-is-the-exact-original-i128-predicate",
    );
    kani::assert(
        i128::from(facts.natural_end) == natural_end && i128::from(facts.excluded) == excluded,
        "jlreq-law-assertion:full-signed-finite-center-oracles-preserve-the-original-i128-geometry",
    );
    kani::assert(
        i128::from(facts.gap) == gap
            && i128::from(facts.need) == need
            && i128::from(facts.center) == center
            && i128::from(facts.floor) == floor,
        "jlreq-law-assertion:full-signed-finite-center-facts-preserve-every-original-demand-and-candidate",
    );
    kani::cover!(
        input.admitted(facts) && facts.center == facts.floor,
        "jlreq-law-branch:finite-center-facts-preserve-the-reachable-equal-candidate-boundary"
    );
    kani::cover!(
        input.source_amount == i32::MIN,
        "jlreq-law-branch:minimum-signed-finite-content-has-exact-unrestricted-facts"
    );
    kani::cover!(
        input.source_amount == i32::MAX,
        "jlreq-law-branch:maximum-signed-finite-content-has-exact-unrestricted-facts"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn native_center_candidate_and_parity_partition_is_exhaustive_and_disjoint() {
    let source_amount = kani::any::<i32>();
    let center = kani::any::<i64>();
    let floor = kani::any::<i64>();
    let parity = i64::from(source_amount) % HALF_DENOMINATOR;
    let even = parity == EVEN_FIELD_PARITY;
    let odd = parity == ODD_FIELD_PARITY;
    let pinned = center <= floor;
    let floored = floor < center;
    let partition_members = u8::from(pinned && even)
        + u8::from(pinned && odd)
        + u8::from(floored && even)
        + u8::from(floored && odd);
    kani::assert(
        pinned != floored,
        "jlreq-law-assertion:original-center-and-floor-candidates-form-an-exhaustive-disjoint-partition",
    );
    kani::assert(
        source_amount < 0 || even != odd,
        "jlreq-law-assertion:admitted-native-center-content-has-exactly-one-even-or-odd-parity",
    );
    kani::assert(
        source_amount < 0 || partition_members == EXPECTED_PARTITION_MEMBERS,
        "jlreq-law-assertion:admitted-center-geometry-belongs-to-exactly-one-pinned-floor-parity-case",
    );
    kani::cover!(
        source_amount >= 0 && center == floor,
        "jlreq-law-branch:equal-native-candidates-belong-to-the-pinned-partition"
    );
    kani::cover!(
        source_amount == i32::MAX && center == i64::MIN && floor == i64::MAX,
        "jlreq-law-branch:maximum-native-odd-content-with-extreme-pinned-candidates"
    );
    kani::cover!(
        source_amount == 0 && center == i64::MAX && floor == i64::MIN,
        "jlreq-law-branch:zero-native-even-content-with-extreme-floor-candidates"
    );
    kani::cover!(
        source_amount == i32::MIN,
        "jlreq-law-branch:negative-native-content-remains-in-the-unrestricted-partition-domain"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[derive(Clone, Copy)]
struct CenterField {
    cursor: WideOffset<Inline>,
    stop: WideOffset<Inline>,
    anchor_extent: WideExtent<Inline>,
    reservation: InlineExtent,
    charge: WideExtent<Inline>,
    terminal_reservation: InlineExtent,
    terminal_meaning: WideExtent<Inline>,
}

impl CenterField {
    fn target(self, anchor_extent: WideExtent<Inline>) -> WideOffset<Inline> {
        self.stop
            .retreated_by(field_anchor_offset(TabAlignment::Center, anchor_extent))
    }

    fn origin(self, anchor_extent: WideExtent<Inline>) -> WideOffset<Inline> {
        let tab = resolved_tab_advance_with_pressure(
            self.cursor,
            self.target(anchor_extent),
            self.reservation,
            self.charge,
        );
        advance_line_unit(self.cursor, tab, self.charge, WideExtent::zero())
    }

    fn end_from(
        self,
        origin: WideOffset<Inline>,
        anchor_extent: WideExtent<Inline>,
    ) -> WideOffset<Inline> {
        advance_line_unit(
            origin,
            anchor_extent.narrow(),
            self.terminal_meaning,
            WideExtent::from_extent(self.terminal_reservation),
        )
    }

    fn floor_point(self) -> WideOffset<Inline> {
        advance_line_unit(
            self.cursor,
            self.reservation,
            self.charge,
            WideExtent::zero(),
        )
    }

    fn gap(self) -> WideExtent<Inline> {
        self.floor_point()
            .extent_to(self.target(self.anchor_extent))
    }

    fn end_after(self, spacing: i64) -> WideOffset<Inline> {
        let expanded = self
            .anchor_extent
            .clamped_add(WideExtent::from_wide(spacing));
        self.end_from(self.origin(expanded), expanded)
    }
}

#[kani::proof]
fn positive_native_center_field_has_exact_baseline_and_excluded_content() {
    let input = FiniteCenterInputs::arbitrary();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    let natural_end = facts.natural_end;
    let field = input.widened().field();
    let natural_target = field.target(field.anchor_extent);
    let natural_origin = field.origin(field.anchor_extent);
    let natural_actual_end = field.end_from(natural_origin, field.anchor_extent);
    kani::assert(
        natural_origin == natural_target,
        "jlreq-law-assertion:admitted-positive-center-field-actually-reaches-its-natural-target",
    );
    kani::assert(
        natural_actual_end == WideOffset::from_wide(natural_end),
        "jlreq-law-assertion:positive-center-field-natural-end-matches-the-independent-width",
    );
    kani::assert(
        field_content_extent(
            natural_actual_end,
            natural_origin,
            field.terminal_reservation,
            field.terminal_meaning,
        ) == field.anchor_extent,
        "jlreq-law-assertion:center-anchor-content-excludes-terminal-reservation-and-meaning",
    );
    kani::cover!(
        input.charge > 0 && input.reservation > 0,
        "jlreq-law-branch:nonzero-center-pressure-and-ordinary-reservation"
    );
    kani::cover!(
        input.terminal_reservation > 0 && input.terminal_meaning > 0,
        "jlreq-law-branch:nonzero-excluded-terminal-reservation-and-meaning"
    );
    kani::cover!(
        facts.excluded % HALF_DENOMINATOR != 0,
        "jlreq-law-branch:odd-excluded-terminal-width-changes-the-rendered-body-parity"
    );
    kani::cover!(
        input.measure == i32::MAX,
        "jlreq-law-branch:maximum-finite-native-line-measure"
    );
    kani::cover!(
        input.source_amount == 0,
        "jlreq-law-branch:zero-native-center-field-width"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn representative_center_source_spacing_and_every_smaller_amount_fit_the_native_measure() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    let field = input.widened().field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(facts.gap),
        "jlreq-law-assertion:representative-fitting-bound-uses-the-actual-source-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:representative-fitting-bound-has-valid-source-growth-geometry",
    );
    let Some(growth) = growth else { return };
    let spacing = growth.spacing_for(facts.need);
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN && spacing <= facts.floor,
        "jlreq-law-assertion:actual-center-spacing-is-positive-and-bounded-by-the-floor-candidate",
    );
    kani::assert(
        i64::from(input.source_amount) + facts.excluded + facts.floor
            == i64::from(input.measure) - i64::from(input.cursor),
        "jlreq-law-assertion:representative-floor-candidate-leaves-exactly-the-positive-frame-floor",
    );
    kani::assert(
        i128::from(input.source_amount) + i128::from(spacing) + i128::from(facts.excluded)
            <= i128::from(input.measure),
        "jlreq-law-assertion:actual-center-spacing-fits-the-source-target-and-terminal-refinement-domain",
    );
    let smaller = kani::any::<i64>();
    kani::assert(
        smaller < 0
            || smaller >= spacing
            || i128::from(input.source_amount) + i128::from(smaller) + i128::from(facts.excluded)
                <= i128::from(input.measure),
        "jlreq-law-assertion:every-smaller-nonnegative-amount-fits-the-source-refinement-domain",
    );
    kani::cover!(
        facts.center <= facts.floor,
        "jlreq-law-branch:pinned-center-source-spacing-has-the-fitting-bound"
    );
    kani::cover!(
        facts.floor < facts.center,
        "jlreq-law-branch:floor-center-source-spacing-has-the-fitting-bound"
    );
    kani::cover!(
        smaller == spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:immediately-previous-source-spacing-fits-the-refinement-domain"
    );
    kani::cover!(
        smaller == 0,
        "jlreq-law-branch:zero-source-spacing-fits-the-refinement-domain"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn positive_native_center_pinned_even_spacing_reaches_the_exact_measure() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    kani::assume(facts.center <= facts.floor);
    kani::assume(i64::from(input.source_amount) % HALF_DENOMINATOR == EVEN_FIELD_PARITY);
    let field = input.widened().field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(facts.gap),
        "jlreq-law-assertion:pinned-center-growth-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-pinned-center-field-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    let need = facts.need;
    let spacing = growth.spacing_for(need);
    kani::assert(
        spacing == facts.center,
        "jlreq-law-assertion:pinned-center-spacing-is-the-exact-original-center-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN
            && i64::from(input.source_amount) + spacing + facts.excluded
                <= i64::from(input.measure),
        "jlreq-law-assertion:finite-line-measure-keeps-pinned-center-spacing-and-content-in-native-bounds",
    );
    let expanded = field
        .anchor_extent
        .clamped_add(WideExtent::from_wide(spacing));
    let expanded_target = field.target(expanded);
    kani::assert(
        expanded_target >= field.floor_point(),
        "jlreq-law-assertion:original-pinned-center-partition-keeps-the-expanded-target-above-the-floor",
    );
    let final_origin = field.origin(expanded);
    kani::assert(
        final_origin == expanded_target,
        "jlreq-law-assertion:original-pinned-center-partition-actually-attains-the-expanded-target",
    );
    kani::assert(
        final_origin >= WideOffset::zero()
            && final_origin <= field.stop
            && field.stop < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:pinned-center-rendered-origin-is-within-the-positive-finite-line",
    );
    kani::assert(
        WideOffset::from_offset(final_origin.narrow()) == final_origin
            && WideExtent::from_extent(expanded.narrow()) == expanded,
        "jlreq-law-assertion:pinned-center-origin-and-content-embed-exactly-in-the-signed-native-content-law",
    );
    kani::assert(
        field.end_from(final_origin, expanded) == WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:pinned-center-inverse-spacing-reaches-the-exact-rendered-measure",
    );
    kani::cover!(
        final_origin == expanded_target,
        "jlreq-law-branch:center-inverse-fills-while-target-remains-attained"
    );
    kani::cover!(true, "jlreq-law-branch:even-native-pinned-center-field");
    kani::cover!(
        facts.center == facts.floor,
        "jlreq-law-branch:equal-center-and-floor-candidates-remain-in-the-pinned-partition"
    );
    kani::cover!(
        need == MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:minimum-positive-center-deficit"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn positive_native_center_pinned_odd_spacing_reaches_the_exact_measure() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    kani::assume(facts.center <= facts.floor);
    kani::assume(i64::from(input.source_amount) % HALF_DENOMINATOR == ODD_FIELD_PARITY);
    let field = input.widened().field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(facts.gap),
        "jlreq-law-assertion:pinned-center-growth-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-pinned-center-field-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    let need = facts.need;
    let spacing = growth.spacing_for(need);
    kani::assert(
        spacing == facts.center,
        "jlreq-law-assertion:pinned-center-spacing-is-the-exact-original-center-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN
            && i64::from(input.source_amount) + spacing + facts.excluded
                <= i64::from(input.measure),
        "jlreq-law-assertion:finite-line-measure-keeps-pinned-center-spacing-and-content-in-native-bounds",
    );
    let expanded = field
        .anchor_extent
        .clamped_add(WideExtent::from_wide(spacing));
    let expanded_target = field.target(expanded);
    kani::assert(
        expanded_target >= field.floor_point(),
        "jlreq-law-assertion:original-pinned-center-partition-keeps-the-expanded-target-above-the-floor",
    );
    let final_origin = field.origin(expanded);
    kani::assert(
        final_origin == expanded_target,
        "jlreq-law-assertion:original-pinned-center-partition-actually-attains-the-expanded-target",
    );
    kani::assert(
        final_origin >= WideOffset::zero()
            && final_origin <= field.stop
            && field.stop < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:pinned-center-rendered-origin-is-within-the-positive-finite-line",
    );
    kani::assert(
        WideOffset::from_offset(final_origin.narrow()) == final_origin
            && WideExtent::from_extent(expanded.narrow()) == expanded,
        "jlreq-law-assertion:pinned-center-origin-and-content-embed-exactly-in-the-signed-native-content-law",
    );
    kani::assert(
        field.end_from(final_origin, expanded) == WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:pinned-center-inverse-spacing-reaches-the-exact-rendered-measure",
    );
    kani::cover!(
        final_origin == expanded_target,
        "jlreq-law-branch:center-inverse-fills-while-target-remains-attained"
    );
    kani::cover!(true, "jlreq-law-branch:odd-native-pinned-center-field");
    kani::cover!(
        facts.center == facts.floor,
        "jlreq-law-branch:equal-center-and-floor-candidates-remain-in-the-pinned-partition"
    );
    kani::cover!(
        need == MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:minimum-positive-center-deficit"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn positive_native_center_floor_even_spacing_reaches_the_exact_measure() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    kani::assume(facts.floor < facts.center);
    kani::assume(i64::from(input.source_amount) % HALF_DENOMINATOR == EVEN_FIELD_PARITY);
    let field = input.widened().field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(facts.gap),
        "jlreq-law-assertion:floor-center-growth-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-floor-center-field-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    let need = facts.need;
    let spacing = growth.spacing_for(need);
    kani::assert(
        spacing == facts.floor,
        "jlreq-law-assertion:floor-center-spacing-is-the-exact-original-floor-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN
            && i64::from(input.source_amount) + spacing + facts.excluded
                <= i64::from(input.measure),
        "jlreq-law-assertion:finite-line-measure-keeps-floor-center-spacing-and-content-in-native-bounds",
    );
    let expanded = field
        .anchor_extent
        .clamped_add(WideExtent::from_wide(spacing));
    let expanded_target = field.target(expanded);
    let floor = field.floor_point();
    kani::assert(
        expanded_target < floor,
        "jlreq-law-assertion:original-floor-center-partition-moves-the-expanded-target-below-the-floor",
    );
    let final_origin = field.origin(expanded);
    kani::assert(
        final_origin == floor,
        "jlreq-law-assertion:original-floor-center-partition-actually-attains-the-tab-distance-floor",
    );
    kani::assert(
        final_origin >= WideOffset::zero()
            && final_origin <= field.stop
            && field.stop < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:floor-center-rendered-origin-is-within-the-positive-finite-line",
    );
    kani::assert(
        WideOffset::from_offset(final_origin.narrow()) == final_origin
            && WideExtent::from_extent(expanded.narrow()) == expanded,
        "jlreq-law-assertion:floor-center-origin-and-content-embed-exactly-in-the-signed-native-content-law",
    );
    kani::assert(
        field.end_from(final_origin, expanded) == WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:floor-center-inverse-spacing-reaches-the-exact-rendered-measure",
    );
    kani::cover!(
        final_origin > expanded_target,
        "jlreq-law-branch:center-inverse-fills-after-tab-distance-floor-unlocks"
    );
    kani::cover!(true, "jlreq-law-branch:even-native-floor-center-field");
    kani::cover!(
        gap == WideExtent::zero(),
        "jlreq-law-branch:zero-natural-center-gap-reaches-through-the-tab-distance-floor"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn positive_native_center_floor_odd_spacing_reaches_the_exact_measure() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    kani::assume(facts.floor < facts.center);
    kani::assume(i64::from(input.source_amount) % HALF_DENOMINATOR == ODD_FIELD_PARITY);
    let field = input.widened().field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(facts.gap),
        "jlreq-law-assertion:floor-center-growth-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-floor-center-field-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    let need = facts.need;
    let spacing = growth.spacing_for(need);
    kani::assert(
        spacing == facts.floor,
        "jlreq-law-assertion:floor-center-spacing-is-the-exact-original-floor-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN
            && i64::from(input.source_amount) + spacing + facts.excluded
                <= i64::from(input.measure),
        "jlreq-law-assertion:finite-line-measure-keeps-floor-center-spacing-and-content-in-native-bounds",
    );
    let expanded = field
        .anchor_extent
        .clamped_add(WideExtent::from_wide(spacing));
    let expanded_target = field.target(expanded);
    let floor = field.floor_point();
    kani::assert(
        expanded_target < floor,
        "jlreq-law-assertion:original-floor-center-partition-moves-the-expanded-target-below-the-floor",
    );
    let final_origin = field.origin(expanded);
    kani::assert(
        final_origin == floor,
        "jlreq-law-assertion:original-floor-center-partition-actually-attains-the-tab-distance-floor",
    );
    kani::assert(
        final_origin >= WideOffset::zero()
            && final_origin <= field.stop
            && field.stop < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:floor-center-rendered-origin-is-within-the-positive-finite-line",
    );
    kani::assert(
        WideOffset::from_offset(final_origin.narrow()) == final_origin
            && WideExtent::from_extent(expanded.narrow()) == expanded,
        "jlreq-law-assertion:floor-center-origin-and-content-embed-exactly-in-the-signed-native-content-law",
    );
    kani::assert(
        field.end_from(final_origin, expanded) == WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:floor-center-inverse-spacing-reaches-the-exact-rendered-measure",
    );
    kani::cover!(
        final_origin > expanded_target,
        "jlreq-law-branch:center-inverse-fills-after-tab-distance-floor-unlocks"
    );
    kani::cover!(true, "jlreq-law-branch:odd-native-floor-center-field");
    kani::cover!(
        gap == WideExtent::zero(),
        "jlreq-law-branch:zero-natural-center-gap-reaches-through-the-tab-distance-floor"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn expanded_native_center_content_excludes_terminal_reservation_and_meaning() {
    let origin_amount = kani::any::<i32>();
    let source_amount = kani::any::<i32>();
    let terminal_reservation = kani::any::<i32>();
    let terminal_meaning = kani::any::<i32>();
    let origin = WideOffset::from_wide(i64::from(origin_amount));
    let content = WideExtent::from_wide(i64::from(source_amount)).narrow();
    let reservation = WideExtent::from_wide(i64::from(terminal_reservation)).narrow();
    let meaning = WideExtent::from_wide(i64::from(terminal_meaning));
    let end = advance_line_unit(
        origin,
        content,
        meaning,
        WideExtent::from_extent(reservation),
    );
    kani::assert(
        field_content_extent(end, origin, reservation, meaning) == WideExtent::from_extent(content),
        "jlreq-law-assertion:expanded-center-content-still-excludes-terminal-reservation-and-meaning",
    );
    kani::cover!(
        source_amount == 0,
        "jlreq-law-branch:zero-native-content-keeps-terminal-exclusion-exact"
    );
    kani::cover!(
        source_amount > 0,
        "jlreq-law-branch:positive-native-content-keeps-terminal-exclusion-exact"
    );
    kani::cover!(
        source_amount < 0,
        "jlreq-law-branch:negative-native-content-keeps-terminal-exclusion-exact"
    );
    kani::cover!(
        origin_amount == i32::MIN
            && source_amount == i32::MIN
            && terminal_reservation == i32::MIN
            && terminal_meaning == i32::MIN,
        "jlreq-law-branch:minimum-signed-native-origin-content-and-terminal-components"
    );
    kani::cover!(
        origin_amount == i32::MAX
            && source_amount == i32::MAX
            && terminal_reservation == i32::MAX
            && terminal_meaning == i32::MAX,
        "jlreq-law-branch:maximum-signed-native-origin-content-and-terminal-components"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn positive_native_center_pinned_even_spacing_is_minimal_for_every_smaller_amount() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    kani::assume(facts.center <= facts.floor);
    kani::assume(i64::from(input.source_amount) % HALF_DENOMINATOR == EVEN_FIELD_PARITY);
    let field = input.widened().field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(facts.gap),
        "jlreq-law-assertion:pinned-center-minimality-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-pinned-center-minimality-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    let spacing = growth.spacing_for(facts.need);
    kani::assert(
        spacing == facts.center,
        "jlreq-law-assertion:pinned-center-minimality-uses-the-exact-original-center-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN && spacing <= i64::from(input.measure),
        "jlreq-law-assertion:finite-pinned-center-spacing-bounds-every-smaller-physical-candidate",
    );
    kani::assert(
        field.end_after(spacing - MINIMUM_POSITIVE_GAIN)
            < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:the-previous-pinned-physical-spacing-cannot-fill-the-center-field",
    );
    let smaller = i64::from(kani::any::<u32>());
    kani::assert(
        smaller >= spacing
            || field.end_after(smaller) < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:every-smaller-nonnegative-physical-spacing-leaves-the-pinned-center-field-short",
    );
    kani::cover!(
        smaller == 0,
        "jlreq-law-branch:zero-physical-spacing-is-strictly-short-in-the-pinned-partition"
    );
    kani::cover!(
        smaller > 0 && smaller < spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:interior-smaller-physical-spacing-is-strictly-short-in-the-pinned-partition"
    );
    kani::cover!(
        smaller == spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:immediately-previous-physical-spacing-is-strictly-short-in-the-pinned-partition"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn positive_native_center_pinned_odd_spacing_is_minimal_for_every_smaller_amount() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    kani::assume(facts.center <= facts.floor);
    kani::assume(i64::from(input.source_amount) % HALF_DENOMINATOR == ODD_FIELD_PARITY);
    let field = input.widened().field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(facts.gap),
        "jlreq-law-assertion:pinned-center-minimality-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-pinned-center-minimality-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    let spacing = growth.spacing_for(facts.need);
    kani::assert(
        spacing == facts.center,
        "jlreq-law-assertion:pinned-center-minimality-uses-the-exact-original-center-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN && spacing <= i64::from(input.measure),
        "jlreq-law-assertion:finite-pinned-center-spacing-bounds-every-smaller-physical-candidate",
    );
    kani::assert(
        field.end_after(spacing - MINIMUM_POSITIVE_GAIN)
            < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:the-previous-pinned-physical-spacing-cannot-fill-the-center-field",
    );
    let smaller = i64::from(kani::any::<u32>());
    kani::assert(
        smaller >= spacing
            || field.end_after(smaller) < WideOffset::from_wide(i64::from(input.measure)),
        "jlreq-law-assertion:every-smaller-nonnegative-physical-spacing-leaves-the-pinned-center-field-short",
    );
    kani::cover!(
        smaller == 0,
        "jlreq-law-branch:zero-physical-spacing-is-strictly-short-in-the-pinned-partition"
    );
    kani::cover!(
        smaller > 0 && smaller < spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:interior-smaller-physical-spacing-is-strictly-short-in-the-pinned-partition"
    );
    kani::cover!(
        smaller == spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:immediately-previous-physical-spacing-is-strictly-short-in-the-pinned-partition"
    );
    kani::cover!(true, "jlreq-law-reached");
}

/// The gap and the remaining gain determine the stop and the requested measure.
#[derive(Clone, Copy)]
struct FloorCoordinates {
    cursor: i64,
    source: i64,
    reserved: i32,
    meaning: i64,
    gap: i64,
    need: i64,
}

impl FloorCoordinates {
    fn arbitrary() -> Self {
        Self {
            cursor: i64::from(kani::any::<i32>()),
            source: i64::from(kani::any::<i32>()),
            reserved: kani::any(),
            meaning: i64::from(kani::any::<i32>()),
            gap: i64::from(kani::any::<i32>()),
            need: i64::from(kani::any::<i32>()),
        }
    }

    fn stop(self) -> i64 {
        self.cursor + self.source / HALF_DENOMINATOR + self.gap
    }

    fn spacing(self) -> i64 {
        self.need + self.gap
    }

    fn measure(self) -> i64 {
        self.cursor + (self.source + self.spacing()) + i64::from(self.reserved) + self.meaning
    }

    fn admits(self, parity: i64) -> bool {
        self.cursor >= 0
            && self.source >= 0
            && self.reserved >= 0
            && self.meaning >= 0
            && self.gap >= 0
            && self.source % HALF_DENOMINATOR == parity
            && self.gap + MINIMUM_POSITIVE_GAIN - parity < self.need
            && self.stop() > 0
            && self.measure() <= i64::from(i32::MAX)
    }

    fn field(self) -> CenterField {
        CenterField {
            cursor: WideOffset::from_wide(self.cursor),
            stop: WideOffset::from_wide(self.stop()),
            anchor_extent: WideExtent::from_wide(self.source),
            reservation: InlineExtent::zero(),
            charge: WideExtent::zero(),
            terminal_reservation: WideExtent::from_wide(i64::from(self.reserved)).narrow(),
            terminal_meaning: WideExtent::from_wide(self.meaning),
        }
    }
}

#[kani::proof]
#[kani::solver(cadical)]
fn every_native_floor_center_has_exact_gap_and_gain_coordinates() {
    let input = FiniteCenterInputs::arbitrary_representative();
    let facts = input.facts();
    kani::assume(input.admitted(facts));
    kani::assume(facts.floor < facts.center);
    let coordinates = FloorCoordinates {
        cursor: i64::from(input.cursor),
        source: i64::from(input.source_amount),
        reserved: input.terminal_reservation,
        meaning: i64::from(input.terminal_meaning),
        gap: facts.gap,
        need: facts.need,
    };
    let parity = coordinates.source % HALF_DENOMINATOR;
    kani::assert(
        i32::try_from(facts.gap).is_ok()
            && i32::try_from(facts.need).is_ok()
            && (parity == EVEN_FIELD_PARITY || parity == ODD_FIELD_PARITY)
            && coordinates.admits(parity),
        "jlreq-law-assertion:every-admitted-floor-input-is-generated-with-its-source-parity",
    );
    kani::assert(
        coordinates.stop() == i64::from(input.stop)
            && coordinates.measure() == i64::from(input.measure)
            && coordinates.spacing() == facts.floor,
        "jlreq-law-assertion:floor-coordinates-reconstruct-the-stop-measure-and-exact-spacing",
    );
    let expected = input.widened().field();
    let rebuilt = coordinates.field();
    kani::assert(
        expected.cursor == rebuilt.cursor
            && expected.stop == rebuilt.stop
            && expected.anchor_extent == rebuilt.anchor_extent
            && expected.reservation == rebuilt.reservation
            && expected.charge == rebuilt.charge
            && expected.terminal_reservation == rebuilt.terminal_reservation
            && expected.terminal_meaning == rebuilt.terminal_meaning,
        "jlreq-law-assertion:floor-coordinates-keep-every-native-field-component",
    );
    kani::assert(
        u32::try_from(facts.floor - MINIMUM_POSITIVE_GAIN).is_ok(),
        "jlreq-law-assertion:the-predecessor-belongs-to-the-tested-unsigned-domain",
    );
    kani::cover!(
        parity == EVEN_FIELD_PARITY && facts.gap > 0,
        "jlreq-law-branch:positive-even-floor-gap"
    );
    kani::cover!(
        parity == ODD_FIELD_PARITY && facts.gap == 0,
        "jlreq-law-branch:zero-odd-floor-gap"
    );
    kani::cover!(
        input.measure == i32::MAX && input.terminal_reservation > 0 && input.terminal_meaning > 0,
        "jlreq-law-branch:floor-reconstruction-at-the-maximum-measure"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(cadical)]
fn positive_native_center_floor_even_spacing_is_minimal_for_every_smaller_amount() {
    let coordinates = FloorCoordinates::arbitrary();
    kani::assume(coordinates.admits(EVEN_FIELD_PARITY));
    let natural_gap = coordinates.gap;
    let need = coordinates.need;
    let spacing = coordinates.spacing();
    let measure = coordinates.measure();
    let field = coordinates.field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(natural_gap),
        "jlreq-law-assertion:floor-center-minimality-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-floor-center-minimality-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    kani::assert(
        growth.spacing_for(need) == spacing,
        "jlreq-law-assertion:floor-center-minimality-uses-the-exact-original-floor-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN && spacing <= measure,
        "jlreq-law-assertion:finite-floor-center-spacing-bounds-every-smaller-physical-candidate",
    );
    // The predecessor lies in the same unsigned domain as every smaller distance.
    let smaller = i64::from(kani::any::<u32>());
    let short = smaller < spacing && field.end_after(smaller) < WideOffset::from_wide(measure);
    kani::assert(
        smaller != spacing - MINIMUM_POSITIVE_GAIN || short,
        "jlreq-law-assertion:the-previous-floor-physical-spacing-cannot-fill-the-center-field",
    );
    kani::assert(
        smaller >= spacing || short,
        "jlreq-law-assertion:every-smaller-nonnegative-physical-spacing-leaves-the-floor-center-field-short",
    );
    kani::cover!(
        smaller == 0,
        "jlreq-law-branch:zero-physical-spacing-is-strictly-short-in-the-floor-partition"
    );
    kani::cover!(
        smaller > 0 && smaller < spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:interior-smaller-physical-spacing-is-strictly-short-in-the-floor-partition"
    );
    kani::cover!(
        smaller == spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:immediately-previous-physical-spacing-is-strictly-short-in-the-floor-partition"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(cadical)]
fn positive_native_center_floor_odd_spacing_is_minimal_for_every_smaller_amount() {
    let coordinates = FloorCoordinates::arbitrary();
    kani::assume(coordinates.admits(ODD_FIELD_PARITY));
    let natural_gap = coordinates.gap;
    let need = coordinates.need;
    let spacing = coordinates.spacing();
    let measure = coordinates.measure();
    let field = coordinates.field();
    let gap = field.gap();
    kani::assert(
        gap == WideExtent::from_wide(natural_gap),
        "jlreq-law-assertion:floor-center-minimality-uses-the-exact-original-natural-gap",
    );
    let growth = CenterGrowth::new(field.anchor_extent, gap);
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:positive-floor-center-minimality-has-valid-inverse-geometry",
    );
    let Some(growth) = growth else { return };
    kani::assert(
        growth.spacing_for(need) == spacing,
        "jlreq-law-assertion:floor-center-minimality-uses-the-exact-original-floor-candidate",
    );
    kani::assert(
        spacing >= MINIMUM_POSITIVE_GAIN && spacing <= measure,
        "jlreq-law-assertion:finite-floor-center-spacing-bounds-every-smaller-physical-candidate",
    );
    // The predecessor lies in the same unsigned domain as every smaller distance.
    let smaller = i64::from(kani::any::<u32>());
    let short = smaller < spacing && field.end_after(smaller) < WideOffset::from_wide(measure);
    kani::assert(
        smaller != spacing - MINIMUM_POSITIVE_GAIN || short,
        "jlreq-law-assertion:the-previous-floor-physical-spacing-cannot-fill-the-center-field",
    );
    kani::assert(
        smaller >= spacing || short,
        "jlreq-law-assertion:every-smaller-nonnegative-physical-spacing-leaves-the-floor-center-field-short",
    );
    kani::cover!(
        smaller == 0,
        "jlreq-law-branch:zero-physical-spacing-is-strictly-short-in-the-floor-partition"
    );
    kani::cover!(
        smaller > 0 && smaller < spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:interior-smaller-physical-spacing-is-strictly-short-in-the-floor-partition"
    );
    kani::cover!(
        smaller == spacing - MINIMUM_POSITIVE_GAIN,
        "jlreq-law-branch:immediately-previous-physical-spacing-is-strictly-short-in-the-floor-partition"
    );
    kani::cover!(true, "jlreq-law-reached");
}
