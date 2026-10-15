// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cutting a composed run of lines into regions, along the block axis.
//!
//! [ADR 0015](https://github.com/P4suta/jlreq/blob/main/docs/adr/0015-the-crate-graph-and-the-inline-line-seam.md) places break selection here, and this is the other axis of it.
//! The inline axis chooses where a line ends; this chooses where a region does — a page, a column, a text frame —
//! and the two are the same problem asked one dimension apart: a shortest path over the places a break may fall, with a cost that says what a bad break costs.
//!
//! **What this is not.** It does not design a page.
//! JLReq §2 states how a 基本版面 (kihon-hanmen) is specified and §4 how headings, notes, illustrations and tables are placed on one, and this library answers for neither — `xtask/src/inventory.rs` says so,
//! and the rule inventory is scoped to §3 and Appendices B through F for that reason.
//! What a caller supplies here is the same kind of thing they supply everywhere else in this crate ([ADR 0002](https://github.com/P4suta/jlreq/blob/main/docs/adr/0002-caller-supplied-metrics.md)):
//! their own measurements.
//! How much block extent a region offers, how much stands between two lines, how many lines of a paragraph may be left behind — all of it is stated, none of it derived from a specification this module does not answer for.
//!
//! **What it adds over filling greedily.** Filling until the next line does not fit is a scan, and a scan cannot buy anything: an orphan at the foot of one region and a widow at the head of the next are avoidable only by leaving an *earlier* region short, which means weighing one against the other.
//! That is a search.
//! It also reports what it could not do — a line taller than its region, a plan whose region count ran out — rather than silently dropping it, because [ADR 0010](https://github.com/P4suta/jlreq/blob/main/docs/adr/0010-prohibition-is-not-a-penalty-value.md) applies to this axis as much as to the other.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::axis::{BlockExtent, ExactBlockExtent};
use crate::layout::{Diagnostic, DiagnosticCode, Severity};
use crate::limits::{ComposeError, CompositionLimits, CompositionResource};
use crate::model::{InputError, InputErrorCode};

#[cfg(kani)]
mod kani_laws;

/// What one avoidable break costs, in the same currency as a region's own slack.
///
/// Large enough that a search prefers any amount of slack it can actually leave to an orphan or a widow, and finite so that a plan whose constraints cannot all be met still produces regions rather than refusing.
const BREAK_PENALTY: u128 = 1_000_000_000;

/// What a region that cannot hold its own lines costs.
///
/// Larger than any avoidable break, because an overfull region is a line drawn outside the area a caller gave it and every other arrangement is better.
const OVERFULL_PENALTY: u128 = 1_000_000_000_000;

/// One line, as the block-axis search sees it.
///
/// Three facts and no geometry: where the line came from, how much of the block axis it consumes, and which paragraph it belongs to.
/// The extent is the caller's own measurement — a core [`Line`](crate::Line) reports one, and a consumer stacking annotated lines may have a larger one — and the paragraph ordinal is what makes an orphan and a widow nameable at all, since both are statements about a paragraph and not about a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowLine {
    range: Range<usize>,
    block_extent: BlockExtent,
    paragraph: usize,
    starts_region: bool,
}

impl FlowLine {
    /// One line of a run, from its source range, its block extent and its paragraph.
    ///
    /// # Errors
    ///
    /// `input.invalid-line-extent` when the extent is negative.
    /// Zero is accepted: a line that consumes nothing is what an empty paragraph between two others is.
    pub const fn new(
        range: Range<usize>,
        block_extent: BlockExtent,
        paragraph: usize,
    ) -> Result<Self, InputError> {
        if block_extent.is_negative() {
            return Err(InputError::new(
                InputErrorCode::InvalidLineExtent,
                Some(range),
                "a line consumes no negative block extent",
            ));
        }
        Ok(Self {
            range,
            block_extent,
            paragraph,
            starts_region: false,
        })
    }

