// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Translate the supported center inverse and tab primitives into the terms checked by Lean.
//!
//! A production rule here matches an entire typed syntax tree, including its attributes.
//! Unrecognized statements, duplicate bindings and conditional definitions fail closed.
//! The inverse accepts both extrema and emits a distinct Lean expression for each.

use std::fmt;

use syn::{ImplItem, Item};

use super::{Entry, Part, Tree, source};
use crate::{comments, smt, syntax};

const LIBRARY: &str = "crates/jlreq-core/src/lib.rs";
const PIPELINE: &str = "crates/jlreq-core/src/pipeline.rs";
const ADJUSTMENT: &str = "crates/jlreq-core/src/pipeline/adjustment.rs";
const GROWTH: &str = "crates/jlreq-core/src/pipeline/adjustment/center_growth.rs";
const PLACEMENT: &str = "crates/jlreq-core/src/pipeline/placement.rs";
const AXIS: &str = "crates/jlreq-core/src/axis.rs";
const MODEL: &str = "proofs/lean/Jlreq/NativeCenter.lean";

#[derive(Debug)]
pub(super) enum Error {
    Missing(String),
    Unsupported(&'static str),
    Syntax(String),
    Mismatch(String),
}

impl fmt::Display for Error {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(name) => write!(output, "missing or ambiguous {name}"),
            Self::Unsupported(form) => write!(output, "unsupported {form}"),
            Self::Syntax(message) => output.write_str(message),
            Self::Mismatch(name) => {
                write!(output, "{name} differs from the projected Rust expression")
            },
        }
    }
}

/// Check the inverse and placement primitives at the production module paths.
pub(super) fn check(tree: &Tree, entries: &[Entry]) -> Result<(), Error> {
    if !tree.paths.contains(LIBRARY) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    for name in [
        "inverse_exact",
        "origin_exact",
        "end_exact",
        "reaches_measure",
        "strict_shortfall",
    ] {
        let expected = format!("Jlreq.NativeCenter.{name}");
        if !entries.iter().any(|entry| entry.name == expected) {
            return Err(Error::Missing(expected));
        }
    }
    for (path, child) in [
        (LIBRARY, "axis"),
        (LIBRARY, "pipeline"),
        (PIPELINE, "placement"),
        (PIPELINE, "adjustment"),
        (ADJUSTMENT, "center_growth"),
    ] {
        smt::core_module_link(required(tree, path)?, child)
            .map_err(|error| Error::Syntax(format!("{path}: {error}")))?;
    }
    primitives(required(tree, AXIS)?, AXIS_OPERATIONS)?;
    primitives(required(tree, PLACEMENT)?, TAB_OPERATIONS)?;
    let projected = project(required(tree, GROWTH)?)?;
    definitions(required(tree, MODEL)?, &projected)
}

fn required<'a>(tree: &'a Tree, path: &str) -> Result<&'a str, Error> {
    tree.text(path)
        .ok_or_else(|| Error::Missing(path.to_owned()))
}

/// Match a primitive once, in its declaring scope, ignoring only documentation.
fn matches_item(actual: &Item, expected: &Item) -> bool {
    match (actual, expected) {
        (Item::Fn(left), Item::Fn(right)) => left.sig.ident == right.sig.ident,
        (Item::Struct(left), Item::Struct(right)) => left.ident == right.ident,
        (Item::Type(left), Item::Type(right)) => left.ident == right.ident,
        (Item::Impl(left), Item::Impl(right)) => {
            left.trait_.is_none() && left.self_ty == right.self_ty
        },
        _ => actual == expected,
    }
}

fn matches_method(actual: &ImplItem, expected: &ImplItem) -> bool {
    matches!((actual, expected), (ImplItem::Fn(left), ImplItem::Fn(right)) if left.sig.ident == right.sig.ident)
}

fn primitive_items(text: &str) -> Result<Vec<Item>, Error> {
    let file = syntax::parse_file(text).map_err(|error| Error::Syntax(error.to_string()))?;
    if !file.attrs.iter().all(documentation) {
        return Err(Error::Unsupported("module attributes"));
    }
    Ok(file.items)
}

fn documentation(attribute: &syn::Attribute) -> bool {
    attribute.path().is_ident("doc")
}

fn primitives(text: &str, grammar: &str) -> Result<(), Error> {
    let mut items = primitive_items(text)?;
    for expected in primitive_items(grammar)? {
        let mut candidates = items
            .iter_mut()
            .filter(|item| matches_item(item, &expected));
        let (Some(actual), None) = (candidates.next(), candidates.next()) else {
            return Err(Error::Missing("center primitive".to_owned()));
        };
        match (&mut *actual, &expected) {
            (Item::Struct(item), _) => item.attrs.retain(|attr| !documentation(attr)),
            (Item::Type(item), _) => item.attrs.retain(|attr| !documentation(attr)),
            (Item::Impl(left), Item::Impl(right)) => {
                left.items
                    .retain(|method| right.items.iter().any(|item| matches_method(method, item)));
                for method in &mut left.items {
                    if let ImplItem::Fn(function) = method {
                        function.attrs.retain(|attr| !documentation(attr));
                    }
                }
            },
            _ => {},
        }
        if *actual != expected {
            return Err(Error::Unsupported(
                "center primitive signature or expression",
            ));
        }
    }
    Ok(())
}

