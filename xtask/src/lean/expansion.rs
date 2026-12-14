// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Project the third-em branch of the stage-two expansion ceiling.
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
    definitions(tree, MODEL, "Expansion", &RESOLVED.replace("UNITS", &units))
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