    /// The same line, required to begin a region.
    ///
    /// This is 改ページ and 改段 as a caller states them: no region may span this line's leading boundary, whatever it would otherwise have cost to break elsewhere.
    /// Saying it of the run's first line changes nothing, because that line begins a region already.
    #[must_use]
    pub const fn starting_a_region(mut self) -> Self {
        self.starts_region = true;
        self
    }

    /// The source bytes this line was composed from.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// How much of the block axis the line itself consumes.
    #[must_use]
    pub const fn block_extent(&self) -> BlockExtent {
        self.block_extent
    }

    /// Which paragraph of the run the line belongs to.
    #[must_use]
    pub const fn paragraph(&self) -> usize {
        self.paragraph
    }

    /// Whether the line must begin a region.
    #[must_use]
    pub const fn starts_region(&self) -> bool {
        self.starts_region
    }
}

/// How a run of composed lines is cut into regions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionPlan {
    extent: BlockExtent,
    extents: Vec<BlockExtent>,
    count: Option<usize>,
    line_gap: BlockExtent,
    orphan: u16,
    widow: u16,
    limits: CompositionLimits,
}

impl RegionPlan {
    /// Begin a plan whose regions each offer `extent` of block axis.
    #[must_use]
    pub const fn builder(extent: BlockExtent) -> RegionPlanBuilder {
        RegionPlanBuilder {
            plan: Self {
                extent,
                extents: Vec::new(),
                count: None,
                line_gap: BlockExtent::zero(),
                orphan: 1,
                widow: 1,
                limits: CompositionLimits::DEFAULT,
            },
        }
    }

    /// The block extent every region offers once the stated leading ones are past.
    #[must_use]
    pub const fn extent(&self) -> BlockExtent {
        self.extent
    }

    /// The block extents of the leading regions, where they differ from the rest.
    #[must_use]
    pub fn extents(&self) -> &[BlockExtent] {
        &self.extents
    }

    /// The most regions this plan has, when it is capped.
    #[must_use]
    pub const fn count(&self) -> Option<usize> {
        self.count
    }

    /// What stands between two lines of one region, and never before the first.
    #[must_use]
    pub const fn line_gap(&self) -> BlockExtent {
        self.line_gap
    }

    /// The fewest lines of a paragraph that may stand at the foot of a region.
    #[must_use]
    pub const fn orphan(&self) -> u16 {
        self.orphan
    }

    /// The fewest lines of a paragraph that may stand at the head of a region.
    #[must_use]
    pub const fn widow(&self) -> u16 {
        self.widow
    }

    /// The budget the block-axis search is charged against.
    #[must_use]
    pub const fn limits(&self) -> CompositionLimits {
        self.limits
    }

    /// What the region at `ordinal` offers.
    ///
    /// `pub(crate)` rather than private: `verify` holds a flow's own stated offer against it, and a checker that recomputed the correspondence would be checking itself.
    pub(crate) fn offered_at(&self, ordinal: usize) -> BlockExtent {
        self.extents.get(ordinal).copied().unwrap_or(self.extent)
    }
}

/// Builds a [`RegionPlan`], validating every number once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionPlanBuilder {
    plan: RegionPlan,
}

impl RegionPlanBuilder {
    /// State the leading regions whose extent differs from the rest.
    ///
    /// A first page shortened by a title, a last column narrowed by a figure: the list runs out and every region after it offers [`RegionPlan::extent`].
    #[must_use]
    pub fn extents<I: IntoIterator<Item = BlockExtent>>(mut self, values: I) -> Self {
        self.plan.extents = values.into_iter().collect();
        self
    }

    /// Cap the number of regions.
    /// Lines that do not fit are reported, not dropped in silence.
    #[must_use]
    pub const fn count(mut self, value: usize) -> Self {
        self.plan.count = Some(value);
        self
    }

    /// What stands between two lines of one region.
    #[must_use]
    pub const fn line_gap(mut self, value: BlockExtent) -> Self {
        self.plan.line_gap = value;
        self
    }

    /// The fewest lines of a paragraph that may stand at the foot of a region.
    #[must_use]
    pub const fn orphan(mut self, lines: u16) -> Self {
        self.plan.orphan = lines;
        self
    }

