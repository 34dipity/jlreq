// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Connect the stage-two ceiling, bounded passes and residual eligibility to their Lean definitions.
//!
//! The syntax check fixes the class selector, scaling chain, denominator and rounding.
//! The numerator comes from the active Rust expression.
//! The theorem bounds the product and result on the nonnegative native domain.

use syn::visit::Visit;

use super::center::{Error, definitions, primitives, required};
use super::{Entry, Tree};
use crate::{smt, syntax};

const ROOT: &str = "crates/jlreq-core/src/lib.rs";
const ARITHMETIC: &str = "crates/jlreq-core/src/arith.rs";
const ADJUSTMENT: &str = "crates/jlreq-core/src/pipeline/adjustment.rs";
const MODEL: &str = "proofs/lean/Jlreq/Expansion.lean";

/// The supported branch has one numeric expression outside the class pattern macro.
#[derive(Default)]
struct Numerators<'ast>(Vec<&'ast syn::LitInt>);

impl<'ast> Visit<'ast> for Numerators<'ast> {
    fn visit_lit_int(&mut self, value: &'ast syn::LitInt) {
        self.0.push(value);
    }
}

fn numerator(text: &str) -> Result<u16, Error> {
    let file = syntax::parse_file(text).map_err(|error| Error::Syntax(error.to_string()))?;
    let mut found = Numerators::default();
    for item in &file.items {
        if let syn::Item::Fn(function) = item {
            if function.sig.ident == "expansion_ceiling" {
                found.visit_block(&function.block);
            }
        }
    }
    let [literal] = found.0.as_slice() else {
        return Err(Error::Unsupported("third-em numerator"));
    };
    literal
        .base10_parse()
        .map_err(|error| Error::Syntax(error.to_string()))
}

pub(super) fn check(tree: &Tree, entries: &[Entry]) -> Result<(), Error> {
    if !tree.paths.contains(ROOT) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    if !entries.iter().any(|entry| {
        entry.name == "Jlreq.Expansion.third_ceiling"
            && entry.model == "Jlreq.Expansion.third"
            && entry.rust == "expansion_ceiling"
    }) {
        return Err(Error::Missing("third-em ceiling".to_owned()));
    }
    smt::core_module_link(required(tree, ROOT)?, "arith")
        .map_err(|error| Error::Syntax(error.to_string()))?;
    let text = required(tree, ADJUSTMENT)?;
    let units = numerator(text)?.to_string();
    primitives(text, &SELECTOR.replace("UNITS", &units))?;
    primitives(required(tree, ARITHMETIC)?, SCALING)?;
    definitions(tree, MODEL, "Expansion", &RESOLVED.replace("UNITS", &units))?;
    primitives(text, LEVEL_CALLER)?;
    check_stages(tree, entries, text)
}

const RESOLVED: &str = "def third (size : Nat) : Nat :=
  size * UNITS / 720 + if size * UNITS % 720 = 0 then 0 else 1";

const SELECTOR: &str = r"
pub(super) fn expansion_ceiling(
    style: &Style,
    classes: crate::spec::ClassPair,
    weight: i32,
    table: i32,
) -> i32 {
    let crate::spec::ClassPair { before, after } = classes;
    if !matches!((before, after), (19, 27) | (27, 19)) {
        return table;
    }
    match style.japanese_latin_expansion_ceiling() {
        JapaneseLatinExpansionCeiling::HalfEm => half_rounded_up(weight),
        JapaneseLatinExpansionCeiling::ThirdEm => {
            crate::arith::Em720::new(UNITS).resolve_units(weight)
        },
        JapaneseLatinExpansionCeiling::Rigid => quarter_rounded_up(weight),
    }
}
";

