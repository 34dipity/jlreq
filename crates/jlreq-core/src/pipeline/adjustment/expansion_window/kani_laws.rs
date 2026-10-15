// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::{Inline, WideExtent, WideOffset};
use crate::paragraph::TabAlignment;
use crate::pipeline::composition::DistributionScratch;
use crate::pipeline::placement::{
    advance_line_unit, resolved_tab_advance, resolved_tab_advance_with_pressure,
};
use crate::style::Remainder;

use super::{ExpansionSite, ExpansionWindow, ObservedMarker, TabAnchor};

const PREFIX_BOUNDARY: usize = 0;
const TAB_BOUNDARY: usize = 1;
const SUFFIX_BOUNDARY: usize = 2;
const BOUNDARY_COUNT: usize = 3;
const MINIMUM_DEFICIT: i64 = 1;
const FIRST_CONSUMED_END: usize = 1;

const fn nonnegative_native(value: i32) -> i32 {
    value & i32::MAX
}

fn native_tab_fixture_admitted(cursor: i32, stop: i32, suffix: i32, measure: i32) -> bool {
    cursor >= 0
        && stop > cursor
        && suffix >= 0
        && i64::from(stop) + i64::from(suffix) < i64::from(measure)
}

fn arbitrary_alignment() -> Option<TabAlignment> {
    if kani::any::<bool>() {
        None
    } else if kani::any::<bool>() {
        Some(TabAlignment::Start)
    } else if kani::any::<bool>() {
        Some(TabAlignment::End)
    } else if kani::any::<bool>() {
        Some(TabAlignment::Center)
    } else {
        Some(TabAlignment::Character(kani::any::<char>()))
    }
}

