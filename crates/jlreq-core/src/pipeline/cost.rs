// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Line-break cost arithmetic.

use crate::arith::{Em720, add_up_to, multiply_up_to, repeat_up_to};
use crate::paragraph::Paragraph;
use crate::style::AdjustmentPreference;
use crate::trace::SearchCost;

#[cfg(kani)]
mod kani_laws;

pub(super) const COST_CEILING: u64 = 4_611_686_018_427_387_903;

pub(super) const UNREACHED: SearchCost = SearchCost {
    overrun: u64::MAX,
    rest: u64::MAX,
};

pub(super) const NOTHING: SearchCost = SearchCost {
    overrun: 0,
    rest: 0,
};

const SHORTFALL_CAP_EMS: u64 = 1_000;
const LAST_LINE_WEIGHT: u64 = 1;
const NON_LAST_WEIGHT: u64 = 100;
const NON_LAST_WEIGHT_EVEN_TEXTURE: u64 = 200;
const HALF_UP_FACTOR: u64 = 2;

pub(super) const DISCRETIONARY_CHARGE: u64 = 5_184_000;
pub(super) const WARICHU_IMBALANCE_CHARGE: u64 = 51_840_000;
pub(super) const FORMULA_BEFORE_OPERATOR_CHARGE: u64 = 5_184_000_000;
pub(super) const FORMULA_BEFORE_OTHER_CHARGE: u64 = 10_368_000_000;
pub(super) const WIDOW_SHORTFALL_CHARGE: u64 = 51_840_000_000;

pub(super) const fn paragraph_em(paragraph: &Paragraph) -> i32 {
    crate::axis::segment_units(paragraph.text.size().inline())
}

pub(super) fn component_sum(first: u64, second: u64) -> u64 {
    add_up_to(first, second, COST_CEILING)
}

pub(super) fn cost_sum(first: SearchCost, second: SearchCost) -> SearchCost {
    SearchCost {
        overrun: component_sum(first.overrun, second.overrun),
        rest: component_sum(first.rest, second.rest),
    }
}

pub(super) fn line_overrun(delta: i64) -> u64 {
    match u64::try_from(delta) {
        Ok(_) => 0,
        Err(_) => delta.unsigned_abs().min(COST_CEILING),
    }
}

pub(super) fn line_shortfall(delta: i64, em: i32) -> u64 {
    let Ok(shortfall) = u64::try_from(delta) else {
        return 0;
    };
    let em = u64::from(em.unsigned_abs()).max(1);
    let parts_per_em = u64::from(Em720::PER_EM);
    let shortfall = shortfall.min(multiply_up_to(em, SHORTFALL_CAP_EMS, COST_CEILING));
    let numerator = add_up_to(
        multiply_up_to(shortfall, parts_per_em * HALF_UP_FACTOR, COST_CEILING),
        em,
        COST_CEILING,
    );
    numerator
        .checked_div(multiply_up_to(em, HALF_UP_FACTOR, COST_CEILING))
        .unwrap_or(0)
}

const fn badness_weight(is_last: bool, preference: AdjustmentPreference) -> u64 {
    if is_last {
        LAST_LINE_WEIGHT
    } else {
        match preference {
            AdjustmentPreference::LeastAdjustment => NON_LAST_WEIGHT,
            AdjustmentPreference::EvenTexture => NON_LAST_WEIGHT_EVEN_TEXTURE,
        }
    }
}

pub(super) fn line_badness(shortfall: u64, is_last: bool, preference: AdjustmentPreference) -> u64 {
    multiply_up_to(
        multiply_up_to(shortfall, shortfall, COST_CEILING),
        badness_weight(is_last, preference),
        COST_CEILING,
    )
}

pub(super) fn repeated_charge(count: usize, rate: u64) -> u64 {
    repeat_up_to(count, rate, COST_CEILING)
}