const SCALING: &str = r"
use core::num::{NonZeroI64, NonZeroU64};
pub(crate) fn ceil_div_nonneg(numerator: u64, denominator: NonZeroU64) -> u64 {
    let denominator = denominator.get();
    let quotient = match numerator.checked_div(denominator) {
        Some(value) => value,
        None => return 0_u64,
    };
    let remainder = match numerator.checked_rem(denominator) {
        Some(value) => value,
        None => return 0_u64,
    };
    match quotient.checked_add(u64::from(remainder != 0_u64)) {
        Some(value) => value,
        None => u64::MAX,
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Em720(u16);

impl Em720 {
    pub(crate) const PER_EM: u16 = 720_u16;

    pub(crate) const fn new(units: u16) -> Self {
        Self(units)
    }
    pub(crate) fn resolve_units(self, size: i32) -> i32 {
        resolve_720_units(size, self.0)
    }
}

pub(crate) fn resolve_720_units(size: i32, units: u16) -> i32 {
    let size = match u64::try_from(size) {
        Ok(value) => value,
        Err(_) => return 0_i32,
    };
    let product = match size.checked_mul(u64::from(units)) {
        Some(value) => value,
        None => u64::MAX,
    };
    let denominator = match NonZeroU64::new(u64::from(Em720::PER_EM)) {
        Some(value) => value,
        None => return 0_i32,
    };
    match i32::try_from(ceil_div_nonneg(product, denominator)) {
        Ok(value) => value,
        Err(_) => i32::MAX,
    }
}
";

fn check_stages(tree: &Tree, entries: &[Entry], text: &str) -> Result<(), Error> {
    for (name, model, function) in [
        ("stage_budget", "stages", "apply_line_expansion"),
        ("residual_scope", "residual", "apply_residual_expansion"),
        (
            "cap_invariant",
            "limit",
            "distribute_adjustment_with_scratch",
        ),
    ] {
        let theorem = format!("Jlreq.Expansion.{name}");
        let term = format!("Jlreq.Expansion.{model}");
        if !entries
            .iter()
            .any(|entry| entry.name == theorem && entry.model == term && entry.rust == function)
        {
            return Err(Error::Missing(theorem));
        }
    }
    for extremum in ["min", "max"] {
        for operator in ["||", "&&"] {
            let grammar = STAGES
                .replace("EXTREMUM", extremum)
                .replace("OPERATOR", operator);
            if primitives(text, &grammar).is_ok() {
                let projected = TERMS
                    .replace("EXTREMUM", extremum)
                    .replace("OPERATOR", operator);
                return definitions(tree, MODEL, "Expansion", &projected);
            }
        }
    }
    Err(Error::Unsupported("expansion stage or reserve"))
}

const TERMS: &str = "def residual (explicit : Bool) (stage : Option Nat) : Bool :=
  explicit OPERATOR stage.any (fun n => decide (2 ≤ n ∧ n ≤ 3))

def stages (need : Nat) : List Nat → List Nat
  | [] => []
  | cap :: rest => EXTREMUM need cap :: stages (need - EXTREMUM need cap) rest

def limit (amount : Int) (site : Site) : Site :=
  ⟨site.weight, min site.ceiling (max amount 0)⟩";

/// The supported passes keep the original site order and deduct the amount just distributed.
/// The allocation grammar includes the missing-slot case and the additive write to the adjustment.
const STAGES: &str = r"
fn apply_line_expansion(
    context: &mut LineAdjustmentContext<'_>,
    amount: i64,
    adjustments: &mut [i32],
    scratch: &mut LineScratch,
) {
    context.record_expansion_sites(&scratch.expansion_sites);
    let paragraph = context.paragraph;
    let style = context.style;
    let line = context.recorder.line;
    let line_start = context.recorder.start;
    let line_end = context.recorder.end;
    let trace = &mut *context.recorder.trace;
    let mut remaining = amount;
    for stage in 1_u8..=3 {
        if remaining == 0 {
            return;
        }
        scratch.distribution_sites.clear();
        scratch
            .distribution_sites
            .extend(scratch.expansion_sites.iter().enumerate().filter_map(
                |(index, site)| match site {
                    ExpansionSite::Site {
                        weight,
                        bounded: Some((cap, site_stage)),
                        ..
                    } if *site_stage == stage => Some((index, *weight, Some(*cap))),
                    ExpansionSite::None | ExpansionSite::Site { .. } => None,
                },
            ));
        let capacity = scratch
            .distribution_sites
            .iter()
            .fold(0_i64, |sum, (_, _, cap)| {
                clamped_wide_sum(sum, i64::from(cap.unwrap_or(0_i32)))
            });
        let take = remaining.EXTREMUM(capacity);
        distribute_adjustment_with_scratch(
            take,
            &scratch.distribution_sites,
            style.remainder(),
            AdjustmentAllocation {
                adjustments,
                scratch: &mut scratch.distribution,
            },
        );
        remaining = clamped_wide_difference(remaining, take);
        if trace.wants(Categories::EXPAND) {
            trace.push(
                line_site(paragraph, line, line_start, line_end),
                Fact::ExpansionStage {
                    stage,
                    sites: scratch.distribution_sites.len(),
                    capacity,
                    taken: take,
                    remaining,
                },
            );
        }
    }

    if remaining == 0 {
        return;
    }
    apply_residual_expansion(context, remaining, adjustments, scratch);
}
fn apply_residual_expansion(
    context: &mut LineAdjustmentContext<'_>,
    remaining: i64,
    adjustments: &mut [i32],
    scratch: &mut LineScratch,
) {
    let paragraph = context.paragraph;
    let style = context.style;
    let line = context.recorder.line;
    let line_start = context.recorder.start;
    let line_end = context.recorder.end;
    let trace = &mut *context.recorder.trace;
    scratch.distribution_sites.clear();
    scratch
        .distribution_sites
        .extend(scratch.expansion_sites.iter().enumerate().filter_map(
            |(index, site)| match site {
                ExpansionSite::Site {
                    weight,
                    bounded,
                    residual,
                } if *residual OPERATOR bounded.is_some_and(|(_, stage)| (2..=3).contains(&stage)) => {
                    Some((index, *weight, None))
                },
                ExpansionSite::None | ExpansionSite::Site { .. } => None,
            },
        ));
    distribute_adjustment_with_scratch(
        remaining,
        &scratch.distribution_sites,
        style.remainder(),
        AdjustmentAllocation {
            adjustments,
            scratch: &mut scratch.distribution,
        },
    );
    if trace.wants(Categories::EXPAND) {
        trace.push(
            line_site(paragraph, line, line_start, line_end),
            Fact::ExpansionResidual {
                sites: scratch.distribution_sites.len(),
                amount: remaining,
            },
        );
    }
}
fn distribute_adjustment_with_scratch(
    amount: i64,
    sites: &[(usize, i32, Option<i32>)],
    remainder: Remainder,
    allocation: AdjustmentAllocation<'_>,
) {
    let AdjustmentAllocation {
        adjustments,
        scratch,
    } = allocation;
    if amount <= 0 {
        return;
    }
    scratch.weights.clear();
    scratch
        .weights
        .extend(sites.iter().map(|&(_, weight, _)| weight));
    scratch.capacities.clear();
    scratch
        .capacities
        .extend(sites.iter().map(|&(index, _, cap)| {
            adjustments.get(index).map_or(0, |adjustment| {
                cap.map_or(amount, |cap| {
                    clamped_wide_difference(i64::from(cap), i64::from(*adjustment)).max(0)
                })
            })
        }));
    weighted_shares_into(amount, remainder, scratch);
    for (&(index, _, _), addition) in sites.iter().zip(&scratch.assigned) {
        if let Some(adjustment) = adjustments.get_mut(index) {
            *adjustment = clamped_metric_sum(*adjustment, clamp_i32(*addition));
        }
    }
}
";

pub(crate) fn check_caller(text: &str) -> std::io::Result<()> {
    primitives(text, LEVEL_CALLER).map_err(|error| std::io::Error::other(error.to_string()))
}

const LEVEL_CALLER: &str = r"
/// Fill `scratch.assigned` from the weights and capacities already held by `scratch`.
fn weighted_shares_into(amount: i64, remainder: Remainder, scratch: &mut DistributionScratch) {
    scratch.assigned.clear();
    scratch.remainder_eligible.clear();
    if let ([_], [capacity]) = (scratch.weights.as_slice(), scratch.capacities.as_slice()) {
        scratch.assigned.push(amount.max(0_i64).min(*capacity));
        scratch.remainder_eligible.push(false);
        return;
    }
    let level = crate::arith::allocation::WeightedLevel::for_weights(
        amount,
        &scratch.weights,
        &scratch.capacities,
    );
    for (weight, capacity) in scratch.weights.iter().zip(&scratch.capacities) {
        let (share, fractional) = level.floor_share(*weight, *capacity);
        scratch.assigned.push(share);
        scratch.remainder_eligible.push(fractional);
    }
    let assigned: i128 = scratch
        .assigned
        .iter()
        .map(|share| i128::from(*share))
        .sum();
    let left = level.target.checked_sub(assigned).unwrap_or_default();
    let complete = hand_out_remainder(
        &mut scratch.assigned,
        &scratch.remainder_eligible,
        left,
        remainder,
    );
    debug_assert!(complete);
}
";