    /// The fewest lines of a paragraph that may stand at the head of a region.
    #[must_use]
    pub const fn widow(mut self, lines: u16) -> Self {
        self.plan.widow = lines;
        self
    }

    /// The budget the block-axis search is charged against.
    #[must_use]
    pub const fn limits(mut self, value: CompositionLimits) -> Self {
        self.plan.limits = value;
        self
    }

    /// Validate the plan's own numbers.
    ///
    /// # Errors
    ///
    /// `input.invalid-region-extent` when a region would offer nothing to put a line in,
    /// `input.invalid-region-gap` when the gap between two lines is negative, and `input.invalid-region-count` when a plan is capped at no regions at all.
    pub fn build(self) -> Result<RegionPlan, InputError> {
        if !self.plan.extent.is_positive()
            || self.plan.extents.iter().any(|extent| !extent.is_positive())
        {
            return Err(InputError::new(
                InputErrorCode::InvalidRegionExtent,
                None,
                "a region offers a positive block extent",
            ));
        }
        if self.plan.line_gap.is_negative() {
            return Err(InputError::new(
                InputErrorCode::InvalidRegionGap,
                None,
                "the gap between two lines of a region is not negative",
            ));
        }
        if self.plan.count == Some(0) {
            return Err(InputError::new(
                InputErrorCode::InvalidRegionCount,
                None,
                "a plan capped at no regions can place nothing",
            ));
        }
        Ok(self.plan)
    }
}

/// One region of a flowed run.
///
/// The fields are `pub(crate)` so that `verify`'s own fixture can build a flow that is wrong on purpose.
/// Nothing outside this crate can: a `Flow` a caller holds is one [`flow`] produced, and [`crate::verify::inspect_flow`] exists for the caller who builds one some other way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub(crate) lines: Range<usize>,
    pub(crate) block_extent: BlockExtent,
    pub(crate) offered: BlockExtent,
}

impl Region {
    fn from_exact(lines: Range<usize>, consumed: ExactBlockExtent, offered: BlockExtent) -> Self {
        Self {
            lines,
            block_extent: consumed.narrow(),
            offered,
        }
    }

    /// The lines of the run this region holds, as indices into it.
    #[must_use]
    pub fn lines(&self) -> Range<usize> {
        self.lines.clone()
    }

    /// What those lines consume: their own extents and one gap between each pair.
    #[must_use]
    pub const fn block_extent(&self) -> BlockExtent {
        self.block_extent
    }

    /// What the plan gave this region.
    /// Less than [`Self::block_extent`] means the region carries a line taller than itself, which `layout.region-overfull` also reports.
    #[must_use]
    pub const fn offered(&self) -> BlockExtent {
        self.offered
    }
}

/// A run of lines cut into regions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub(crate) regions: Vec<Region>,
    pub(crate) placed: Range<usize>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

impl Flow {
    /// The regions, in order.
    #[must_use]
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// Which lines of the run were placed.
    ///
    /// Always `0..len` unless the plan capped the region count, in which case the tail is what `layout.regions-exhausted` names.
    #[must_use]
    pub fn placed(&self) -> Range<usize> {
        self.placed.clone()
    }

    /// What the flow could not do, in the order it met it.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct RegionSlot(usize);

impl RegionSlot {
    const FIRST: Self = Self(0);

