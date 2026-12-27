// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Layout laws that must remain present when a harness or a branch disappears.

use super::{ASSERTION, BRANCH, Package};

struct LayoutLaw {
    harness: &'static str,
    assertions: &'static [&'static str],
    covers: &'static [&'static str],
}

const fn floor_minimality(harness: &'static str) -> LayoutLaw {
    LayoutLaw {
        harness,
        assertions: &[
            "floor-center-minimality-uses-the-exact-original-natural-gap",
            "positive-floor-center-minimality-has-valid-inverse-geometry",
            "floor-center-minimality-uses-the-exact-original-floor-candidate",
            "finite-floor-center-spacing-bounds-every-smaller-physical-candidate",
            "the-previous-floor-physical-spacing-cannot-fill-the-center-field",
            "every-smaller-nonnegative-physical-spacing-leaves-the-floor-center-field-short",
        ],
        covers: &[
            "zero-physical-spacing-is-strictly-short-in-the-floor-partition",
            "interior-smaller-physical-spacing-is-strictly-short-in-the-floor-partition",
            "immediately-previous-physical-spacing-is-strictly-short-in-the-floor-partition",
        ],
    }
}

const LAYOUT_LAWS: &[LayoutLaw] = &[
    LayoutLaw {
        harness: "pipeline::ruby::kani_laws::ruby_source_classes_for_latin",
        assertions: &["latin-source-classes-match-the-production-classifier"],
        covers: &["horizontal-source-class", "vertical-source-class"],
    },
    LayoutLaw {
        harness: "pipeline::ruby::kani_laws::ruby_source_classes_for_ideographs",
        assertions: &["ideographs-source-classes-match-the-production-classifier"],
        covers: &["horizontal-source-class", "vertical-source-class"],
    },
    LayoutLaw {
        harness: "pipeline::ruby::kani_laws::ruby_spacing_slots_use_the_actual_text_class_before_role_overrides",
        assertions: &[
            "slot-classes-apply-to-the-exact-characters-and-context",
            "actual-latin-text-slots-ignore-structural-role-labels",
            "japanese-text-keeps-a-slot-under-proportional-metrics",
        ],
        covers: &[
            "actual-text-horizontal",
            "actual-text-vertical",
            "actual-unit-symbol-roles",
            "actual-quantity-symbol-roles",
            "actual-latin-text",
            "actual-japanese-text",
        ],
    },
    LayoutLaw {
        harness: "pipeline::adjustment::center_growth::kani_laws::every_native_floor_center_has_exact_gap_and_gain_coordinates",
        assertions: &[
            "every-admitted-floor-input-is-generated-with-its-source-parity",
            "floor-coordinates-reconstruct-the-stop-measure-and-exact-spacing",
            "floor-coordinates-keep-every-native-field-component",
            "the-predecessor-belongs-to-the-tested-unsigned-domain",
        ],
        covers: &[
            "positive-even-floor-gap",
            "zero-odd-floor-gap",
            "floor-reconstruction-at-the-maximum-measure",
        ],
    },
    floor_minimality(
        "pipeline::adjustment::center_growth::kani_laws::positive_native_center_floor_even_spacing_is_minimal_for_every_smaller_amount",
    ),
    floor_minimality(
        "pipeline::adjustment::center_growth::kani_laws::positive_native_center_floor_odd_spacing_is_minimal_for_every_smaller_amount",
    ),
    LayoutLaw {
        harness: "pipeline::search::kani_laws::ordered_prefixes_price_every_start_before_the_terminal_cluster",
        assertions: &[
            "minimum-width-excludes-the-terminal-advance",
            "moving-the-start-forward-cannot-increase-the-width-floor",
            "empty-and-singleton-width-floors-are-zero",
        ],
        covers: &[
            "an-empty-internal-advance-preserves-the-bound",
            "an-earlier-start-can-increase-the-bound",
            "an-excluded-terminal-can-reach-the-signed-limit",
            "a-zero-origin-can-retain-the-largest-interior-bound",
        ],
    },
    LayoutLaw {
        harness: "pipeline::search::kani_laws::search_candidate_order_is_strict_total_and_overrun_first",
        assertions: &[
            "search-order-is-irreflexive",
            "distinct-search-ranks-have-one-order",
            "search-order-is-asymmetric",
            "search-order-is-transitive",
            "any-positive-overrun-loses-before-rest",
        ],
        covers: &[
            "start-breaks-equal-cost",
            "overrun-breaks-rank",
            "rest-breaks-equal-overrun",
            "strict-search-chain",
        ],
    },
    LayoutLaw {
        harness: "pipeline::search::kani_laws::search_pruning_threshold_matches_exact_wide_difference",
        assertions: &[
            "search-pruning-matches-exact-wide-threshold",
            "equal-overrun-remains-searchable",
            "fitting-lower-bound-remains-searchable",
        ],
        covers: &[
            "strictly-worse-lower-bound",
            "searchable-lower-bound",
            "exactly-fitting-lower-bound",
            "equal-overrun-lower-bound",
            "pruning-difference-underflows-i64",
            "pruning-overrun-reaches-cost-ceiling",
            "unreached-cost-remains-searchable",
        ],
    },
    LayoutLaw {
        harness: "pipeline::search::kani_laws::width_steps_charge_only_the_unspent_measurement",
        assertions: &["width-step-matches-the-exact-net-advance"],
        covers: &[
            "saturated-step-prices-less-than-the-original-body",
            "overdrawn-step-disables-pruning",
            "the-terminal-reserve-rejects-an-unsafe-prefix",
        ],
    },
    LayoutLaw {
        harness: "pipeline::search::kani_laws::terminal_space_and_body_fit_the_prefix_reserve",
        assertions: &["the-terminal-gap-pays-for-its-reduction"],
        covers: &[
            "a-terminal-gap-and-body-beside-an-interior",
            "the-line-spends-the-entire-terminal-reserve",
        ],
    },
    LayoutLaw {
        harness: "pipeline::search::kani_laws::pruned_width_lower_bound_cannot_improve_accumulated_search_cost",
        assertions: &[
            "the-cost-uses-at-least-the-constructed-minimum",
            "pruned-width-has-strictly-worse-accumulated-overrun",
            "pruned-width-cannot-improve-search-rank",
        ],
        covers: &[
            "pruned-actual-width",
            "retained-actual-width",
            "pruned-width-attains-lower-bound",
            "pruned-width-exceeds-lower-bound",
            "pruned-width-with-zero-prefix-overrun",
            "pruned-width-with-saturated-prefix-overrun",
            "pruned-actual-difference-underflows-i64",
        ],
    },
    LayoutLaw {
        harness: "pipeline::cost::kani_laws::line_badness_is_locally_monotone_and_exact_at_operational_limit",
        assertions: &[
            "bounded-line-badness-is-monotone",
            "bounded-line-badness-is-exact",
            "maximum-operational-line-badness-is-exact",
            "line-badness-saturates-at-the-ceiling",
        ],
        covers: &[
            "zero-line-shortfall",
            "maximum-symbolic-line-shortfall",
            "last-line-weight",
            "non-last-line-weight",
            "even-texture-weight",
            "least-adjustment-weight",
        ],
    },
    LayoutLaw {
        harness: "pipeline::cost::kani_laws::default_composition_cost_bound_fits_wide_accumulation",
        assertions: &["default-composition-cost-fits-u128"],
        covers: &["wide-cost-exceeds-u64"],
    },
    LayoutLaw {
        harness: "limits::kani_laws::transition_charges_match_exact_sums_and_preserve_progress",
        assertions: &[
            "native-transition-counts-fit-the-wide-oracle",
            "transition-admission-is-the-inclusive-exact-limit",
            "successful-transition-charge-is-exact",
            "positive-transition-charge-strictly-progresses",
            "transition-refusal-preserves-resource-and-bounded-observation",
        ],
        covers: &[
            "zero-charge-at-inclusive-limit",
            "positive-charge-reaches-exact-limit",
            "maximum-native-limit-is-admitted",
            "overflow-refused-even-with-maximum-limit",
            "representable-over-limit-charge-is-refused",
            "zero-charge-refuses-an-already-excessive-state",
        ],
    },
    LayoutLaw {
        harness: "pipeline::composition::pagination::kani_laws::a_retained_order_stays_optimal_for_a_common_suffix",
        assertions: &["preserve-the-optimum-at-the-cost-ceiling"],
        covers: &["uncapped", "overrun", "texture", "slack"],
    },
    LayoutLaw {
        harness: "region::kani_laws::three_line_region_geometry_matches_two_region_brute_force",
        assertions: &[
            "three-line-region-geometry-stays-within-budget",
            "three-line-region-geometry-matches-brute-force",
        ],
        covers: &[
            "geometry-first-boundary",
            "geometry-second-boundary",
            "geometry-earlier-boundary-wins-tie",
        ],
    },
    LayoutLaw {
        harness: "region::kani_laws::three_line_region_break_rules_match_two_region_brute_force",
        assertions: &[
            "region-break-penalties-match-independent-model",
            "three-line-region-breaks-stay-within-budget",
            "three-line-region-breaks-match-brute-force",
        ],
        covers: &[
            "first-break-costs-less",
            "second-break-costs-less",
            "break-tie-goes-to-earlier-boundary",
        ],
    },
    LayoutLaw {
        harness: "region::kani_laws::forced_region_boundaries_match_two_region_brute_force",
        assertions: &[
            "forced-region-boundaries-stay-within-budget",
            "forced-region-boundaries-match-brute-force",
            "forced-region-boundaries-have-no-avoidable-penalty",
        ],
        covers: &[
            "forced-boundary-after-first-line",
            "forced-boundary-after-second-line",
        ],
    },
    LayoutLaw {
        harness: "pipeline::placement::kani_laws::proportional_shares_preserve_total_quota_and_direction",
        assertions: &[
            "proportional-shares-preserve-the-eligible-total",
            "proportional-shares-stay-within-one-of-exact",
            "proportional-remainder-follows-the-chosen-direction",
            "fractional-sites-round-up-in-remainder-order",
        ],
        covers: &[
            "unequal-weights-leading",
            "unequal-weights-trailing",
            "no-positive-weight",
            "ignored-weight",
            "proportional-division-is-exact",
            "proportional-remainder",
            "proportional-trailing",
            "proportional-leading",
        ],
    },
];

pub(super) fn check(packages: &[Package], findings: &mut Vec<String>) {
    let core = packages.iter().find(|package| package.name == "jlreq-core");
    for law in LAYOUT_LAWS {
        let Some(proof) = core.and_then(|package| {
            package
                .harnesses
                .iter()
                .find(|proof| proof.id == law.harness)
        }) else {
            findings.push(format!(
                "jlreq-core lacks the required Kani proof `{}`",
                law.harness
            ));
            continue;
        };
        for (prefix, required, actual) in [
            (ASSERTION, law.assertions, &proof.assertions),
            (BRANCH, law.covers, &proof.covers),
        ] {
            for name in required {
                if !actual
                    .iter()
                    .any(|label| label.strip_prefix(prefix) == Some(*name))
                {
                    findings.push(format!("Kani proof `{}` lacks `{prefix}{name}`", proof.id));
                }
            }
        }
    }
}
