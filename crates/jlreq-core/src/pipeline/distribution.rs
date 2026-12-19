// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{vec, vec::Vec};

use crate::style::Remainder;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RemainderRule {
    FractionalShares,
    PositiveWeights,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RemainderCandidate {
    Ineligible,
    Integral,
    Fractional,
}

impl RemainderCandidate {
    pub(super) const fn new(weight: i128, fractional: bool) -> Self {
        if weight <= 0_i128 {
            Self::Ineligible
        } else if fractional {
            Self::Fractional
        } else {
            Self::Integral
        }
    }
}

impl RemainderRule {
    pub(super) const fn accepts(self, candidate: RemainderCandidate) -> bool {
        match self {
            Self::FractionalShares => matches!(candidate, RemainderCandidate::Fractional),
            Self::PositiveWeights => !matches!(candidate, RemainderCandidate::Ineligible),
        }
    }
}

fn hand_out<'a>(sites: impl Iterator<Item = (&'a mut i64, &'a bool)>, mut left: i128) -> bool {
    for (share, eligible) in sites {
        if left == 0_i128 {
            break;
        }
        if *eligible {
            let Some(incremented) = share.checked_add(1_i64) else {
                return false;
            };
            let Some(remaining) = left.checked_sub(1_i128) else {
                return false;
            };
            *share = incremented;
            left = remaining;
        }
    }
    left == 0_i128
}

pub(super) fn hand_out_remainder(
    shares: &mut [i64],
    eligible: &[bool],
    left: i128,
    remainder: Remainder,
) -> bool {
    if shares.len() != eligible.len() {
        return false;
    }
    let sites = shares.iter_mut().zip(eligible);
    match remainder {
        Remainder::Leading => hand_out(sites, left),
        Remainder::Trailing => hand_out(sites.rev(), left),
    }
}

pub(super) fn proportional_distribution(
    total: i64,
    weights: &[i64],
    remainder: Remainder,
    rule: RemainderRule,
) -> Vec<i64> {
    if total <= 0_i64 {
        return vec![0_i64; weights.len()];
    }
    let weight_sum: i128 = weights
        .iter()
        .map(|weight| i128::from((*weight).max(0_i64)))
        .sum();
    if weight_sum == 0_i128 {
        return vec![0_i64; weights.len()];
    }
    let total = i128::from(total);
    let mut eligible = Vec::with_capacity(weights.len());
    let mut shares: Vec<i64> = weights
        .iter()
        .map(|weight| {
            let weight = i128::from((*weight).max(0_i64));
            let scaled = total.checked_mul(weight).unwrap_or_default();
            let share = scaled.checked_div(weight_sum).unwrap_or_default();
            let fractional = scaled
                .checked_rem(weight_sum)
                .is_some_and(|residue| residue != 0_i128);
            eligible.push(rule.accepts(RemainderCandidate::new(weight, fractional)));
            match i64::try_from(share) {
                Ok(share) => share,
                Err(_) => 0_i64,
            }
        })
        .collect();
    let assigned: i128 = shares.iter().map(|share| i128::from(*share)).sum();
    let left = total.checked_sub(assigned).unwrap_or_default();
    let complete = hand_out_remainder(&mut shares, &eligible, left, remainder);
    debug_assert!(complete);
    shares
}