    fn next(self, last: Self) -> Self {
        if self >= last {
            return last;
        }
        let Some(next) = self.0.checked_add(1) else {
            return last;
        };
        Self(next)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NodeId(usize);

#[derive(Debug, Clone, Copy)]
struct Node {
    end: usize,
    slot: RegionSlot,
    cost: u128,
    previous: Option<NodeId>,
    region: RegionSlot,
}

struct SearchGraph {
    layers: Vec<Range<usize>>,
    nodes: Vec<Node>,
    current: Vec<Node>,
}

trait SearchStorage: Sized {
    fn new() -> Self {
        Self::with_root(Node {
            end: 0,
            slot: RegionSlot::FIRST,
            cost: 0,
            previous: None,
            region: RegionSlot::FIRST,
        })
    }

    fn with_root(root: Node) -> Self;

    fn layer_len(&self, line: usize) -> usize;

    fn source(&self, line: usize, offset: usize) -> Option<(NodeId, Node)>;

    fn node(&self, id: NodeId) -> Option<Node>;

    fn begin_layer(&mut self);

    fn keep(&mut self, candidate: Node);

    fn finish_layer(&mut self);
}

impl SearchStorage for SearchGraph {
    fn with_root(root: Node) -> Self {
        let layers = core::iter::once(0..1).collect();
        Self {
            layers,
            nodes: vec![root],
            current: Vec::new(),
        }
    }

    fn layer_len(&self, line: usize) -> usize {
        self.layers.get(line).map_or(0, Range::len)
    }

    fn source(&self, line: usize, offset: usize) -> Option<(NodeId, Node)> {
        let id = self.layers.get(line)?.start.checked_add(offset)?;
        let node = self.nodes.get(id).copied()?;
        Some((NodeId(id), node))
    }

    fn node(&self, id: NodeId) -> Option<Node> {
        self.nodes.get(id.0).copied()
    }

    fn begin_layer(&mut self) {
        self.current.clear();
    }

    fn keep(&mut self, candidate: Node) {
        keep_cheapest(&mut self.current, candidate);
    }

    fn finish_layer(&mut self) {
        let start = self.nodes.len();
        self.nodes.append(&mut self.current);
        self.layers.push(start..self.nodes.len());
    }
}

fn best_node<G: SearchStorage>(graph: &G, end: usize) -> Option<(NodeId, Node)> {
    let mut best = None;
    for offset in 0..graph.layer_len(end) {
        let Some(candidate) = graph.source(end, offset) else {
            continue;
        };
        if best.is_none_or(|(_, node): (NodeId, Node)| {
            (candidate.1.cost, candidate.1.slot) < (node.cost, node.slot)
        }) {
            best = Some(candidate);
        }
    }
    best
}

fn chosen_path<G: SearchStorage>(graph: &G, end: usize) -> ChosenPath {
    let path = core::iter::successors(best_node(graph, end), |(_, node)| {
        node.previous
            .and_then(|id| graph.node(id).map(|previous| (id, previous)))
    });
    let mut cuts: Vec<Cut> = path
        .map(|(_, node)| Cut {
            line: node.end,
            region: node.region,
        })
        .collect();
    cuts.reverse();
    ChosenPath { cuts }
}

fn keep_cheapest(nodes: &mut Vec<Node>, candidate: Node) {
    if let Some(node) = nodes.iter_mut().find(|node| node.slot == candidate.slot) {
        if candidate.cost < node.cost {
            *node = candidate;
        }
    } else {
        nodes.push(candidate);
    }
}

#[derive(Debug, Clone, Copy)]
struct Cut {
    line: usize,
    region: RegionSlot,
}

struct ChosenPath {
    cuts: Vec<Cut>,
}

/// What the run already knows about each line before any arrangement is considered.
struct Prepared {
    prefix: Vec<ExactBlockExtent>,
}

impl Prepared {
    fn of(lines: &[FlowLine]) -> Self {
        let mut prefix = vec![ExactBlockExtent::zero()];
        let mut held = ExactBlockExtent::zero();
        for line in lines {
            held = held.saturating_add(ExactBlockExtent::from_extent(line.block_extent));
            prefix.push(held);
        }
        Self { prefix }
    }

    fn consumed(&self, start: usize, end: usize, gap: BlockExtent) -> ExactBlockExtent {
        consumed(&self.prefix, start, end, gap)
    }
}

#[cfg(kani)]
fn fill_prefix(lines: &[FlowLine], prefix: &mut [ExactBlockExtent]) {
    let mut held = ExactBlockExtent::zero();
    for (at, line) in lines.iter().enumerate() {
        held = held.saturating_add(ExactBlockExtent::from_extent(line.block_extent));
        if let Some(total) = at.checked_add(1).and_then(|next| prefix.get_mut(next)) {
            *total = held;
        }
    }
}

fn consumed(
    prefix: &[ExactBlockExtent],
    start: usize,
    end: usize,
    gap: BlockExtent,
) -> ExactBlockExtent {
    let own = prefix
        .get(end)
        .copied()
        .unwrap_or_else(ExactBlockExtent::zero)
        .saturating_sub(
            prefix
                .get(start)
                .copied()
                .unwrap_or_else(ExactBlockExtent::zero),
        );
    let pairs = end
        .checked_sub(start)
        .and_then(|length| length.checked_sub(1))
        .unwrap_or_default();
    let gaps = ExactBlockExtent::from_extent(gap).saturating_mul_usize(pairs);
    own.saturating_add(gaps)
}

/// What breaking a region before line `at` costs beyond the slack it leaves.
///
/// Both halves are statements about a paragraph rather than about a region, so neither depends on where the region began: an orphan is the paragraph's own first lines left at a foot, and a widow its own last lines left at a head.
/// A run's own end is not a break and costs nothing.
fn break_penalty(lines: &[FlowLine], orphan: u16, widow: u16, at: usize) -> u128 {
    let (Some(before), Some(after)) = (lines.get(..at), lines.get(at)) else {
        return 0;
    };
    let Some(previous) = before.last() else {
        return 0;
    };
    if after.starts_region || previous.paragraph != after.paragraph {
        return 0;
    }
    let mut head_lines = 0_usize;
    let mut cursor = at;
    while let Some(index) = cursor.checked_sub(1) {
        let Some(line) = lines.get(index) else {
            break;
        };
        if line.paragraph != previous.paragraph {
            break;
        }
        let Some(next) = head_lines.checked_add(1) else {
            break;
        };
        head_lines = next;
        cursor = index;
    }
    let orphan = if head_lines < usize::from(orphan) {
        BREAK_PENALTY
    } else {
        0
    };
    let mut tail = 0_usize;
    let mut after_cursor = at;
    while let Some(line) = lines.get(after_cursor) {
        if line.paragraph != after.paragraph {
            break;
        }
        let Some(next_tail) = tail.checked_add(1) else {
            break;
        };
        tail = next_tail;
        let Some(next) = after_cursor.checked_add(1) else {
            break;
        };
        after_cursor = next;
    }
    let widow = if tail < usize::from(widow) {
        BREAK_PENALTY
    } else {
        0
    };
    orphan.saturating_add(widow)
}

fn lowest_start(lines: &[FlowLine], end: usize) -> usize {
    let mut cursor = end;
    while let Some(at) = cursor.checked_sub(1) {
        if at == 0 {
            break;
        }
        if lines.get(at).is_some_and(FlowLine::starts_region) {
            return at;
        }
        cursor = at;
    }
    0
}

/// The slack a region leaves, as demerits.
///
/// The square of what is left over, which is the same shape the inline axis charges for a line that did not fill its measure: two regions each half empty are worse than one full and one empty, and the square is what says so.
/// The last region of a run is free, because a page that ends is how a document ends and not a defect to be paid for.
fn slack_demerits(offered: ExactBlockExtent, consumed: ExactBlockExtent, last: bool) -> u128 {
    if last {
        return 0;
    }
    offered.squared_nonnegative_difference(consumed)
}

trait SearchProblem {
    fn line_count(&self) -> usize;

    fn last_slot(&self) -> RegionSlot;

    fn transition_budget(&self) -> usize;

    fn lowest_start(&self, end: usize) -> usize;

    fn break_penalty(&self, end: usize) -> u128;

    fn consumed(&self, start: usize, end: usize) -> ExactBlockExtent;

    fn offered(&self, slot: RegionSlot) -> ExactBlockExtent;
}

struct FlowProblem<'a> {
    lines: &'a [FlowLine],
    plan: &'a RegionPlan,
    prepared: &'a Prepared,
}

impl SearchProblem for FlowProblem<'_> {
    fn line_count(&self) -> usize {
        self.lines.len()
    }