#[kani::proof]
fn last_tab_alignment_selects_exact_native_expansion_window() {
    let alignment = arbitrary_alignment();
    let next = kani::any::<usize>();
    let first = kani::any::<usize>();
    let position = WideOffset::<Inline>::from_wide(kani::any::<i64>());
    let marker_stop = WideOffset::from_wide(kani::any::<i64>());
    let marker_present = kani::any::<bool>();
    let marker = marker_present.then_some(ObservedMarker {
        first,
        position,
        stop: marker_stop,
    });
    let field_start = WideOffset::<Inline>::from_wide(kani::any::<i64>());
    let target = WideOffset::from_wide(kani::any::<i64>());
    let anchor = alignment.map_or(TabAnchor::Unresolved, |alignment| TabAnchor::Resolved {
        alignment,
        field_start,
        target,
        marker,
    });
    let actual = ExpansionWindow::for_last_tab(anchor, next);
    let pinned_start = alignment == Some(TabAlignment::Start) && field_start == target;
    let character_field_attained =
        field_start == target && matches!(alignment, Some(TabAlignment::Character(_)));
    let marker_attained = marker_present && position == marker_stop;
    let character_expected = if marker_attained {
        ExpansionWindow::FromBoundary { first }
    } else {
        ExpansionWindow::WholeLine
    };
    let expected = if pinned_start {
        ExpansionWindow::FromBoundary { first: next }
    } else if character_field_attained {
        character_expected
    } else {
        ExpansionWindow::WholeLine
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:last-tab-anchor-selects-exact-window",
    );
    kani::assert(
        !pinned_start
            || matches!(actual, ExpansionWindow::FromBoundary { first: retained } if retained == next),
        "jlreq-law-assertion:pinned-start-tab-retains-the-complete-native-next-index",
    );
    let attained_character = character_field_attained && marker_attained;
    kani::assert(
        !character_field_attained || actual == character_expected,
        "jlreq-law-assertion:character-cutoff-requires-both-field-and-actual-marker-attainment",
    );
    kani::assert(
        !attained_character || actual == ExpansionWindow::FromBoundary { first },
        "jlreq-law-assertion:actually-attained-character-retains-the-complete-native-marker-boundary",
    );
    kani::cover!(alignment.is_none(), "jlreq-law-branch:no-last-tab-stop");
    kani::cover!(
        alignment == Some(TabAlignment::Start),
        "jlreq-law-branch:last-tab-start"
    );
    kani::cover!(
        alignment == Some(TabAlignment::End),
        "jlreq-law-branch:last-tab-end"
    );
    kani::cover!(
        alignment == Some(TabAlignment::Center),
        "jlreq-law-branch:last-tab-center"
    );
    kani::cover!(
        matches!(alignment, Some(TabAlignment::Character(_))),
        "jlreq-law-branch:last-tab-character"
    );
    kani::cover!(
        alignment == Some(TabAlignment::Character(char::MAX)),
        "jlreq-law-branch:maximum-unicode-character-alignment"
    );
    kani::cover!(
        pinned_start && next == 0,
        "jlreq-law-branch:zero-pinned-start-tab-next-index"
    );
    kani::cover!(
        pinned_start && next == usize::MAX,
        "jlreq-law-branch:maximum-pinned-start-tab-next-index"
    );
    kani::cover!(
        alignment == Some(TabAlignment::Start) && field_start < target,
        "jlreq-law-branch:start-tab-below-target-keeps-whole-line"
    );
    kani::cover!(
        alignment == Some(TabAlignment::Start) && field_start > target,
        "jlreq-law-branch:start-tab-beyond-target-keeps-whole-line"
    );
    kani::cover!(
        pinned_start && target == WideOffset::from_wide(i64::MIN),
        "jlreq-law-branch:minimum-native-coordinate-anchor"
    );
    kani::cover!(
        pinned_start && target == WideOffset::from_wide(i64::MAX),
        "jlreq-law-branch:maximum-native-coordinate-anchor"
    );
    kani::cover!(
        alignment == Some(TabAlignment::Start)
            && field_start == WideOffset::from_wide(i64::MIN)
            && target == WideOffset::from_wide(i64::MAX),
        "jlreq-law-branch:minimum-field-start-and-maximum-target-do-not-pin"
    );
    kani::cover!(
        alignment == Some(TabAlignment::Start)
            && field_start == WideOffset::from_wide(i64::MAX)
            && target == WideOffset::from_wide(i64::MIN),
        "jlreq-law-branch:maximum-field-start-and-minimum-target-do-not-pin"
    );
    kani::cover!(
        field_start == target && alignment == Some(TabAlignment::End),
        "jlreq-law-branch:attained-end-alignment-keeps-whole-line"
    );
    kani::cover!(
        field_start == target && alignment == Some(TabAlignment::Center),
        "jlreq-law-branch:attained-center-alignment-keeps-whole-line"
    );
    kani::cover!(
        character_field_attained && !marker_present,
        "jlreq-law-branch:attained-character-without-marker-keeps-whole-line"
    );
    kani::cover!(
        attained_character && first == usize::MIN,
        "jlreq-law-branch:attained-character-retains-zero-marker-boundary"
    );
    kani::cover!(
        attained_character && first == usize::MAX,
        "jlreq-law-branch:attained-character-retains-maximum-marker-boundary"
    );
    kani::cover!(
        pinned_start
            && marker_present
            && first == usize::MAX
            && next == usize::MIN
            && position != marker_stop,
        "jlreq-law-branch:start-alignment-ignores-unrelated-marker-metadata"
    );
    kani::cover!(
        character_field_attained && marker_present && position < marker_stop,
        "jlreq-law-branch:attained-field-with-marker-below-stop-keeps-whole-line"
    );
    kani::cover!(
        character_field_attained && marker_present && position > marker_stop,
        "jlreq-law-branch:attained-field-with-marker-beyond-stop-keeps-whole-line"
    );
    kani::cover!(
        attained_character && position == WideOffset::from_wide(i64::MIN),
        "jlreq-law-branch:minimum-native-actual-marker-position-is-attained"
    );
    kani::cover!(
        attained_character && position == WideOffset::from_wide(i64::MAX),
        "jlreq-law-branch:maximum-native-actual-marker-position-is-attained"
    );
    kani::cover!(
        attained_character && first == usize::MIN && position == WideOffset::zero(),
        "jlreq-law-branch:zero-marker-boundary-and-actual-position-are-attained"
    );
    kani::cover!(
        character_field_attained
            && marker_present
            && position == WideOffset::from_wide(i64::MIN)
            && marker_stop == WideOffset::from_wide(i64::MAX),
        "jlreq-law-branch:minimum-actual-marker-cannot-pin-maximum-stop"
    );
    kani::cover!(
        character_field_attained
            && marker_present
            && position == WideOffset::from_wide(i64::MAX)
            && marker_stop == WideOffset::from_wide(i64::MIN),
        "jlreq-law-branch:maximum-actual-marker-cannot-pin-minimum-stop"
    );
    kani::cover!(
        matches!(alignment, Some(TabAlignment::Character(_)))
            && marker.is_some()
            && field_start < target,
        "jlreq-law-branch:character-below-target-does-not-create-suffix-window"
    );
    kani::cover!(
        matches!(alignment, Some(TabAlignment::Character(_)))
            && marker.is_some()
            && field_start > target,
        "jlreq-law-branch:character-beyond-target-does-not-create-suffix-window"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn expansion_projection_excludes_prefix_and_preserves_every_site_component() {
    let whole = kani::any::<bool>();
    let next = kani::any::<usize>();
    let boundary = kani::any::<usize>();
    let window = if whole {
        ExpansionWindow::WholeLine
    } else {
        ExpansionWindow::FromBoundary { first: next }
    };
    let need = kani::any::<i64>();
    let plan = super::super::ExpansionPlan::linear(window);
    let input = super::super::LineAdjustment::new(need, plan);
    kani::assert(
        input.need == need && input.expansion == plan,
        "jlreq-law-assertion:line-adjustment-constructor-keeps-native-need-and-window",
    );
    let weight = kani::any::<i32>();
    let cap = kani::any::<i32>();
    let stage = kani::any::<u8>();
    let bounded = kani::any::<bool>().then_some((cap, stage));
    let residual = kani::any::<bool>();
    let site = if kani::any::<bool>() {
        ExpansionSite::None
    } else {
        ExpansionSite::Site {
            weight,
            bounded,
            residual,
        }
    };
    let excluded = !whole && boundary < next;
    let actual = window.project(boundary, site);
    let expected = if excluded { ExpansionSite::None } else { site };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:expansion-prefix-projection-is-exact",
    );
    kani::assert(
        excluded || actual == site,
        "jlreq-law-assertion:retained-site-keeps-weight-cap-stage-and-residual",
    );
    kani::assert(
        site != ExpansionSite::None || actual == ExpansionSite::None,
        "jlreq-law-assertion:projection-never-creates-an-absent-site",
    );
    kani::assert(
        window.project(boundary, actual) == actual,
        "jlreq-law-assertion:expansion-projection-is-idempotent",
    );
    let present = matches!(site, ExpansionSite::Site { .. });
    kani::cover!(
        whole && present,
        "jlreq-law-branch:whole-line-site-retained"
    );
    kani::cover!(
        !whole && present && boundary < next,
        "jlreq-law-branch:prefix-site-excluded"
    );
    kani::cover!(
        !whole && present && next > 0 && boundary.checked_add(1) == Some(next),
        "jlreq-law-branch:tab-tail-boundary-excluded"
    );
    kani::cover!(
        !whole && present && boundary == next,
        "jlreq-law-branch:first-suffix-boundary-retained"
    );
    kani::cover!(
        !whole && present && boundary > next,
        "jlreq-law-branch:later-suffix-boundary-retained"
    );
    kani::cover!(
        !whole && present && boundary == 0 && next == 0,
        "jlreq-law-branch:zero-next-retains-zero-boundary"
    );
    kani::cover!(
        !whole && present && boundary == usize::MAX && next == usize::MAX,
        "jlreq-law-branch:maximum-next-retains-maximum-boundary"
    );
    kani::cover!(
        !whole && present && boundary == 0 && next == usize::MAX,
        "jlreq-law-branch:maximum-next-excludes-minimum-boundary"
    );
    kani::cover!(
        !excluded && present && bounded == Some((i32::MIN, u8::MAX)) && weight == i32::MIN,
        "jlreq-law-branch:minimum-metrics-and-maximum-stage-retained"
    );
    kani::cover!(
        !excluded && present && bounded == Some((i32::MAX, 0)) && weight == i32::MAX,
        "jlreq-law-branch:maximum-metrics-and-zero-stage-retained"
    );
    kani::cover!(
        !excluded && present && bounded.is_none() && residual,
        "jlreq-law-branch:unbounded-residual-site-retained"
    );
    kani::cover!(
        !excluded && present && bounded.is_some() && !residual,
        "jlreq-law-branch:bounded-nonresidual-site-retained"
    );
    kani::cover!(
        site == ExpansionSite::None,
        "jlreq-law-branch:absent-site-remains-absent"
    );
    kani::cover!(
        need == i64::MIN,
        "jlreq-law-branch:minimum-line-need-retained"
    );
    kani::cover!(
        need == i64::MAX,
        "jlreq-law-branch:maximum-line-need-retained"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn deficit_generation_covers_every_admitted_native_tab_fixture() {
    let raw = kani::any::<i32>();
    let generated = nonnegative_native(raw);
    kani::assert(
        generated >= 0 && (raw < 0 || generated == raw),
        "jlreq-law-assertion:deficit-generator-is-nonnegative-and-fixes-every-native-domain-value",
    );
    let cursor = kani::any::<i32>();
    let stop = kani::any::<i32>();
    let suffix = kani::any::<i32>();
    let measure = kani::any::<i32>();
    let natural = i64::from(stop) + i64::from(suffix);
    let original_admitted = native_tab_fixture_admitted(cursor, stop, suffix, measure);
    let inverse = i64::from(measure) - natural;
    let inverse_native = i32::try_from(inverse);
    kani::assert(
        !original_admitted || (inverse >= MINIMUM_DEFICIT && inverse < i64::from(i32::MAX)),
        "jlreq-law-assertion:every-original-fixture-has-a-positive-native-deficit-preimage",
    );
    kani::assert(
        !original_admitted
            || inverse_native.is_ok_and(|value| {
                nonnegative_native(value) == value
                    && natural + i64::from(nonnegative_native(value)) == i64::from(measure)
            }),
        "jlreq-law-assertion:deficit-generator-reconstructs-every-original-native-fixture",
    );
    let derived_measure = natural + i64::from(generated);
    let generated_admitted = cursor >= 0
        && stop > cursor
        && suffix >= 0
        && generated > 0
        && derived_measure <= i64::from(i32::MAX);
    let reconstructed_admitted = i32::try_from(derived_measure)
        .is_ok_and(|value| native_tab_fixture_admitted(cursor, stop, suffix, value));
    kani::assert(
        generated_admitted == reconstructed_admitted,
        "jlreq-law-assertion:generated-native-fit-constraints-exactly-match-the-original-domain",
    );
    kani::cover!(
        raw == i32::MIN,
        "jlreq-law-branch:minimum-raw-deficit-generates-zero"
    );
    kani::cover!(raw == 0, "jlreq-law-branch:zero-raw-deficit-generates-zero");
    kani::cover!(
        raw == i32::MAX,
        "jlreq-law-branch:maximum-native-deficit-generated"
    );
    kani::cover!(
        raw < 0 && generated > 0,
        "jlreq-law-branch:negative-raw-bits-generate-positive-native-deficit"
    );
    kani::cover!(
        original_admitted && inverse == MINIMUM_DEFICIT,
        "jlreq-law-branch:minimum-admitted-deficit-roundtrips"
    );
    kani::cover!(
        original_admitted && inverse + MINIMUM_DEFICIT == i64::from(i32::MAX),
        "jlreq-law-branch:largest-fitting-native-deficit-roundtrips"
    );
    kani::cover!(
        original_admitted && measure == i32::MAX,
        "jlreq-law-branch:maximum-native-measure-roundtrips"
    );
    kani::cover!(
        generated_admitted && i64::from(generated) == MINIMUM_DEFICIT,
        "jlreq-law-branch:positive-generator-domain-is-reachable"
    );
    kani::cover!(
        generated == 0 && !generated_admitted,
        "jlreq-law-branch:zero-generator-result-is-refused"
    );
    kani::cover!(
        cursor < 0 && !original_admitted,
        "jlreq-law-branch:negative-prefix-is-outside-the-original-fixture-domain"
    );
    kani::cover!(
        stop <= cursor && !original_admitted,
        "jlreq-law-branch:nonpositive-tab-gap-is-outside-the-original-fixture-domain"
    );
    kani::cover!(
        suffix < 0 && !original_admitted,
        "jlreq-law-branch:negative-suffix-is-outside-the-original-fixture-domain"
    );
    kani::cover!(
        natural >= i64::from(measure) && !original_admitted,
        "jlreq-law-branch:nonpositive-deficit-is-outside-the-original-fixture-domain"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn singleton_weighted_allocation_resets_cache_and_keeps_all_native_frames() {
    let amount = kani::any::<i64>();
    let capacity = kani::any::<i64>();
    let weight = kani::any::<i32>();
    let stale_assigned = kani::any::<i64>();
    let stale_fractional = kani::any::<bool>();
    let remainder = if kani::any::<bool>() {
        Remainder::Leading
    } else {
        Remainder::Trailing
    };
    let mut scratch = DistributionScratch::new();
    scratch.weights.push(weight);
    scratch.capacities.push(capacity);
    scratch.assigned.push(stale_assigned);
    scratch.remainder_eligible.push(stale_fractional);
    super::super::weighted_shares_into(amount, remainder, &mut scratch);
    let nonnegative = if amount < 0 { 0 } else { amount };
    let expected = if capacity < nonnegative {
        capacity
    } else {
        nonnegative
    };
    kani::assert(
        matches!(scratch.assigned.as_slice(), [actual] if *actual == expected),
        "jlreq-law-assertion:singleton-allocation-replaces-stale-share-with-exact-capped-amount",
    );
    kani::assert(
        matches!(scratch.remainder_eligible.as_slice(), [false]),
        "jlreq-law-assertion:singleton-allocation-replaces-stale-fraction-with-integral-share",
    );
    kani::assert(
        matches!(scratch.weights.as_slice(), [actual] if *actual == weight)
            && matches!(scratch.capacities.as_slice(), [actual] if *actual == capacity),
        "jlreq-law-assertion:singleton-allocation-preserves-complete-weight-and-capacity-frames",
    );
    kani::cover!(amount < 0, "jlreq-law-branch:singleton-negative-request");
    kani::cover!(amount == 0, "jlreq-law-branch:singleton-zero-request");
    kani::cover!(capacity < 0, "jlreq-law-branch:singleton-negative-capacity");
    kani::cover!(capacity == 0, "jlreq-law-branch:singleton-zero-capacity");
    kani::cover!(
        amount > capacity && capacity > 0,
        "jlreq-law-branch:singleton-positive-capacity-limits-request"
    );
    kani::cover!(
        amount > 0 && amount < capacity,
        "jlreq-law-branch:singleton-positive-request-below-capacity"
    );
    kani::cover!(
        amount == i64::MAX && capacity == i64::MAX,
        "jlreq-law-branch:singleton-maximum-native-request-and-capacity"
    );
    kani::cover!(
        amount == i64::MIN && capacity == i64::MIN,
        "jlreq-law-branch:singleton-minimum-native-request-and-capacity"
    );
    kani::cover!(
        weight == i32::MIN,
        "jlreq-law-branch:singleton-minimum-native-weight"
    );
    kani::cover!(
        weight == i32::MAX,
        "jlreq-law-branch:singleton-maximum-native-weight"
    );
    kani::cover!(
        stale_assigned != expected && stale_fractional,
        "jlreq-law-branch:singleton-resets-both-observable-stale-cache-values"
    );
    kani::cover!(
        remainder == Remainder::Leading,
        "jlreq-law-branch:singleton-leading-remainder"
    );
    kani::cover!(
        remainder == Remainder::Trailing,
        "jlreq-law-branch:singleton-trailing-remainder"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn consumed_expansion_tail_has_exact_native_bounds_and_typed_refusals() {
    let next = kani::any::<usize>();
    let line_count = kani::any::<usize>();
    let actual = super::super::consumed_expansion_boundary(next, line_count);
    let invalid = next == 0 || next > line_count;
    let expected = if invalid {
        Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ))
    } else if next == line_count {
        Ok(None)
    } else {
        Ok(next.checked_sub(FIRST_CONSUMED_END))
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:consumed-expansion-tail-has-exact-slot-or-typed-invalid-source",
    );
    kani::assert(
        actual.is_err() == invalid,
        "jlreq-law-assertion:only-zero-or-outside-consumed-ends-are-refused",
    );
    kani::assert(
        (actual == Ok(None)) == (next > 0 && next == line_count),
        "jlreq-law-assertion:only-nonempty-terminal-unit-omits-expansion-boundary",
    );
    match actual {
        Ok(Some(boundary)) => kani::assert(
            next > 0
                && next < line_count
                && boundary.checked_add(FIRST_CONSUMED_END) == Some(next)
                && line_count
                    .checked_sub(FIRST_CONSUMED_END)
                    .is_some_and(|last| boundary < last),
            "jlreq-law-assertion:owned-expansion-boundary-is-only-the-actual-nonterminal-consumed-tail",
        ),
        Ok(None) => kani::assert(
            next > 0 && next == line_count,
            "jlreq-law-assertion:omitted-owned-boundary-is-the-nonempty-terminal-unit",
        ),
        Err(error) => kani::assert(
            invalid
                && error
                    == crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
            "jlreq-law-assertion:invalid-owned-boundary-keeps-the-source-error-category",
        ),
    }
    kani::cover!(
        next == 0 && line_count == 0,
        "jlreq-law-branch:empty-line-zero-end-is-invalid"
    );
    kani::cover!(
        next == 0 && line_count > 0,
        "jlreq-law-branch:nonempty-line-zero-end-is-invalid"
    );
    kani::cover!(
        next > line_count,
        "jlreq-law-branch:consumed-end-beyond-line-is-invalid"
    );
    kani::cover!(
        next > 0 && next < line_count,
        "jlreq-law-branch:nonterminal-consumed-tail-has-boundary"
    );
    kani::cover!(
        next > 0 && next == line_count,
        "jlreq-law-branch:terminal-consumed-tail-has-no-boundary"
    );
    kani::cover!(
        next == FIRST_CONSUMED_END && line_count > FIRST_CONSUMED_END,
        "jlreq-law-branch:first-nonterminal-consumed-tail-owns-zero-slot"
    );
    kani::cover!(
        next == FIRST_CONSUMED_END && line_count == FIRST_CONSUMED_END,
        "jlreq-law-branch:singleton-terminal-unit-creates-no-boundary"
    );
    kani::cover!(
        next == usize::MAX && line_count == usize::MAX,
        "jlreq-law-branch:maximum-native-terminal-end-creates-no-boundary"
    );
    kani::cover!(
        next.checked_add(FIRST_CONSUMED_END) == Some(usize::MAX) && line_count == usize::MAX,
        "jlreq-law-branch:last-native-nonterminal-end-owns-exact-predecessor"
    );
    kani::cover!(
        next == usize::MAX && line_count == 0,
        "jlreq-law-branch:maximum-native-end-refused-on-empty-line"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn ordered_tab_span_qualifies_only_actual_attained_start_anchors() {
    let cursor = kani::any::<i64>();
    let target = kani::any::<i64>();
    let charge = kani::any::<i64>();
    let reservation = nonnegative_native(kani::any::<i32>());
    let tail = kani::any::<i32>();
    let next = kani::any::<usize>();
    let origin = WideOffset::<Inline>::from_wide(cursor);
    let target_offset = WideOffset::from_wide(target);
    let tab = resolved_tab_advance_with_pressure(
        origin,
        target_offset,
        WideExtent::from_wide(i64::from(reservation)).narrow(),
        WideExtent::from_wide(charge),
    );
    let field_start = advance_line_unit(
        origin,
        tab,
        WideExtent::from_wide(charge),
        WideExtent::from_wide(i64::from(tail)),
    );
    let charged =
        (i128::from(cursor) + i128::from(charge)).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let reserved = (i128::from(target) - i128::from(reservation))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let distance = (reserved - charged)
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX))
        .clamp(0, i128::from(i32::MAX));
    let expected_tab =
        (distance + i128::from(reservation)).clamp(i128::from(i32::MIN), i128::from(i32::MAX));
    let after_tab =
        (i128::from(cursor) + expected_tab).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let after_charge =
        (after_tab + i128::from(charge)).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    let expected_field =
        (after_charge + i128::from(tail)).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    kani::assert(
        i64::try_from(expected_tab).map(WideExtent::from_wide) == Ok(WideExtent::from_extent(tab)),
        "jlreq-law-assertion:tab-anchor-span-uses-every-ordered-tab-distance-clamp",
    );
    kani::assert(
        i64::try_from(expected_field).map(WideOffset::from_wide) == Ok(field_start),
        "jlreq-law-assertion:tab-anchor-span-preserves-tab-charge-and-tail-clamp-order",
    );
    let actual = ExpansionWindow::for_last_tab(
        TabAnchor::Resolved {
            alignment: TabAlignment::Start,
            field_start,
            target: target_offset,
            marker: None,
        },
        next,
    );
    let expected = if field_start == target_offset {
        ExpansionWindow::FromBoundary { first: next }
    } else {
        ExpansionWindow::WholeLine
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:ordered-tab-span-pins-exactly-the-actual-start-anchor",
    );
    kani::cover!(
        charge == 0 && reservation == 0 && tail == 0 && field_start == target_offset,
        "jlreq-law-branch:ordinary-distance-attains-start-anchor"
    );
    kani::cover!(
        charge > 0 && cursor < target && tail == 0 && field_start > target_offset,
        "jlreq-law-branch:positive-pressure-floor-overshoots-selected-start-stop"
    );
    kani::cover!(
        reservation > 0
            && charge == 0
            && cursor < target
            && tail == 0
            && field_start > target_offset,
        "jlreq-law-branch:positive-reservation-floor-overshoots-selected-start-stop"
    );
    kani::cover!(
        charged == i128::from(i64::MAX) && i128::from(cursor) + i128::from(charge) > charged,
        "jlreq-law-branch:charged-cursor-clamps-at-native-maximum"
    );
    kani::cover!(
        charged == i128::from(i64::MIN) && i128::from(cursor) + i128::from(charge) < charged,
        "jlreq-law-branch:charged-cursor-clamps-at-native-minimum"
    );
    kani::cover!(
        reserved == i128::from(i64::MIN) && i128::from(target) - i128::from(reservation) < reserved,
        "jlreq-law-branch:reserved-tab-target-clamps-at-native-minimum"
    );
    kani::cover!(
        reserved - charged > i128::from(i64::MAX),
        "jlreq-law-branch:tab-distance-clamps-at-wide-maximum"
    );
    kani::cover!(
        reserved - charged < i128::from(i64::MIN),
        "jlreq-law-branch:tab-distance-clamps-at-wide-minimum"
    );
    kani::cover!(
        reserved > charged && reserved - charged > i128::from(i32::MAX),
        "jlreq-law-branch:positive-tab-distance-narrows-at-native-maximum"
    );
    kani::cover!(
        expected_tab == i128::from(i32::MAX) && distance + i128::from(reservation) > expected_tab,
        "jlreq-law-branch:tab-reservation-addition-clamps-at-narrow-maximum"
    );
    kani::cover!(
        after_tab == i128::from(i64::MAX) && i128::from(cursor) + expected_tab > after_tab,
        "jlreq-law-branch:tab-body-advance-clamps-at-native-maximum"
    );
    kani::cover!(
        after_charge == i128::from(i64::MIN) && after_tab + i128::from(charge) < after_charge,
        "jlreq-law-branch:post-tab-charge-clamps-at-native-minimum"
    );
    kani::cover!(
        expected_field == i128::from(i64::MAX) && after_charge + i128::from(tail) > expected_field,
        "jlreq-law-branch:tab-tail-adjustment-clamps-at-native-maximum"
    );
    kani::cover!(
        expected_field == i128::from(i64::MIN) && after_charge + i128::from(tail) < expected_field,
        "jlreq-law-branch:tab-tail-adjustment-clamps-at-native-minimum"
    );
    kani::cover!(
        charge > 0 && reservation > 0 && tail == 0 && field_start == target_offset,
        "jlreq-law-branch:nonzero-floors-still-attain-start-anchor"
    );
    kani::cover!(
        field_start == target_offset && next == usize::MAX,
        "jlreq-law-branch:attained-ordered-anchor-retains-maximum-next-index"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(6)]
fn one_effective_suffix_site_fills_the_measure_and_keeps_the_start_tab_target() {
    let cursor = kani::any::<i32>();
    let stop = kani::any::<i32>();
    let suffix = kani::any::<i32>();
    let need = i64::from(nonnegative_native(kani::any::<i32>()));
    let prefix_weight = kani::any::<i32>();
    let suffix_weight = kani::any::<i32>();
    let natural = i64::from(stop) + i64::from(suffix);
    let measure = natural + need;
    kani::assume(cursor >= 0 && stop > cursor && suffix >= 0);
    kani::assume(need > 0 && measure <= i64::from(i32::MAX) && suffix_weight > 0);
    let target = WideOffset::<Inline>::from_wide(i64::from(stop));
    let natural_cursor = WideOffset::from_wide(i64::from(cursor));
    let natural_tab = resolved_tab_advance(natural_cursor, target, crate::InlineExtent::zero());
    let natural_field_start = natural_cursor.advanced_by(WideExtent::from_extent(natural_tab));
    kani::assert(
        natural_field_start == target,
        "jlreq-law-assertion:admitted-native-natural-tab-reaches-its-start-target",
    );
    let window = ExpansionWindow::for_last_tab(
        TabAnchor::Resolved {
            alignment: TabAlignment::Start,
            field_start: natural_field_start,
            target,
            marker: None,
        },
        SUFFIX_BOUNDARY,
    );
    kani::assert(
        window
            == ExpansionWindow::FromBoundary {
                first: SUFFIX_BOUNDARY,
            },
        "jlreq-law-assertion:attained-native-natural-tab-selects-the-effective-suffix",
    );
    let projected = [
        (
            PREFIX_BOUNDARY,
            window.project(
                PREFIX_BOUNDARY,
                ExpansionSite::Site {
                    weight: prefix_weight,
                    bounded: None,
                    residual: true,
                },
            ),
        ),
        (
            TAB_BOUNDARY,
            window.project(TAB_BOUNDARY, ExpansionSite::None),
        ),
        (
            SUFFIX_BOUNDARY,
            window.project(
                SUFFIX_BOUNDARY,
                ExpansionSite::Site {
                    weight: suffix_weight,
                    bounded: None,
                    residual: true,
                },
            ),
        ),
    ];
    kani::assert(
        projected
            == [
                (PREFIX_BOUNDARY, ExpansionSite::None),
                (TAB_BOUNDARY, ExpansionSite::None),
                (
                    SUFFIX_BOUNDARY,
                    ExpansionSite::Site {
                        weight: suffix_weight,
                        bounded: None,
                        residual: true,
                    },
                ),
            ],
        "jlreq-law-assertion:actual-three-boundary-projection-retains-exactly-the-suffix-site",
    );
    let [
        (PREFIX_BOUNDARY, ExpansionSite::None),
        (TAB_BOUNDARY, ExpansionSite::None),
        (
            boundary,
            ExpansionSite::Site {
                weight,
                bounded: None,
                residual: true,
            },
        ),
    ] = projected
    else {
        return;
    };
    let sites = [(boundary, weight, None)];
    let remainder = if kani::any::<bool>() {
        Remainder::Leading
    } else {
        Remainder::Trailing
    };
    let mut adjustments = [0_i32; BOUNDARY_COUNT];
    let mut scratch = DistributionScratch::new();
    super::super::distribute_adjustment_with_scratch(
        need,
        &sites,
        remainder,
        super::super::AdjustmentAllocation {
            adjustments: &mut adjustments,
            scratch: &mut scratch,
        },
    );
    kani::assert(
        adjustments[PREFIX_BOUNDARY] == 0
            && adjustments[TAB_BOUNDARY] == 0
            && i64::from(adjustments[SUFFIX_BOUNDARY]) == need,
        "jlreq-law-assertion:single-effective-suffix-receives-the-entire-deficit",
    );
    let adjusted_cursor = WideOffset::from_wide(i64::from(cursor)).advanced_by(
        WideExtent::from_wide(i64::from(adjustments[PREFIX_BOUNDARY])),
    );
    let tab = resolved_tab_advance(adjusted_cursor, target, crate::InlineExtent::zero());
    let field_origin = adjusted_cursor
        .advanced_by(WideExtent::from_extent(tab))
        .advanced_by(WideExtent::from_wide(i64::from(adjustments[TAB_BOUNDARY])));
    let end = field_origin
        .advanced_by(WideExtent::from_wide(i64::from(suffix)))
        .advanced_by(WideExtent::from_wide(i64::from(
            adjustments[SUFFIX_BOUNDARY],
        )));
    kani::assert(
        field_origin == target,
        "jlreq-law-assertion:effective-suffix-allocation-keeps-the-start-tab-target",
    );
    kani::assert(
        end == WideOffset::from_wide(measure),
        "jlreq-law-assertion:effective-suffix-rendered-end-is-the-full-measure",
    );
    kani::cover!(
        need == MINIMUM_DEFICIT,
        "jlreq-law-branch:single-effective-site-fills-one-unit-deficit"
    );
    kani::cover!(
        measure == i64::from(i32::MAX),
        "jlreq-law-branch:single-effective-site-fills-maximum-native-measure"
    );
    kani::cover!(
        cursor > 0 && stop > cursor,
        "jlreq-law-branch:nonzero-prefix-and-positive-tab-gap"
    );
    kani::cover!(
        prefix_weight == i32::MIN,
        "jlreq-law-branch:excluded-prefix-retains-full-signed-weight-domain"
    );
    kani::cover!(
        prefix_weight == i32::MAX && suffix_weight == i32::MAX,
        "jlreq-law-branch:maximum-native-site-weights"
    );
    kani::cover!(suffix == 0, "jlreq-law-branch:zero-natural-suffix-body");
    kani::cover!(
        remainder == Remainder::Leading,
        "jlreq-law-branch:single-effective-site-leading-remainder"
    );
    kani::cover!(
        remainder == Remainder::Trailing,
        "jlreq-law-branch:single-effective-site-trailing-remainder"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn arbitrary_window() -> ExpansionWindow {
    if kani::any::<bool>() {
        ExpansionWindow::WholeLine
    } else {
        ExpansionWindow::FromBoundary { first: kani::any() }
    }
}

#[kani::proof]
fn expansion_window_intersection_keeps_exact_native_cutoffs_and_algebra() {
    let first = arbitrary_window();
    let second = arbitrary_window();
    let third = arbitrary_window();
    let actual = first.intersect(second);
    let expected = match (first, second) {
        (ExpansionWindow::WholeLine, window) | (window, ExpansionWindow::WholeLine) => window,
        (
            ExpansionWindow::FromBoundary { first: first_next },
            ExpansionWindow::FromBoundary { first: second_next },
        ) => ExpansionWindow::FromBoundary {
            first: first_next.max(second_next),
        },
    };
    kani::assert(
        actual == expected,
        "jlreq-law-assertion:intersection-retains-the-exact-complete-native-max-cutoff",
    );
    kani::assert(
        first.intersect(ExpansionWindow::WholeLine) == first
            && ExpansionWindow::WholeLine.intersect(first) == first,
        "jlreq-law-assertion:whole-line-is-a-two-sided-intersection-identity",
    );
    kani::assert(
        actual == second.intersect(first),
        "jlreq-law-assertion:observed-window-intersection-is-commutative",
    );
    kani::assert(
        actual.intersect(third) == first.intersect(second.intersect(third)),
        "jlreq-law-assertion:observed-window-intersection-is-associative",
    );
    kani::assert(
        first.intersect(first) == first,
        "jlreq-law-assertion:observed-window-intersection-is-idempotent",
    );
    let zero = ExpansionWindow::FromBoundary { first: usize::MIN };
    kani::assert(
        zero != ExpansionWindow::WholeLine
            && zero.intersect(ExpansionWindow::WholeLine) == zero
            && ExpansionWindow::WholeLine.intersect(zero) == zero,
        "jlreq-law-assertion:zero-cutoff-remains-a-distinct-window-state",
    );
    kani::cover!(
        first == ExpansionWindow::WholeLine && second == ExpansionWindow::WholeLine,
        "jlreq-law-branch:two-whole-line-windows"
    );
    kani::cover!(
        first == ExpansionWindow::WholeLine
            && matches!(second, ExpansionWindow::FromBoundary { .. }),
        "jlreq-law-branch:whole-line-before-pinned-window"
    );
    kani::cover!(
        matches!(first, ExpansionWindow::FromBoundary { .. })
            && second == ExpansionWindow::WholeLine,
        "jlreq-law-branch:whole-line-after-pinned-window"
    );
    kani::cover!(
        matches!(
            (first, second),
            (ExpansionWindow::FromBoundary { first: left }, ExpansionWindow::FromBoundary { first: right })
                if left == right
        ),
        "jlreq-law-branch:equal-native-pinned-cutoffs"
    );
    kani::cover!(
        matches!(
            (first, second),
            (ExpansionWindow::FromBoundary { first: left }, ExpansionWindow::FromBoundary { first: right })
                if left < right
        ),
        "jlreq-law-branch:increasing-native-pinned-cutoffs"
    );
    kani::cover!(
        matches!(
            (first, second),
            (ExpansionWindow::FromBoundary { first: left }, ExpansionWindow::FromBoundary { first: right })
                if left > right
        ),
        "jlreq-law-branch:reversed-native-pinned-cutoffs"
    );
    kani::cover!(
        first == zero && second == zero && third == zero,
        "jlreq-law-branch:three-zero-pinned-cutoffs"
    );
    kani::cover!(
        first == zero && second == ExpansionWindow::FromBoundary { first: usize::MAX },
        "jlreq-law-branch:zero-before-maximum-pinned-cutoff"
    );
    kani::cover!(
        first == ExpansionWindow::FromBoundary { first: usize::MAX } && second == zero,
        "jlreq-law-branch:maximum-before-zero-pinned-cutoff"
    );
    kani::cover!(
        first == ExpansionWindow::FromBoundary { first: usize::MAX }
            && second == ExpansionWindow::FromBoundary { first: usize::MAX },
        "jlreq-law-branch:equal-maximum-native-pinned-cutoffs"
    );
    kani::cover!(
        matches!(
            (first, second, third),
            (
                ExpansionWindow::FromBoundary { first: left },
                ExpansionWindow::FromBoundary { first: middle },
                ExpansionWindow::FromBoundary { first: right },
            ) if left < middle && middle < right
        ),
        "jlreq-law-branch:three-strictly-increasing-observed-cutoffs"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn intersected_expansion_projection_is_exact_and_never_reopens_a_site() {
    let first = arbitrary_window();
    let second = arbitrary_window();
    let boundary = kani::any::<usize>();
    let weight = kani::any::<i32>();
    let cap = kani::any::<i32>();
    let stage = kani::any::<u8>();
    let bounded = kani::any::<bool>().then_some((cap, stage));
    let residual = kani::any::<bool>();
    let site = if kani::any::<bool>() {
        ExpansionSite::None
    } else {
        ExpansionSite::Site {
            weight,
            bounded,
            residual,
        }
    };
    let actual = first.intersect(second).project(boundary, site);
    let first_projection = first.project(boundary, site);
    let second_projection = second.project(boundary, site);
    let either_excluded =
        first_projection == ExpansionSite::None || second_projection == ExpansionSite::None;
    kani::assert(
        actual == first.project(boundary, second_projection)
            && actual == second.project(boundary, first_projection),
        "jlreq-law-assertion:intersected-projection-equals-both-ordered-project-compositions",
    );
    kani::assert(
        !either_excluded || actual == ExpansionSite::None,
        "jlreq-law-assertion:intersection-never-reopens-a-site-excluded-by-either-window",
    );
    kani::assert(
        either_excluded || actual == site,
        "jlreq-law-assertion:intersection-retains-every-payload-field-when-both-windows-admit-it",
    );
    kani::assert(
        site != ExpansionSite::None || actual == ExpansionSite::None,
        "jlreq-law-assertion:intersection-never-creates-an-absent-site",
    );
    let zero = ExpansionWindow::FromBoundary { first: usize::MIN };
    kani::assert(
        zero.project(boundary, site) == ExpansionWindow::WholeLine.project(boundary, site),
        "jlreq-law-assertion:zero-cutoff-and-whole-line-have-equal-projections-without-state-reinterpretation",
    );
    let present = matches!(site, ExpansionSite::Site { .. });
    kani::cover!(
        site == ExpansionSite::None,
        "jlreq-law-branch:intersection-of-absent-site"
    );
    kani::cover!(
        present && first == ExpansionWindow::WholeLine && second == ExpansionWindow::WholeLine,
        "jlreq-law-branch:whole-line-intersection-keeps-present-site"
    );
    kani::cover!(
        present
            && first_projection == ExpansionSite::None
            && second_projection != ExpansionSite::None,
        "jlreq-law-branch:first-window-alone-excludes-site"
    );
    kani::cover!(
        present
            && first_projection != ExpansionSite::None
            && second_projection == ExpansionSite::None,
        "jlreq-law-branch:second-window-alone-excludes-site"
    );
    kani::cover!(
        present
            && first_projection == ExpansionSite::None
            && second_projection == ExpansionSite::None,
        "jlreq-law-branch:both-windows-exclude-site"
    );
    kani::cover!(
        present && !either_excluded,
        "jlreq-law-branch:both-windows-admit-present-site"
    );
    kani::cover!(
        present && first_projection == ExpansionSite::None && second == ExpansionWindow::WholeLine,
        "jlreq-law-branch:later-whole-line-window-cannot-reopen-earlier-prefix"
    );
    kani::cover!(
        present && boundary == usize::MIN && first == zero && second == zero,
        "jlreq-law-branch:zero-cutoffs-retain-zero-boundary"
    );
    kani::cover!(
        present
            && boundary == usize::MIN
            && first == zero
            && second == ExpansionWindow::FromBoundary { first: usize::MAX },
        "jlreq-law-branch:maximum-cutoff-excludes-minimum-boundary-after-zero-window"
    );
    kani::cover!(
        present
            && boundary == usize::MAX
            && first == ExpansionWindow::FromBoundary { first: usize::MAX }
            && second == ExpansionWindow::FromBoundary { first: usize::MAX },
        "jlreq-law-branch:maximum-cutoffs-retain-maximum-boundary"
    );
    kani::cover!(
        present
            && matches!(
                (first, second),
                (ExpansionWindow::FromBoundary { first: left }, ExpansionWindow::FromBoundary { first: right })
                    if left == boundary && right == boundary
            ),
        "jlreq-law-branch:equal-cutoffs-retain-their-first-admitted-boundary"
    );
    kani::cover!(
        present && !either_excluded && weight == i32::MIN && bounded == Some((i32::MIN, u8::MAX)),
        "jlreq-law-branch:intersection-retains-minimum-metrics-and-maximum-stage"
    );
    kani::cover!(
        present && !either_excluded && weight == i32::MAX && bounded == Some((i32::MAX, u8::MIN)),
        "jlreq-law-branch:intersection-retains-maximum-metrics-and-minimum-stage"
    );
    kani::cover!(
        present && !either_excluded && bounded.is_none() && residual,
        "jlreq-law-branch:intersection-retains-unbounded-residual-site"
    );
    kani::cover!(
        present && !either_excluded && bounded.is_some() && !residual,
        "jlreq-law-branch:intersection-retains-bounded-nonresidual-site"
    );
    kani::cover!(true, "jlreq-law-reached");
}
