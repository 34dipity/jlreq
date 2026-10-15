// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::arith::Em720;
use crate::limits::CompositionLimits;
use crate::style::AdjustmentPreference;

use super::{COST_CEILING, SHORTFALL_CAP_EMS, badness_weight, line_badness};

#[kani::proof]
fn line_badness_is_locally_monotone_and_exact_at_operational_limit() {
    let maximum = SHORTFALL_CAP_EMS * u64::from(Em720::PER_EM);
    let shortfall = u64::from(kani::any::<u8>());
    let is_last = kani::any::<bool>();
    let even_texture = kani::any::<bool>();
    let preference = if even_texture {
        AdjustmentPreference::EvenTexture
    } else {
        AdjustmentPreference::LeastAdjustment
    };
    let badness = line_badness(shortfall, is_last, preference);
    let next = shortfall + 1;
    let next_badness = line_badness(next, is_last, preference);
    let exact = shortfall
        .checked_mul(shortfall)
        .and_then(|square| square.checked_mul(badness_weight(is_last, preference)));

    kani::assert(
        badness <= next_badness,
        "jlreq-law-assertion:bounded-line-badness-is-monotone",
    );
    kani::assert(
        exact == Some(badness) && badness < COST_CEILING,
        "jlreq-law-assertion:bounded-line-badness-is-exact",
    );
    let maximum_exact = maximum * maximum * badness_weight(is_last, preference);
    kani::assert(
        line_badness(maximum, is_last, preference) == maximum_exact && maximum_exact < COST_CEILING,
        "jlreq-law-assertion:maximum-operational-line-badness-is-exact",
    );
    kani::assert(
        line_badness(u64::MAX, is_last, preference) == COST_CEILING,
        "jlreq-law-assertion:line-badness-saturates-at-the-ceiling",
    );
    kani::cover!(shortfall == 0, "jlreq-law-branch:zero-line-shortfall");
    kani::cover!(
        shortfall == u64::from(u8::MAX),
        "jlreq-law-branch:maximum-symbolic-line-shortfall"
    );
    kani::cover!(is_last, "jlreq-law-branch:last-line-weight");
    kani::cover!(!is_last, "jlreq-law-branch:non-last-line-weight");
    kani::cover!(even_texture, "jlreq-law-branch:even-texture-weight");
    kani::cover!(!even_texture, "jlreq-law-branch:least-adjustment-weight");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn default_composition_cost_bound_fits_wide_accumulation() {
    let Ok(clusters) = u128::try_from(CompositionLimits::DEFAULT_MAX_CLUSTERS) else {
        return;
    };
    let total = u128::from(COST_CEILING).checked_mul(clusters);

    kani::assert(
        total.is_some(),
        "jlreq-law-assertion:default-composition-cost-fits-u128",
    );
    kani::cover!(
        total.is_some_and(|value| value > u128::from(u64::MAX)),
        "jlreq-law-branch:wide-cost-exceeds-u64"
    );
    kani::cover!(true, "jlreq-law-reached");
}