/// Translate only complete invocations of the supported inverse.
fn project(text: &str) -> Result<String, Error> {
    let production = primitive_items(text)?;
    for extremum in ["min", "max"] {
        let pattern = INVERSE.replace("EXTREMUM", extremum);
        if production == primitive_items(&pattern)? {
            return Ok(SEMANTICS.replace("EXTREMUM", extremum));
        }
    }
    Err(Error::Unsupported("CenterGrowth syntax"))
}

/// Compare whole active definitions, including punctuation and their indentation.
fn definitions(text: &str, projected: &str) -> Result<(), Error> {
    let reading = source::read(MODEL, Part::Library, text);
    let lexemes = comments::lean_lexemes(text).map_err(|error| Error::Syntax(error.to_string()))?;
    let code = source::masked(
        text,
        &[&lexemes.documentation, &lexemes.comments, &lexemes.literals],
    );
    for expected in projected.split("\n\n") {
        let name = expected
            .split_whitespace()
            .nth(1)
            .ok_or(Error::Unsupported("model name"))?;
        let qualified = format!("Jlreq.NativeCenter.{name}");
        let mut matches = reading
            .definitions
            .iter()
            .filter(|item| item.name == qualified && !item.private);
        let (Some(item), None) = (matches.next(), matches.next()) else {
            return Err(Error::Missing(qualified));
        };
        let mut lines = code.lines().skip(
            item.line
                .checked_sub(1)
                .ok_or(Error::Unsupported("declaration line"))?,
        );
        let first = lines.next().ok_or(Error::Unsupported("definition"))?;
        let body = std::iter::once(first)
            .chain(lines.take_while(|line| line.is_empty() || line.starts_with(' ')))
            .collect::<Vec<_>>()
            .join("\n");
        if body.trim_end() != expected {
            return Err(Error::Mismatch(qualified));
        }
    }
    Ok(())
}

