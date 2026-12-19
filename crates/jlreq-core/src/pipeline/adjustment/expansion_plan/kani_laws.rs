// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::axis::{Inline, WideExtent};

use super::{CenterGrowth, ExpansionPlan, ExpansionSite, ExpansionWindow};

const PARITY_BIT: i64 = 1;
const ORACLE_SECOND_STAGE: u8 = 2;
const ORACLE_THIRD_STAGE: u8 = 3;

struct PlanCase {
    plan: ExpansionPlan,
    window: ExpansionWindow,
    growth: Option<CenterGrowth>,
}

fn arbitrary_window() -> ExpansionWindow {
    if kani::any::<bool>() {
        ExpansionWindow::WholeLine
    } else {
        ExpansionWindow::FromBoundary {
            first: kani::any::<usize>(),
        }
    }
}

fn arbitrary_site() -> ExpansionSite {
    if kani::any::<bool>() {
        ExpansionSite::None
    } else {
        ExpansionSite::Site {
            weight: kani::any::<i32>(),
            bounded: kani::any::<bool>().then_some((kani::any::<i32>(), kani::any::<u8>())),
            residual: kani::any::<bool>(),
        }
    }
}

fn arbitrary_plan() -> PlanCase {
    let window = arbitrary_window();
    let growth = kani::any::<bool>()
        .then(|| {
            CenterGrowth::new(
                WideExtent::<Inline>::from_wide(kani::any::<i64>()),
                WideExtent::from_wide(kani::any::<i64>()),
            )
        })
        .flatten();
    match growth {
        Some(growth) => {
            let first = kani::any::<usize>();
            PlanCase {
                plan: ExpansionPlan::centered(first, growth),
                window: ExpansionWindow::FromBoundary { first },
                growth: Some(growth),
            }
        },
        None => PlanCase {
            plan: ExpansionPlan::linear(window),
            window,
            growth: None,
        },
    }
}

