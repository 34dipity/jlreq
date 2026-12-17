// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Translate the supported center inverse and tab primitives into the terms checked by Lean.
//!
//! A production rule here matches an entire typed syntax tree, including its attributes.
//! Unrecognized statements, duplicate bindings and conditional definitions fail closed.
//! The inverse accepts both extrema and emits a distinct Lean expression for each.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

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
const PLAN: &str = "crates/jlreq-core/src/pipeline/adjustment/expansion_plan.rs";
const COMPOSITION: &str = "crates/jlreq-core/src/pipeline/composition.rs";
const CAPACITY: &str = "proofs/lean/Jlreq/CenterCapacity.lean";

#[derive(Debug, Clone)]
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
        "NativeCenter.inverse_exact",
        "NativeCenter.origin_exact",
        "NativeCenter.end_exact",
        "NativeCenter.reaches_measure",
        "NativeCenter.strict_shortfall",
        "CenterCapacity.fold_exact",
        "CenterCapacity.allocation_exact",
        "CenterCapacity.allocation_fits",
        "CenterCapacity.fitting_exact",
    ] {
        let expected = format!("Jlreq.{name}");
        if !entries.iter().any(|entry| entry.name == expected) {
            return Err(Error::Missing(expected));
        }
    }
    for (path, child) in [
        (LIBRARY, "axis"),
        (LIBRARY, "pipeline"),
        (PIPELINE, "placement"),
        (PIPELINE, "composition"),
        (PIPELINE, "adjustment"),
        (ADJUSTMENT, "center_growth"),
        (ADJUSTMENT, "expansion_plan"),
    ] {
        smt::core_module_link(required(tree, path)?, child)
            .map_err(|error| Error::Syntax(format!("{path}: {error}")))?;
    }
    primitives(required(tree, AXIS)?, AXIS_OPERATIONS)?;
    primitives(required(tree, PLACEMENT)?, TAB_OPERATIONS)?;
    let projected = project(required(tree, GROWTH)?)?;
    definitions(tree, MODEL, "NativeCenter", &projected)?;
    primitives(required(tree, COMPOSITION)?, FITTING)?;
    let plan = required(tree, PLAN)?;
    for (method, operator) in [("clamped_add", "+"), ("clamped_sub", "-")] {
        if primitives(plan, &ALLOCATION.replace("COMBINE", method)).is_ok() {
            let terms = CAPACITY_TERMS.replace("COMBINE", operator);
            return definitions(tree, CAPACITY, "CenterCapacity", &terms);
        }
    }
    Err(Error::Unsupported("projected capacity or allocation"))
}

pub(super) fn required<'a>(tree: &'a Tree, path: &str) -> Result<&'a str, Error> {
    tree.text(path)
        .ok_or_else(|| Error::Missing(path.to_owned()))
}

/// Match a primitive once, in its declaring scope, ignoring only documentation.
fn matches_item(actual: &Item, expected: &Item) -> bool {
    match (actual, expected) {
        (Item::Fn(left), Item::Fn(right)) => left.sig.ident == right.sig.ident,
        (Item::Mod(left), Item::Mod(right)) => left.ident == right.ident,
        (Item::Const(left), Item::Const(right)) => left.ident == right.ident,
        (Item::Enum(left), Item::Enum(right)) => left.ident == right.ident,
        (Item::Struct(left), Item::Struct(right)) => left.ident == right.ident,
        (Item::Type(left), Item::Type(right)) => left.ident == right.ident,
        (Item::Impl(left), Item::Impl(right)) => {
            left.trait_ == right.trait_ && left.self_ty == right.self_ty
        },
        _ => actual == expected,
    }
}