const AXIS_OPERATIONS: &str = r"
use core::marker::PhantomData;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub struct Inline;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Extent<A: Axis> {
    units: i32,
    axis: PhantomData<A>,
}
impl<A: Axis> Extent<A> {
    #[must_use]
    pub const fn from_units(units: i32) -> Self { Self { units, axis: PhantomData, } }
    #[must_use]
    pub const fn clamped_add(self, other: Self) -> Self { Self::from_units(self.units.saturating_add(other.units)) }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WideOffset<A: Axis> {
    units: i64,
    axis: PhantomData<A>,
}
impl<A: Axis> WideOffset<A> {
    pub(crate) const fn from_wide(units: i64) -> Self { Self { units, axis: PhantomData, } }
    pub(crate) const fn advanced_by(self, extent: WideExtent<A>) -> Self { Self::from_wide(self.units.saturating_add(extent.units)) }
    pub(crate) const fn retreated_by(self, extent: WideExtent<A>) -> Self { Self::from_wide(self.units.saturating_sub(extent.units)) }
    pub(crate) const fn extent_to(self, other: Self) -> WideExtent<A> { WideExtent::from_wide(other.units.saturating_sub(self.units)) }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WideExtent<A: Axis> {
    units: i64,
    axis: PhantomData<A>,
}
impl<A: Axis> WideExtent<A> {
    pub(crate) const fn from_wide(units: i64) -> Self { Self { units, axis: PhantomData, } }
    pub(crate) fn from_extent(extent: Extent<A>) -> Self { Self::from_wide(i64::from(extent.units)) }
    pub(crate) const fn zero() -> Self { Self::from_wide(0_i64) }
    pub(crate) const fn units(self) -> i64 { self.units }
    pub(crate) const fn clamped_add(self, other: Self) -> Self { Self::from_wide(self.units.saturating_add(other.units)) }
    pub(crate) const fn clamped_sub(self, other: Self) -> Self { Self::from_wide(self.units.saturating_sub(other.units)) }
    pub(crate) const fn max(self, other: Self) -> Self {
        if self.units >= other.units { self } else { other }
    }
    pub(crate) fn half_trunc(self) -> Self {
        const HALVES_PER_WHOLE: i64 = 2;
        Self::from_wide(self.units.checked_div(HALVES_PER_WHOLE).unwrap_or_default())
    }
    pub(crate) fn narrow(self) -> Extent<A> { Extent::from_units(narrow(self.units)) }
}
pub(crate) fn narrow(value: i64) -> i32 {
    match i32::try_from(value) {
        Ok(narrowed) => narrowed,
        Err(_) if value.is_negative() => i32::MIN,
        Err(_) => i32::MAX,
    }
}
pub type InlineExtent = Extent<Inline>;
";

const TAB_OPERATIONS: &str = r"
use crate::axis::{
    Block, BlockExtent, BlockOffset, Inline, InlineExtent, InlineOffset, WideExtent, WideOffset,
};
use crate::paragraph::{Paragraph, TabAlignment, Widow};
pub(super) fn resolved_tab_advance(
    cursor: WideOffset<Inline>,
    target: WideOffset<Inline>,
    reservation: InlineExtent,
) -> InlineExtent {
    cursor
        .extent_to(target.retreated_by(WideExtent::from_extent(reservation)))
        .max(WideExtent::zero())
        .narrow()
        .clamped_add(reservation)
}
pub(super) fn resolved_tab_advance_with_pressure(
    cursor: WideOffset<Inline>,
    target: WideOffset<Inline>,
    reservation: InlineExtent,
    charge: WideExtent<Inline>,
) -> InlineExtent {
    resolved_tab_advance(cursor.advanced_by(charge), target, reservation)
}
pub(super) fn advance_line_unit(
    cursor: WideOffset<Inline>,
    advance: InlineExtent,
    charge: WideExtent<Inline>,
    tail: WideExtent<Inline>,
) -> WideOffset<Inline> {
    cursor
        .advanced_by(WideExtent::from_extent(advance))
        .advanced_by(charge)
        .advanced_by(tail)
}
pub(super) fn field_anchor_offset(
    alignment: TabAlignment,
    extent: WideExtent<Inline>,
) -> WideExtent<Inline> {
    match alignment {
        TabAlignment::Start => WideExtent::zero(),
        TabAlignment::Center => extent.half_trunc(),
        TabAlignment::End | TabAlignment::Character(_) => extent,
    }
}
";

const INVERSE: &str = r"
use crate::axis::{Inline, WideExtent};
const PARITY_INCREMENT: i64 = 1;
#[cfg(kani)]
mod kani_laws;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pipeline) struct CenterGrowth {
    parity: WideExtent<Inline>,
    gap: WideExtent<Inline>,
}
impl CenterGrowth {
    pub(in crate::pipeline) fn new(
        anchor_extent: WideExtent<Inline>,
        gap: WideExtent<Inline>,
    ) -> Option<Self> {
        if anchor_extent < WideExtent::zero() || gap < WideExtent::zero() { None } else {
            let half = anchor_extent.half_trunc();
            Some(Self {
                parity: anchor_extent.clamped_sub(half.clamped_add(half)),
                gap,
            })
        }
    }
    pub(in crate::pipeline) fn spacing_for(self, need: i64) -> i64 {
        if need <= 0 { return need; }
        let preceding = WideExtent::<Inline>::from_wide(need)
            .clamped_sub(WideExtent::from_wide(PARITY_INCREMENT));
        let extra = preceding.clamped_add(self.parity).EXTREMUM(self.gap);
        WideExtent::from_wide(need).clamped_add(extra).units()
    }
    pub(in crate::pipeline) const fn floor_spacing_for(self, need: i64) -> i64 { WideExtent::from_wide(need).clamped_add(self.gap).units() }
}
";

const SEMANTICS: &str = r"def floorOf (f : Frame) : Int := f.cursor + f.charge + f.reservation

def excluded (f : Frame) : Int := f.trailing + f.meaning

def eligible (f : Frame) : Prop :=
  0 ≤ f.cursor ∧ 0 ≤ f.charge ∧ 0 ≤ f.reservation ∧ 0 ≤ f.trailing ∧
    0 ≤ f.meaning ∧ f.measure ≤ 2147483647 ∧
    admitted f.width (floorOf f) (excluded f) f.stop f.measure

def makeGrowth (width gap : Int) : Option (Int × Int) :=
  if width < 0 ∨ gap < 0 then none else
    let half := width.tdiv 2
    some (clamp64 (width - clamp64 (half + half)), gap)

def spacing (parity gap need : Int) : Int :=
  if need ≤ 0 then need else
    let preceding := clamp64 (need - 1)
    let extra := EXTREMUM (clamp64 (preceding + parity)) gap
    clamp64 (need + extra)

def centerOffset (width : Int) : Int := width.tdiv 2

def tabAdvance (cursor target reservation : Int) : Int :=
  clamp32 (clamp32 (max (clamp64 (clamp64 (target - reservation) - cursor)) 0) + reservation)

def pressuredAdvance (cursor target reservation charge : Int) : Int :=
  tabAdvance (clamp64 (cursor + charge)) target reservation

def advance (cursor body charge tail : Int) : Int :=
  clamp64 (clamp64 (clamp64 (cursor + body) + charge) + tail)

def choose (f : Frame) : Option Int :=
  let natural := clamp64 (f.stop - centerOffset f.width)
  let floor := advance f.cursor f.reservation f.charge 0
  let need := f.measure - naturalEnd f.width f.stop (excluded f)
  (makeGrowth f.width (clamp64 (natural - floor))).map fun p => spacing p.1 p.2 need

def fieldStart (f : Frame) (amount : Int) : Int :=
  let target := clamp64 (f.stop - centerOffset (clamp64 (f.width + amount)))
  let body := pressuredAdvance f.cursor target f.reservation f.charge
  advance f.cursor body f.charge 0

def fieldEnd (f : Frame) (amount : Int) : Int :=
  advance (fieldStart f amount) (clamp32 (clamp64 (f.width + amount))) f.meaning f.trailing";