#[kani::proof]
fn linear_expansion_plan_preserves_every_native_need_and_site() {
    let window = arbitrary_window();
    let boundary = kani::any::<usize>();
    let need = kani::any::<i64>();
    let site = arbitrary_site();
    let plan = ExpansionPlan::linear(window);
    kani::assert(
        plan.spacing_for(need) == need,
        "jlreq-law-assertion:linear-expansion-plan-preserves-the-complete-native-deficit",
    );
    kani::assert(
        plan.project(boundary, site) == window.project(boundary, site),
        "jlreq-law-assertion:linear-expansion-plan-preserves-the-exact-source-window-projection",
    );
    kani::assert(
        plan.project(boundary, ExpansionSite::None) == ExpansionSite::None,
        "jlreq-law-assertion:linear-expansion-plan-does-not-create-an-absent-site",
    );
    kani::cover!(
        need == i64::MIN,
        "jlreq-law-branch:linear-plan-minimum-native-deficit"
    );
    kani::cover!(
        need == i64::MAX,
        "jlreq-law-branch:linear-plan-maximum-native-deficit"
    );
    kani::cover!(need == 0, "jlreq-law-branch:linear-plan-zero-deficit");
    kani::cover!(
        boundary == usize::MIN,
        "jlreq-law-branch:linear-plan-zero-boundary"
    );
    kani::cover!(
        boundary == usize::MAX,
        "jlreq-law-branch:linear-plan-maximum-boundary"
    );
    kani::cover!(
        matches!(window, ExpansionWindow::WholeLine),
        "jlreq-law-branch:linear-whole-line-plan"
    );
    kani::cover!(
        matches!(window, ExpansionWindow::FromBoundary { first } if boundary < first),
        "jlreq-law-branch:linear-plan-excludes-prefix-site"
    );
    kani::cover!(
        matches!(window, ExpansionWindow::FromBoundary { first } if boundary == first),
        "jlreq-law-branch:linear-plan-includes-exact-first-boundary"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn center_expansion_plan_couples_suffix_projection_to_the_actual_curve() {
    let extent = kani::any::<i64>() & i64::MAX;
    let gap = kani::any::<i64>() & i64::MAX;
    let growth = CenterGrowth::new(
        WideExtent::<Inline>::from_wide(extent),
        WideExtent::from_wide(gap),
    );
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:center-plan-admits-every-nonnegative-native-extent-and-gap",
    );
    let Some(growth) = growth else { return };
    let first = kani::any::<usize>();
    let boundary = kani::any::<usize>();
    let need = kani::any::<i64>();
    let site = arbitrary_site();
    let window = ExpansionWindow::FromBoundary { first };
    let plan = ExpansionPlan::centered(first, growth);
    kani::assert(
        plan.project(boundary, site) == window.project(boundary, site),
        "jlreq-law-assertion:center-response-is-coupled-to-its-complete-native-suffix-boundary",
    );
    kani::assert(
        plan.spacing_for(need) == growth.spacing_for(need),
        "jlreq-law-assertion:center-plan-uses-the-actual-center-growth-response",
    );
    kani::assert(
        need > 0 || plan.spacing_for(need) == need,
        "jlreq-law-assertion:center-plan-preserves-every-nonpositive-native-adjustment",
    );
    kani::assert(
        plan.project(boundary, ExpansionSite::None) == ExpansionSite::None,
        "jlreq-law-assertion:center-plan-does-not-create-an-absent-site",
    );
    kani::cover!(
        extent == i64::MAX && gap == i64::MAX,
        "jlreq-law-branch:center-plan-maximum-native-geometry"
    );
    kani::cover!(
        extent == 0 && gap == 0,
        "jlreq-law-branch:center-plan-zero-geometry"
    );
    kani::cover!(
        extent & PARITY_BIT == 0 && need > 0,
        "jlreq-law-branch:center-plan-even-extent-positive-deficit"
    );
    kani::cover!(
        extent & PARITY_BIT != 0 && need > 0,
        "jlreq-law-branch:center-plan-odd-extent-positive-deficit"
    );
    kani::cover!(
        first == usize::MIN && boundary == first,
        "jlreq-law-branch:center-plan-keeps-zero-suffix-boundary"
    );
    kani::cover!(
        first == usize::MAX && boundary < first,
        "jlreq-law-branch:center-plan-keeps-maximum-suffix-boundary"
    );
    kani::cover!(
        need == i64::MIN,
        "jlreq-law-branch:center-plan-minimum-native-deficit"
    );
    kani::cover!(
        need == i64::MAX,
        "jlreq-law-branch:center-plan-maximum-native-deficit"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn expansion_plan_intersection_never_reopens_sites_and_selects_the_latest_center() {
    let current = arbitrary_plan();
    let additional = arbitrary_plan();
    let boundary = kani::any::<usize>();
    let need = kani::any::<i64>();
    let site = arbitrary_site();
    let actual = current.plan.intersect(additional.plan);
    let expected_window = current.window.intersect(additional.window);
    let expected_growth = additional.growth.or(current.growth);
    let expected_spacing = match expected_growth {
        Some(growth) => growth.spacing_for(need),
        None => need,
    };
    kani::assert(
        actual.project(boundary, site) == expected_window.project(boundary, site),
        "jlreq-law-assertion:plan-intersection-keeps-the-exact-existing-window-intersection",
    );
    kani::assert(
        actual.project(boundary, site)
            == additional
                .plan
                .project(boundary, current.plan.project(boundary, site)),
        "jlreq-law-assertion:plan-intersection-is-exact-projection-composition",
    );
    kani::assert(
        actual.project(boundary, site) == ExpansionSite::None
            || (current.plan.project(boundary, site) == site
                && additional.plan.project(boundary, site) == site),
        "jlreq-law-assertion:plan-intersection-never-reopens-either-excluded-site",
    );
    kani::assert(
        actual.spacing_for(need) == expected_spacing,
        "jlreq-law-assertion:plan-intersection-retains-an-earlier-center-or-selects-the-latest-one",
    );
    kani::assert(
        current.plan.intersect(current.plan) == current.plan,
        "jlreq-law-assertion:plan-intersection-is-idempotent-in-window-and-response",
    );
    let identity = ExpansionPlan::linear(ExpansionWindow::WholeLine);
    kani::assert(
        current.plan.intersect(identity) == current.plan
            && identity.intersect(current.plan) == current.plan,
        "jlreq-law-assertion:linear-whole-line-is-a-two-sided-plan-intersection-identity",
    );
    kani::cover!(
        current.growth.is_none() && additional.growth.is_none(),
        "jlreq-law-branch:intersect-two-linear-plans"
    );
    kani::cover!(
        current.growth.is_some() && additional.growth.is_none(),
        "jlreq-law-branch:intersect-linear-retains-earlier-center"
    );
    kani::cover!(
        current.growth.is_none() && additional.growth.is_some(),
        "jlreq-law-branch:intersect-new-center-replaces-linear-response"
    );
    kani::cover!(
        current.growth.is_some()
            && additional.growth.is_some()
            && current.growth != additional.growth,
        "jlreq-law-branch:intersect-distinct-new-center-replaces-earlier-center"
    );
    kani::cover!(
        matches!(current.window, ExpansionWindow::FromBoundary { first } if boundary < first),
        "jlreq-law-branch:current-plan-prefix-stays-excluded"
    );
    kani::cover!(
        matches!(additional.window, ExpansionWindow::FromBoundary { first } if boundary < first),
        "jlreq-law-branch:additional-plan-prefix-stays-excluded"
    );
    kani::cover!(
        boundary == usize::MAX && need == i64::MAX,
        "jlreq-law-branch:intersect-maximum-native-boundary-and-deficit"
    );
    kani::cover!(
        boundary == usize::MIN && need == i64::MIN,
        "jlreq-law-branch:intersect-zero-boundary-and-minimum-native-deficit"
    );
    kani::cover!(true, "jlreq-law-reached");
}

fn capacity_oracle(site: ExpansionSite) -> i128 {
    match site {
        ExpansionSite::None => 0,
        ExpansionSite::Site {
            bounded, residual, ..
        } => match bounded {
            _ if residual => i128::from(i32::MAX),
            Some((_, ORACLE_SECOND_STAGE | ORACLE_THIRD_STAGE)) => i128::from(i32::MAX),
            Some((cap, 1)) => i128::from(cap).max(0),
            Some(_) | None => 0,
        },
    }
}

fn prefix_projection(plan: ExpansionPlan, boundary: usize, site: ExpansionSite) -> ExpansionSite {
    match plan.response {
        super::ExpansionResponse::Center {
            prefix: Some(prefix),
            ..
        } => prefix.project(boundary, site),
        super::ExpansionResponse::Linear
        | super::ExpansionResponse::Center { prefix: None, .. } => ExpansionSite::None,
    }
}

#[kani::proof]
#[kani::solver(minisat)]
fn prefix_constructor_and_site_capacity_match_the_full_native_integer_contract() {
    let first = kani::any::<usize>();
    let end = kani::any::<usize>();
    let cursor = kani::any::<i64>();
    let stop = kani::any::<i64>();
    let actual = super::PrefixExpansion::new(
        first,
        end,
        crate::axis::WideOffset::from_wide(cursor),
        crate::axis::WideOffset::from_wide(stop),
    );
    kani::assert(
        actual.is_some() == (first < end && cursor < stop),
        "jlreq-law-assertion:prefix-constructor-admits-exactly-ordered-boundaries-and-strict-native-stops",
    );
    if let Some(prefix) = actual {
        let expected = (i128::from(stop) - i128::from(cursor))
            .clamp(i128::from(i64::MIN), i128::from(i64::MAX))
            - 1;
        kani::assert(
            i128::from(prefix.capacity()) == expected && prefix.first == first && prefix.end == end,
            "jlreq-law-assertion:prefix-constructor-preserves-boundaries-and-ordered-saturating-selector-quota",
        );
        kani::assert(
            prefix.capacity() >= 0
                && i128::from(prefix.capacity()) < i128::from(stop) - i128::from(cursor),
            "jlreq-law-assertion:prefix-quota-is-nonnegative-and-strictly-below-the-mathematical-stop-distance",
        );
    }
    let site = arbitrary_site();
    let capacity = super::site_capacity(site);
    kani::assert(
        i128::from(capacity) == capacity_oracle(site)
            && capacity >= 0
            && capacity <= i64::from(i32::MAX),
        "jlreq-law-assertion:site-capacity-exactly-classifies-bounded-residual-and-absent-native-sites",
    );
    kani::cover!(
        cursor == i64::MIN && stop == i64::MAX && first < end,
        "jlreq-law-branch:prefix-selector-distance-exceeds-native-wide-capacity"
    );
    kani::cover!(
        cursor < stop && stop - 1 == cursor && first < end,
        "jlreq-law-branch:strict-prefix-selector-has-zero-quota"
    );
    kani::cover!(
        matches!(site, ExpansionSite::Site { bounded: Some((cap, 1)), residual: false, .. } if cap < 0),
        "jlreq-law-branch:negative-private-bounded-capacity-is-not-available"
    );
    kani::cover!(
        matches!(
            site,
            ExpansionSite::Site {
                bounded: Some((_, ORACLE_SECOND_STAGE | ORACLE_THIRD_STAGE)),
                residual: false,
                ..
            }
        ),
        "jlreq-law-branch:later-bounded-stage-also-provides-residual-capacity"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn prefix_plan_intersection_preserves_hard_exclusions_and_disjoint_projection() {
    let first = kani::any::<usize>();
    let end = kani::any::<usize>();
    let next = kani::any::<usize>();
    kani::assume(first < end);
    let prefix = super::PrefixExpansion::new(
        first,
        end,
        crate::axis::WideOffset::zero(),
        crate::axis::WideOffset::from_wide(1),
    );
    let growth = CenterGrowth::new(WideExtent::<Inline>::zero(), WideExtent::zero());
    kani::assert(
        prefix.is_some() && growth.is_some(),
        "jlreq-law-assertion:projection-contract-constructs-valid-source-prefix-and-growth",
    );
    let (Some(prefix), Some(growth)) = (prefix, growth) else {
        return;
    };
    let center = ExpansionPlan::centered_with_prefix(next, growth, Some(prefix));
    let hard = arbitrary_window();
    let linear = ExpansionPlan::linear(hard);
    let plan = linear.intersect(center);
    let boundary = kani::any::<usize>();
    let site = arbitrary_site();
    let expected = if end <= next && boundary >= first && boundary < end {
        hard.project(boundary, site)
    } else {
        ExpansionSite::None
    };
    kani::assert(
        prefix_projection(plan, boundary, site) == expected,
        "jlreq-law-assertion:prefix-projection-retains-the-exact-original-range-intersected-with-hard-window",
    );
    kani::assert(
        plan == center.intersect(linear) && plan.intersect(plan) == plan,
        "jlreq-law-assertion:hard-window-intersection-is-order-independent-and-idempotent-for-prefix-plans",
    );
    kani::assert(
        hard.project(boundary, site) != ExpansionSite::None
            || (prefix_projection(plan, boundary, site) == ExpansionSite::None
                && plan.project(boundary, site) == ExpansionSite::None),
        "jlreq-law-assertion:neither-prefix-nor-suffix-reopens-a-hard-excluded-site",
    );
    kani::assert(
        prefix_projection(plan, boundary, site) == ExpansionSite::None
            || plan.project(boundary, site) == ExpansionSite::None,
        "jlreq-law-assertion:effective-prefix-and-preferred-suffix-projections-are-disjoint",
    );
    kani::cover!(
        end > next,
        "jlreq-law-branch:overlapping-prefix-construction-is-refused"
    );
    kani::cover!(
        end <= next
            && boundary >= first
            && boundary < end
            && matches!(hard, ExpansionWindow::WholeLine),
        "jlreq-law-branch:eligible-prefix-is-retained-before-the-preferred-suffix"
    );
    kani::cover!(
        matches!(hard, ExpansionWindow::FromBoundary { first: hard_first } if hard_first >= end),
        "jlreq-law-branch:earlier-hard-window-removes-the-entire-prefix"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
#[kani::unwind(5)]
fn three_symbolic_sites_preserve_suffix_priority_prefix_quota_and_floor_budget() {
    let content_amount = kani::any::<i32>();
    let gap = kani::any::<i32>();
    let need = kani::any::<i32>();
    let quota = kani::any::<i32>();
    kani::assume(content_amount >= 0 && gap >= 0 && need > 0 && quota >= 0);
    let total = i64::from(need) + i64::from(gap);
    kani::assume(total <= i64::from(i32::MAX));
    let next = kani::any::<usize>();
    kani::assume(next > 0 && next <= 3);
    let prefix = super::PrefixExpansion::new(
        0,
        next,
        crate::axis::WideOffset::zero(),
        crate::axis::WideOffset::from_wide(i64::from(quota) + 1),
    );
    let growth = CenterGrowth::new(
        WideExtent::<Inline>::from_wide(i64::from(content_amount)),
        WideExtent::from_wide(i64::from(gap)),
    );
    kani::assert(
        prefix.is_some() && growth.is_some(),
        "jlreq-law-assertion:three-site-allocation-has-valid-finite-source-geometry",
    );
    let (Some(prefix), Some(growth)) = (prefix, growth) else {
        return;
    };
    let plan = ExpansionPlan::centered_with_prefix(next, growth, Some(prefix));
    let sites = [arbitrary_site(), arbitrary_site(), arbitrary_site()];
    let c0 = capacity_oracle(sites[0]);
    let c1 = capacity_oracle(sites[1]);
    let c2 = capacity_oracle(sites[2]);
    let suffix_capacity = if next == 1 {
        c1 + c2
    } else if next == 2 {
        c2
    } else {
        0
    };
    let prefix_capacity = (if next == 1 {
        c0
    } else if next == 2 {
        c0 + c1
    } else {
        c0 + c1 + c2
    })
    .min(i128::from(quota));
    let response =
        (2 * i128::from(need) + i128::from(content_amount) % 2 - 1).min(i128::from(total));
    let actual = plan.allocation_for(i64::from(need), &sites);
    kani::assert(
        i128::from(plan.spacing_for(i64::from(need))) == response
            && growth.floor_spacing_for(i64::from(need)) == total,
        "jlreq-law-assertion:finite-three-site-allocation-uses-the-actual-center-and-floor-responses",
    );
    let assigned_prefix = actual.prefix.map_or(0, |(_, amount)| amount);
    if suffix_capacity >= response {
        kani::assert(
            actual.prefix.is_none() && i128::from(actual.suffix) == response,
            "jlreq-law-assertion:sufficient-suffix-capacity-keeps-the-original-suffix-only-priority",
        );
    } else {
        kani::assert(
            actual.prefix.is_some()
                && i128::from(actual.suffix) == suffix_capacity
                && actual
                    .prefix
                    .is_some_and(|(returned, _)| returned == prefix)
                && i128::from(assigned_prefix)
                    == (i128::from(total) - suffix_capacity).min(prefix_capacity),
            "jlreq-law-assertion:insufficient-suffix-uses-exactly-the-available-floor-route-prefix-budget",
        );
    }
    kani::assert(
        actual.suffix >= 0
            && assigned_prefix >= 0
            && i128::from(actual.suffix) <= suffix_capacity
            && i128::from(assigned_prefix) <= prefix_capacity
            && assigned_prefix <= i64::from(quota)
            && actual.suffix + assigned_prefix <= total,
        "jlreq-law-assertion:three-site-allocation-never-exceeds-either-capacity-selector-quota-or-total-floor-budget",
    );
    kani::assert(
        suffix_capacity >= response
            || suffix_capacity + prefix_capacity < i128::from(total)
            || actual.suffix + assigned_prefix == total,
        "jlreq-law-assertion:sufficient-combined-three-site-capacity-fills-the-complete-floor-budget",
    );
    kani::cover!(
        suffix_capacity == 0 && prefix_capacity >= i128::from(total),
        "jlreq-law-branch:zero-suffix-capacity-is-repaired-by-a-legal-prefix"
    );
    kani::cover!(
        suffix_capacity > 0
            && suffix_capacity < response
            && suffix_capacity + prefix_capacity >= i128::from(total),
        "jlreq-law-branch:bounded-nonzero-suffix-combines-with-enough-prefix"
    );
    kani::cover!(
        suffix_capacity < response && suffix_capacity + prefix_capacity < i128::from(total),
        "jlreq-law-branch:insufficient-combined-capacity-stays-within-its-real-budget"
    );
    kani::cover!(
        suffix_capacity >= response,
        "jlreq-law-branch:sufficient-suffix-does-not-reopen-the-prefix"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn native_prefix_quota_preserves_the_actual_strict_stop_selector() {
    let cursor = kani::any::<i32>();
    let stop = kani::any::<i32>();
    kani::assume(cursor < stop);
    let prefix = super::PrefixExpansion::new(
        0,
        1,
        crate::axis::WideOffset::from_wide(i64::from(cursor)),
        crate::axis::WideOffset::from_wide(i64::from(stop)),
    );
    kani::assert(
        prefix.is_some(),
        "jlreq-law-assertion:every-ordered-signed-native-selector-has-a-source-prefix-quota",
    );
    let Some(prefix) = prefix else { return };
    let amount = kani::any::<i64>();
    kani::assume(amount >= 0 && amount <= prefix.capacity());
    let moved = crate::axis::WideOffset::<Inline>::from_wide(i64::from(cursor))
        .advanced_by(WideExtent::from_wide(amount));
    kani::assert(
        i128::from(prefix.capacity()) == i128::from(stop) - i128::from(cursor) - 1,
        "jlreq-law-assertion:native-prefix-quota-is-the-exact-integer-strict-selector-margin",
    );
    kani::assert(
        moved == crate::axis::WideOffset::from_wide(i64::from(cursor) + amount)
            && moved < crate::axis::WideOffset::from_wide(i64::from(stop)),
        "jlreq-law-assertion:every-within-quota-native-prefix-advance-preserves-the-actual-strict-selector",
    );
    kani::cover!(
        amount == prefix.capacity(),
        "jlreq-law-branch:maximum-legal-prefix-stops-one-unit-before-the-selected-stop"
    );
    kani::cover!(
        cursor == i32::MIN && stop == i32::MAX,
        "jlreq-law-branch:selector-refinement-retains-the-complete-signed-native-domain"
    );
    kani::cover!(
        amount == 0,
        "jlreq-law-branch:zero-prefix-preserves-the-original-selected-stop"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::solver(minisat)]
fn native_center_floor_spacing_matches_the_complete_saturating_integer_sum() {
    let content = WideExtent::<Inline>::from_wide(kani::any::<i64>());
    let gap = kani::any::<i64>();
    let need = kani::any::<i64>();
    kani::assume(content >= WideExtent::zero() && gap >= 0);
    let growth = CenterGrowth::new(content, WideExtent::from_wide(gap));
    kani::assert(
        growth.is_some(),
        "jlreq-law-assertion:floor-response-accepts-every-nonnegative-native-width-and-gap",
    );
    let Some(growth) = growth else { return };
    let sum = i128::from(need) + i128::from(gap);
    let expected = sum.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    kani::assert(
        i128::from(growth.floor_spacing_for(need)) == expected,
        "jlreq-law-assertion:floor-response-is-exactly-the-full-native-saturating-deficit-plus-gap",
    );
    kani::cover!(
        need == i64::MIN,
        "jlreq-law-branch:floor-response-retains-the-minimum-signed-native-deficit"
    );
    kani::cover!(
        gap == i64::MAX,
        "jlreq-law-branch:floor-response-retains-the-maximum-native-gap"
    );
    kani::cover!(
        sum > i128::from(i64::MAX),
        "jlreq-law-branch:floor-response-saturates-positive-overflow"
    );
    kani::cover!(
        need > 0 && sum <= i128::from(i32::MAX),
        "jlreq-law-branch:floor-response-is-exact-in-the-positive-finite-line-domain"
    );
    kani::cover!(
        content == WideExtent::zero() && gap == 0,
        "jlreq-law-branch:floor-response-covers-zero-width-and-zero-gap"
    );
    kani::cover!(true, "jlreq-law-reached");
}