fn matches_method(actual: &ImplItem, expected: &ImplItem) -> bool {
    match (actual, expected) {
        (ImplItem::Fn(left), ImplItem::Fn(right)) => left.sig.ident == right.sig.ident,
        (ImplItem::Const(left), ImplItem::Const(right)) => left.ident == right.ident,
        _ => false,
    }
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

/// Retain comparisons only within the tree under examination.
/// Both inputs must match byte for byte before a result can be reused.
#[derive(Debug, Default)]
pub(super) struct Projections {
    rust: Comparisons,
    links: Comparisons,
    models: RefCell<BTreeMap<String, Rc<Definitions>>>,
}

type ComparedSources = BTreeMap<String, BTreeMap<String, Result<(), Error>>>;

#[derive(Debug, Default)]
struct Comparisons(RefCell<ComparedSources>);

impl Comparisons {
    fn compare(
        &self,
        text: &str,
        expected: &str,
        run: impl FnOnce() -> Result<(), Error>,
    ) -> Result<(), Error> {
        if let Some(result) = self
            .0
            .borrow()
            .get(text)
            .and_then(|known| known.get(expected))
        {
            return result.clone();
        }
        let result = run();
        let mut cache = self.0.borrow_mut();
        if let Some(known) = cache.get_mut(text) {
            known.insert(expected.to_owned(), result.clone());
        } else {
            cache.insert(
                text.to_owned(),
                BTreeMap::from([(expected.to_owned(), result.clone())]),
            );
        }
        result
    }
}

impl Tree {
    pub(super) fn primitives(&self, text: &str, grammar: &str) -> Result<(), Error> {
        self.projections
            .rust
            .compare(text, grammar, || primitives(text, grammar))
    }

    pub(super) fn module_link(&self, path: &str, name: &str) -> Result<(), Error> {
        let text = required(self, path)?;
        self.projections.links.compare(text, name, || {
            smt::core_module_link(text, name).map_err(|error| Error::Syntax(error.to_string()))
        })
    }
}

pub(super) fn primitives(text: &str, grammar: &str) -> Result<(), Error> {
    let mut items = primitive_items(text)?;
    for expected in primitive_items(grammar)? {
        let mut candidates = items
            .iter_mut()
            .filter(|item| matches_item(item, &expected));
        let (Some(actual), None) = (candidates.next(), candidates.next()) else {
            return Err(Error::Missing("numeric primitive".to_owned()));
        };
        match (&mut *actual, &expected) {
            (Item::Struct(item), _) => item.attrs.retain(|attr| !documentation(attr)),
            (Item::Mod(item), _) => item.attrs.retain(|attr| !documentation(attr)),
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
                "numeric primitive signature or expression",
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
pub(super) fn definitions(
    tree: &Tree,
    path: &str,
    module: &str,
    projected: &str,
) -> Result<(), Error> {
    Definitions::read(tree, path, module)?.check(projected)
}

/// Read one Lean module once for the projections compared during a single check.
#[derive(Debug)]
pub(super) struct Definitions {
    text: String,
    rust: Comparisons,
    prefix: String,
    offsets: BTreeMap<String, Option<usize>>,
    code: String,
}

impl Definitions {
    /// Keep the declarations and the code with comments masked from the same source text.
    pub(super) fn read(tree: &Tree, path: &str, module: &str) -> Result<Rc<Self>, Error> {
        let text = required(tree, path)?;
        let prefix = format!("Jlreq.{module}.");
        let mut models = tree.projections.models.borrow_mut();
        if let Some(model) = models
            .get(path)
            .filter(|model| model.prefix == prefix && model.text == text)
        {
            return Ok(Rc::clone(model));
        }
        let reading = source::read(path, Part::Library, text);
        let lexemes =
            comments::lean_lexemes(text).map_err(|error| Error::Syntax(error.to_string()))?;
        let code = source::masked(text, &[&lexemes.documentation, &lexemes.comments]);
        let mut starts = vec![0];
        for (index, _) in code.match_indices('\n') {
            starts.push(
                index
                    .checked_add(1)
                    .ok_or_else(|| Error::Syntax(format!("{path}: byte offset overflow")))?,
            );
        }
        let mut offsets = BTreeMap::new();
        for item in reading.definitions.into_iter().chain(reading.types) {
            if !item.private {
                let start = item.line.checked_sub(1).and_then(|line| starts.get(line));
                offsets
                    .entry(item.name)
                    .and_modify(|entry| *entry = None)
                    .or_insert_with(|| start.copied());
            }
        }
        let model = Rc::new(Self {
            text: text.to_owned(),
            rust: Comparisons::default(),
            prefix,
            offsets,
            code,
        });
        models.insert(path.to_owned(), Rc::clone(&model));
        Ok(model)
    }

    pub(super) fn primitives(&self, text: &str, grammar: &str) -> Result<(), Error> {
        self.rust
            .compare(text, grammar, || primitives(text, grammar))
    }

    /// Require exactly one public declaration for each projected term or type.
    pub(super) fn check(&self, projected: &str) -> Result<(), Error> {
        for expected in projected.split("\n\n") {
            let name = expected
                .split_whitespace()
                .nth(1)
                .ok_or(Error::Unsupported("model name"))?;
            let qualified = format!("{}{name}", self.prefix);
            let Some(&Some(offset)) = self.offsets.get(&qualified) else {
                return Err(Error::Missing(qualified));
            };
            let mut lines = self
                .code
                .get(offset..)
                .ok_or(Error::Unsupported("declaration line"))?
                .lines();
            let first = lines.next().ok_or(Error::Unsupported("definition"))?;
            let fields = expected.starts_with("inductive ") || expected.starts_with("structure ");
            let body = std::iter::once(first)
                .chain(lines.take_while(|line| line.is_empty() || line.starts_with(' ')))
                .filter(|line| !fields || !line.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if body.trim_end() != expected {
                return Err(Error::Mismatch(qualified));
            }
        }
        Ok(())
    }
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

const FITTING: &str = r"
struct LineFit {
    content_width: i64,
    sentence_space: InlineExtent,
    available: i64,
    remaining: i64,
    alignment_offset: i64,
    justify: bool,
    need: i64,
}
const fn candidate_fitting_width(fit: &LineFit, actual_width: i64, complete: bool) -> i64 {
    if !complete {
        i64::MAX
    } else if fit.need < 0 || actual_width > fit.available {
        actual_width
    } else {
        fit.content_width
    }
}
";

const ALLOCATION: &str = r"
use super::center_growth::CenterGrowth;
use super::{ExpansionSite, ExpansionWindow};
use crate::axis::{Inline, WideExtent, WideOffset};
const STRICT_STOP_MARGIN: i64 = 1;
const FIRST_RESIDUAL_STAGE: u8 = 2;
const LAST_RESIDUAL_STAGE: u8 = 3;
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExpansionResponse {
    Linear,
    Center {
        growth: CenterGrowth,
        prefix: Option<PrefixExpansion>,
    },
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pipeline) struct PrefixExpansion {
    first: usize,
    end: usize,
    limit: WideExtent<Inline>,
}
impl PrefixExpansion {
    pub(in crate::pipeline) fn new(
        first: usize,
        end: usize,
        cursor: WideOffset<Inline>,
        stop: WideOffset<Inline>,
    ) -> Option<Self> {
        (first < end && cursor < stop).then(|| Self {
            first,
            end,
            limit: cursor
                .extent_to(stop)
                .clamped_sub(WideExtent::from_wide(STRICT_STOP_MARGIN)),
        })
    }
    pub(in crate::pipeline) const fn project(
        self,
        boundary: usize,
        site: ExpansionSite,
    ) -> ExpansionSite {
        if boundary >= self.first && boundary < self.end {
            site
        } else {
            ExpansionSite::None
        }
    }
    const fn capacity(self) -> i64 {
        self.limit.units()
    }
}
pub(in crate::pipeline) struct ExpansionAllocation {
    pub(in crate::pipeline) suffix: i64,
    pub(in crate::pipeline) prefix: Option<(PrefixExpansion, i64)>,
}
fn site_capacity(site: ExpansionSite) -> i64 {
    match site {
        ExpansionSite::None => 0,
        ExpansionSite::Site {
            bounded, residual, ..
        } => {
            if residual
                || bounded.is_some_and(|(_, stage)| {
                    (FIRST_RESIDUAL_STAGE..=LAST_RESIDUAL_STAGE).contains(&stage)
                })
            {
                i64::from(i32::MAX)
            } else {
                bounded
                    .filter(|(_, stage)| *stage == 1)
                    .map_or(0_i64, |(cap, _)| i64::from(cap.max(0_i32)))
            }
        },
    }
}
fn site_capacity_sum(
    sites: &[ExpansionSite],
    project: impl Fn(usize, ExpansionSite) -> ExpansionSite,
) -> i64 {
    sites
        .iter()
        .enumerate()
        .fold(WideExtent::<Inline>::zero(), |sum, (boundary, site)| {
            sum.COMBINE(WideExtent::from_wide(site_capacity(project(
                boundary, *site,
            ))))
        })
        .units()
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::pipeline) struct ExpansionPlan {
    window: ExpansionWindow,
    hard_window: ExpansionWindow,
    response: ExpansionResponse,
}
impl ExpansionPlan {
    pub(in crate::pipeline) const fn project(
        self,
        boundary: usize,
        site: ExpansionSite,
    ) -> ExpansionSite {
        self.window.project(boundary, site)
    }
    pub(in crate::pipeline) fn spacing_for(self, need: i64) -> i64 {
        match self.response {
            ExpansionResponse::Linear => need,
            ExpansionResponse::Center { growth, .. } => growth.spacing_for(need),
        }
    }
    pub(in crate::pipeline) fn allocation_for(
        self,
        need: i64,
        sites: &[ExpansionSite],
    ) -> ExpansionAllocation {
        let spacing = self.spacing_for(need);
        let ExpansionResponse::Center {
            growth,
            prefix: Some(prefix),
        } = self.response
        else {
            return ExpansionAllocation {
                suffix: spacing,
                prefix: None,
            };
        };
        let suffix_capacity =
            site_capacity_sum(sites, |boundary, site| self.project(boundary, site));
        if need <= 0 || suffix_capacity >= spacing {
            return ExpansionAllocation {
                suffix: spacing,
                prefix: None,
            };
        }
        let prefix_capacity =
            site_capacity_sum(sites, |boundary, site| prefix.project(boundary, site))
                .min(prefix.capacity());
        let total = growth.floor_spacing_for(need);
        ExpansionAllocation {
            suffix: suffix_capacity,
            prefix: Some((
                prefix,
                WideExtent::<Inline>::from_wide(total)
                    .clamped_sub(WideExtent::from_wide(suffix_capacity))
                    .min(WideExtent::from_wide(prefix_capacity))
                    .units(),
            )),
        }
    }
}
";

const CAPACITY_TERMS: &str = r"def total (sites : List Nat) : Int :=
  sites.foldl (fun sum (site : Nat) => clamp64 (sum COMBINE site)) 0

def preferred (f : Frame) : Int :=
  response f.width (floorOf f) (excluded f) f.stop f.measure

def closed (f : Frame) : Int :=
  CenterPrefix.budget f.width (floorOf f) (excluded f) f.measure

def quota (f : Frame) : Int := CenterPrefix.selectorLimit f.cursor f.stop

def allocation (f : Frame) (pre post : List Nat) : Int × Int :=
  let spacing := (choose f).getD 0
  let suffix := total post
  let need := f.measure - naturalEnd f.width f.stop (excluded f)
  if need ≤ 0 ∨ suffix ≥ spacing then (0, spacing) else
    let cap := min (total pre) (quota f)
    let required := clamp64 (need + (f.stop - f.width / 2 - floorOf f))
    (min (clamp64 (required - suffix)) cap, suffix)

def requested (f : Frame) (pre post : List Nat) : Int × Int :=
  if preferred f ≤ post.sum then (0, preferred f)
  else (min (closed f - post.sum) (min (pre.sum : Int) (quota f)), post.sum)

def sufficient (f : Frame) (pre post : List Nat) : Prop :=
  preferred f ≤ post.sum ∨ closed f ≤ min (pre.sum : Int) (quota f) + (post.sum : Int)

def finish (f : Frame) (amounts : Int × Int) : Int :=
  CenterPrefix.renderedEnd f.width (floorOf f) (excluded f) f.stop amounts.1 amounts.2

def fitting (complete : Bool) (need available natural actual : Int) : Int :=
  if !complete then 9223372036854775807
  else if need < 0 ∨ actual > available then actual else natural";