    fn last_slot(&self) -> RegionSlot {
        RegionSlot(self.plan.extents.len())
    }

    fn transition_budget(&self) -> usize {
        self.plan.limits.max_search_transitions()
    }

    fn lowest_start(&self, end: usize) -> usize {
        lowest_start(self.lines, end)
    }

    fn break_penalty(&self, end: usize) -> u128 {
        break_penalty(self.lines, self.plan.orphan, self.plan.widow, end)
    }

    fn consumed(&self, start: usize, end: usize) -> ExactBlockExtent {
        self.prepared.consumed(start, end, self.plan.line_gap)
    }

    fn offered(&self, slot: RegionSlot) -> ExactBlockExtent {
        ExactBlockExtent::from_extent(self.plan.offered_at(slot.0))
    }
}

/// Cut `lines` into regions under `plan`.
///
/// # Errors
///
/// `compose.transition-limit` when the search would consider more arrangements than [`CompositionLimits`] permits.
/// Nothing else: a run that cannot be placed as the plan asks is placed anyway and reported, which is [ADR 0010](https://github.com/P4suta/jlreq/blob/main/docs/adr/0010-prohibition-is-not-a-penalty-value.md) on this axis.
pub fn flow(lines: &[FlowLine], plan: &RegionPlan) -> Result<Flow, ComposeError> {
    let prepared = Prepared::of(lines);
    let path = choose_path(lines, plan, &prepared)?;
    Ok(assemble(lines, plan, &path, &prepared))
}

fn choose_path(
    lines: &[FlowLine],
    plan: &RegionPlan,
    prepared: &Prepared,
) -> Result<ChosenPath, ComposeError> {
    let problem = FlowProblem {
        lines,
        plan,
        prepared,
    };
    let nodes = search::<SearchGraph, _>(&problem)?;
    Ok(chosen_path(&nodes, lines.len()))
}

fn search<G: SearchStorage, P: SearchProblem>(problem: &P) -> Result<G, ComposeError> {
    let lines = problem.line_count();
    let last_slot = problem.last_slot();
    let mut nodes = G::new();
    let mut charged = 0_usize;
    let budget = problem.transition_budget();

    for end in 1..=lines {
        let lowest = problem.lowest_start(end);
        let last = end == lines;
        let penalty = problem.break_penalty(end);
        nodes.begin_layer();
        for start in lowest..end {
            for offset in 0..nodes.layer_len(start) {
                let Some((id, node)) = nodes.source(start, offset) else {
                    continue;
                };
                charged = charged.saturating_add(1);
                if charged > budget {
                    return Err(ComposeError::new(
                        CompositionResource::SearchTransitions,
                        budget,
                        charged,
                    ));
                }
                let consumed = problem.consumed(start, end);
                let offered = problem.offered(node.slot);
                let overfull = consumed > offered;
                if overfull && end.saturating_sub(start) > 1 {
                    continue;
                }
                let mut edge = slack_demerits(offered, consumed, last);
                if overfull {
                    edge = edge.saturating_add(OVERFULL_PENALTY);
                }
                edge = edge.saturating_add(penalty);
                let cost = node.cost.saturating_add(edge);
                nodes.keep(Node {
                    end,
                    slot: node.slot.next(last_slot),
                    cost,
                    previous: Some(id),
                    region: node.slot,
                });
            }
        }
        nodes.finish_layer();
    }

    Ok(nodes)
}

/// Walk the chosen predecessors back into regions, and say what the plan could not do.
fn assemble(lines: &[FlowLine], plan: &RegionPlan, path: &ChosenPath, prepared: &Prepared) -> Flow {
    let end = lines.len();
    let mut regions = Vec::new();
    let mut diagnostics = Vec::new();
    for (before, after) in path.cuts.iter().zip(path.cuts.iter().skip(1)) {
        let start = before.line;
        let finish = after.line;
        let slot = after.region.0;
        let consumed = prepared.consumed(start, finish, plan.line_gap);
        let offered = plan.offered_at(slot);
        regions.push(Region::from_exact(start..finish, consumed, offered));
        if consumed > ExactBlockExtent::from_extent(offered) {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::RegionOverfull,
                severity: Severity::Warning,
                range: lines.get(start).map(FlowLine::range),
            });
        }
    }

    let mut placed = 0..end;
    if let Some(count) = plan.count {
        if regions.len() > count {
            let kept = regions.split_off(count);
            let first = kept.first().map_or(end, |region| region.lines.start);
            placed = 0..first;
            diagnostics.retain(|found| {
                found.range.as_ref().is_none_or(|range| {
                    range.start < lines.get(first).map_or(usize::MAX, |line| line.range.start)
                })
            });
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::RegionsExhausted,
                severity: Severity::Warning,
                range: lines.get(first).map(FlowLine::range),
            });
        }
    }
    Flow {
        regions,
        placed,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;
    use core::ops::Range;

    use super::{Flow, FlowLine, Region, RegionPlan, flow};
    use crate::axis::BlockExtent;
    use crate::limits::{CompositionLimits, CompositionResource};

    fn lines(extents: &[i32]) -> Vec<FlowLine> {
        extents
            .iter()
            .map(|extent| {
                FlowLine::new(0_usize..0_usize, BlockExtent::from_units(*extent), 0_usize)
                    .expect("non-negative extent")
            })
            .collect()
    }

    fn ranges(flow: &Flow) -> Vec<Range<usize>> {
        flow.regions.iter().map(Region::lines).collect()
    }

    #[test]
    fn regions_are_never_empty() {
        let plan = RegionPlan::builder(BlockExtent::from_units(1_000_i32))
            .extents([
                BlockExtent::from_units(1_000_i32),
                BlockExtent::from_units(1_i32),
            ])
            .build()
            .expect("positive extents");
        let flow = flow(&lines(&[1_000_i32, 1_000_i32]), &plan).expect("flow");
        assert_eq!(ranges(&flow), [0_usize..1_usize, 1_usize..2_usize]);
        assert_eq!(
            flow.regions
                .iter()
                .map(|region| region.offered().units())
                .collect::<Vec<_>>(),
            [1_000_i32, 1_i32]
        );
    }

    #[test]
    fn the_transition_budget_is_inclusive() {
        let plan = RegionPlan::builder(BlockExtent::from_units(1_000_i32))
            .limits(CompositionLimits::DEFAULT.with_max_search_transitions(0_usize))
            .build()
            .expect("positive extent");
        assert!(matches!(
            flow(&lines(&[1_000_i32]), &plan),
            Err(error)
                if error.resource_limit()
                    == Some((CompositionResource::SearchTransitions, 0_usize, 1_usize))
        ));
    }

    #[test]
    fn a_fitting_region_beats_an_overfull_one() {
        let plan = RegionPlan::builder(BlockExtent::from_units(2_000_i32))
            .extents([
                BlockExtent::from_units(1_000_i32),
                BlockExtent::from_units(500_i32),
            ])
            .build()
            .expect("positive extents");
        let flow = flow(&lines(&[0_i32, 0_i32, 1_500_i32]), &plan).expect("flow");
        assert_eq!(
            ranges(&flow),
            [0_usize..1_usize, 1_usize..2_usize, 2_usize..3_usize]
        );
        assert!(flow.diagnostics.is_empty());
    }

    #[test]
    fn every_reachable_region_slot_is_considered() {
        let plan = RegionPlan::builder(BlockExtent::from_units(2_000_i32))
            .extents([
                BlockExtent::from_units(1_000_i32),
                BlockExtent::from_units(1_i32),
                BlockExtent::from_units(2_000_i32),
            ])
            .build()
            .expect("positive extents");
        let flow = flow(&lines(&[1_000_i32, 0_i32, 1_000_i32, 1_000_i32]), &plan).expect("flow");
        assert_eq!(
            ranges(&flow),
            [0_usize..1_usize, 1_usize..2_usize, 2_usize..4_usize]
        );
        assert!(flow.diagnostics.is_empty());
    }
}
