// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::vec::Vec;
use core::ops::Range;

use crate::axis::{
    Block, BlockExtent, BlockOffset, ExactBlockExtent, Inline, InlineExtent, WideExtent, WideOffset,
};
use crate::construct::ConstructKind;
use crate::generated::rule_address;
use crate::layout::{
    ClusterPlacement, Diagnostic, DiagnosticCode, Layout, Line, PlacementOrigin, Severity, Trim,
    TrimSide,
};
use crate::limits::{ComposeError, CompositionLimits, CompositionResource, InvariantId};
use crate::model::WritingMode;
use crate::paragraph::{Alignment, Paragraph, Widow};
use crate::style::Style;
use crate::trace::{Categories, Fact, Phase, RuleAddress, SearchCost, Site, Trace};

use super::adjustment::{
    LineAdjustmentContext, LineMeasure, LineRecorder, ParallelUnit, append_line_end_reduction_site,
    append_table_reduction_sites, append_word_space_reduction_site, boundary_site,
    cluster_own_advance, effective_cluster_advance, frame_trim, hanging_amount, jidori_plan,
    line_site, parallel_unit_at, prepare_line_adjustments_with_scratch, trace_line_spacing,
    trace_placed_clusters, width_after_available_reduction_with_scratch,
};
use super::cost::{
    DISCRETIONARY_CHARGE, NOTHING, UNREACHED, component_sum, cost_sum, line_badness, line_overrun,
    line_shortfall, paragraph_em,
};
use super::placement::{
    AttachmentInput, ExactLine, LineTabInputs, PlacedBody, PlannedRubyAttachments,
    RubyAttachmentsInput, RubyLineView, RubyTraceBudget, TabRecording, add_widow_diagnostic,
    break_is_legal, line_head_indent, local_orientation, measure_line, place_attachments,
    plan_ruby_attachments, record_resolved_tabs, resolve_line_tabs_from_origin, widow_penalty,
};
use super::ruby::{
    class_of_cluster, class_of_cluster_with_style, listed_class_of_cluster,
    ruby_line_leading_separation, sets_nothing_at_a_line_head, width_with_sentence_space,
};
use super::search::{
    check_limit, cluster_index_at_or_after, fast_measure_line, fast_minimum_width,
    fast_width_after_available_reduction, furiwake_cluster_range, is_internal_furiwake_offset,
    line_adjustment_need, line_should_justify, search_candidate_precedes,
    search_lower_bound_exceeds, tate_chu_yoko_cluster_range, warichu_cluster_range,
};
use super::special::{
    ConstructPlacement, formula_break_penalty, furiwake_segment, place_furiwake_segment,
    place_tate_chu_yoko_group, place_warichu_segment, warichu_break_penalty, warichu_segment,
};

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;
mod pagination;

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod kani_laws;

mod joint;

#[derive(Debug, Clone, Copy)]
pub(super) struct Candidate {
    pub(super) offset: usize,
    pub(super) mandatory: bool,
    pub(super) discretionary: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Node {
    pub(super) cost: SearchCost,
    /// What the line from `previous` to this candidate cost on its own, the last term `cost` added.
    pub(super) edge: SearchCost,
    pub(super) previous: usize,
    pub(super) line_count: usize,
}

#[derive(Debug, Default)]
pub(super) struct PreparedParagraph {
    pub(super) candidate_ordinals: Vec<usize>,
    pub(super) legal_candidates: Vec<bool>,
    pub(super) natural_prefix: Vec<i64>,
    pub(super) minimum_prefix: Vec<i64>,
    pub(super) reduction_prefix: Vec<i64>,
    pub(super) line_end_reduction: Vec<i64>,
    /// What the reduction sites at the boundary after each cluster would give back that a line opening at that cluster does not offer.
    ///
    /// `reduction_prefix` is a paragraph-wide sum and cannot know where a line starts.
    /// A cluster that `sets_nothing_at_a_line_head` offers nothing at the boundary after it when it opens a line, so its entry is everything its boundary offers, and every other cluster's is zero.
    /// The index subtracts the entry at the span's first cluster, which is the same subtraction `collect_reduction_sites` makes by not pushing those sites, and the two stay one statement rather than two.
    pub(super) line_head_reduction: Vec<i64>,
    pub(super) regular: bool,
    pub(super) fast_measure: bool,
}

impl PreparedParagraph {
    pub(super) const fn new() -> Self {
        Self {
            candidate_ordinals: Vec::new(),
            legal_candidates: Vec::new(),
            natural_prefix: Vec::new(),
            minimum_prefix: Vec::new(),
            reduction_prefix: Vec::new(),
            line_end_reduction: Vec::new(),
            line_head_reduction: Vec::new(),
            regular: false,
            fast_measure: false,
        }
    }

    pub(super) fn clear(&mut self) {
        self.candidate_ordinals.clear();
        self.legal_candidates.clear();
        self.natural_prefix.clear();
        self.minimum_prefix.clear();
        self.reduction_prefix.clear();
        self.line_head_reduction.clear();
        self.line_end_reduction.clear();
        self.regular = false;
        self.fast_measure = false;
    }
}

#[derive(Debug, Clone)]
pub(super) struct WarichuSegment {
    pub(super) range: Range<usize>,
    pub(super) leading_bracket: Option<usize>,
    pub(super) first_lane: Range<usize>,
    pub(super) second_lane: Range<usize>,
    pub(super) trailing_bracket: Option<usize>,
    pub(super) first_width: InlineExtent,
    pub(super) second_width: InlineExtent,
    pub(super) advance: InlineExtent,
}

#[derive(Debug, Clone)]
pub(super) struct FuriwakeSegment {
    pub(super) range: Range<usize>,
    pub(super) lanes: Vec<Range<usize>>,
    pub(super) block_extents: Vec<BlockExtent>,
    pub(super) line_gap: BlockExtent,
    pub(super) advance: InlineExtent,
    pub(super) block_extent: BlockExtent,
}

pub(super) const fn segment_units(extent: InlineExtent) -> i32 {
    extent.units()
}

#[derive(Debug, Clone)]
pub(super) struct JidoriPlan {
    pub(super) range: Range<usize>,
    pub(super) extra_after: Vec<i32>,
    /// Interior boundaries the surplus was spread across.
    /// Zero means none may open, and the whole surplus fell after the run's last character.
    pub(super) opened: usize,
    pub(super) natural: i64,
}

impl JidoriPlan {
    pub(super) fn extra_after(&self, ordinal: usize) -> i32 {
        ordinal
            .checked_sub(self.range.start)
            .and_then(|local| self.extra_after.get(local))
            .copied()
            .unwrap_or(0)
    }

    const fn opened_boundaries(&self) -> usize {
        self.opened
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ComplexKind {
    Ornamented,
    SimpleRuby,
    JukugoRuby,
    TateChuYoko,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ComplexIdentity {
    pub(super) kind: ComplexKind,
    pub(super) construct: usize,
    pub(super) member: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpansionSite {
    None,
    Site {
        weight: i32,
        bounded: Option<(i32, u8)>,
        residual: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReductionSite {
    pub(super) boundary: usize,
    pub(super) weight: i32,
    pub(super) capacity: i32,
    pub(super) stage: u8,
    pub(super) discrete: bool,
}

#[derive(Debug, Default)]
pub(super) struct DistributionScratch {
    pub(super) weights: Vec<i32>,
    pub(super) assigned: Vec<i64>,
    pub(super) capacities: Vec<i64>,
    pub(super) remainder_eligible: Vec<bool>,
}

impl DistributionScratch {
    pub(super) const fn new() -> Self {
        Self {
            weights: Vec::new(),
            assigned: Vec::new(),
            capacities: Vec::new(),
            remainder_eligible: Vec::new(),
        }
    }

    fn clear(&mut self) {
        self.weights.clear();
        self.assigned.clear();
        self.capacities.clear();
        self.remainder_eligible.clear();
    }
}

#[derive(Debug, Default)]
pub(super) struct LineScratch {
    pub(super) reduction_sites: Vec<ReductionSite>,
    pub(super) stage_reductions: Vec<ReductionSite>,
    pub(super) expansion_sites: Vec<ExpansionSite>,
    pub(super) distribution_sites: Vec<(usize, i32, Option<i32>)>,
    pub(super) construct_ordinals: Vec<usize>,
    pub(super) distribution: DistributionScratch,
}

impl LineScratch {
    pub(super) const fn new() -> Self {
        Self {
            reduction_sites: Vec::new(),
            stage_reductions: Vec::new(),
            expansion_sites: Vec::new(),
            distribution_sites: Vec::new(),
            construct_ordinals: Vec::new(),
            distribution: DistributionScratch::new(),
        }
    }

    fn clear(&mut self) {
        self.reduction_sites.clear();
        self.stage_reductions.clear();
        self.expansion_sites.clear();
        self.distribution_sites.clear();
        self.construct_ordinals.clear();
        self.distribution.clear();
    }

    /// What the reduction sites collected so far give back together.
    fn reduction_capacity(&self) -> i64 {
        self.reduction_sites.iter().fold(0_i64, |sum, site| {
            sum.saturating_add(i64::from(site.capacity))
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LineContext {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) index: usize,
}

#[derive(Clone, Copy)]
pub(super) struct LineInput<'a> {
    pub(super) paragraph: &'a Paragraph,
    pub(super) style: &'a Style,
    pub(super) context: LineContext,
}

#[derive(Clone, Copy)]
pub(super) struct ParagraphInput<'a> {
    pub(super) paragraph: &'a Paragraph,
    pub(super) style: &'a Style,
}

struct SearchPass<'a> {
    input: ParagraphInput<'a>,
    widow: Widow,
    em: i32,
    prunes: bool,
}

#[derive(Clone, Copy)]
struct CandidateEdge {
    start: usize,
    end: usize,
}

#[derive(Clone, Copy)]
struct CandidateLine {
    edge: CandidateEdge,
    context: LineContext,
    source_start: usize,
    candidate: Candidate,
    is_last: bool,
}

#[derive(Clone, Copy)]
struct CandidateMeasurement {
    natural_width: i64,
    reduced_width: i64,
    available: i64,
}

#[derive(Clone, Copy)]
struct CandidateCharges {
    delta: i64,
    shortfall: u64,
    badness: u64,
    discretionary: u64,
    warichu: u64,
    formula: u64,
    widow: u64,
    edge_cost: SearchCost,
}

struct CandidateEvaluation {
    line: CandidateLine,
    measurement: CandidateMeasurement,
    charges: CandidateCharges,
    total_cost: SearchCost,
    best_cost: SearchCost,
    accepted: bool,
}

impl LineContext {
    pub(super) const fn with_style<'a>(
        self,
        paragraph: &'a Paragraph,
        style: &'a Style,
    ) -> LineInput<'a> {
        LineInput {
            paragraph,
            style,
            context: self,
        }
    }

    /// The line's ordinal as a trace site numbers it, `u32::MAX` for every line past the last one a site can number.
    pub(super) fn ordinal(self) -> u32 {
        match u32::try_from(self.index) {
            Ok(ordinal) => ordinal,
            Err(_) => u32::MAX,
        }
    }
}

struct LinePreparation<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    context: LineContext,
    is_last: bool,
}

struct LineFit {
    content_width: i64,
    sentence_space: InlineExtent,
    available: i64,
    remaining: i64,
    alignment_offset: i64,
    justify: bool,
    need: i64,
}

struct PlannedLineBody {
    rendered: RenderedLineBody,
    ruby: PlannedRubyAttachments,
    alignment_offset: i64,
    fitting_width: i64,
    jidori: Option<Vec<JidoriPlan>>,
}

struct PositionedLine {
    body: PlannedLineBody,
    block_origin: WideOffset<Block>,
}

struct JidoriRecording<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    context: LineContext,
    runs: Option<&'a [JidoriPlan]>,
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

struct NaturalLineBody {
    planned: super::jidori::PlannedLine,
    origin: WideOffset<Inline>,
    content_width: i64,
    complete: bool,
    expansion: super::adjustment::ExpansionPlan,
}

struct PendingLineBody {
    natural: NaturalLineBody,
    fit: LineFit,
}

fn natural_line_body(preparation: &LinePreparation<'_>) -> Result<NaturalLineBody, ComposeError> {
    let &LinePreparation {
        paragraph,
        style,
        context,
        ..
    } = preparation;
    let planned = super::jidori::plan_line(paragraph, style, context)?;
    let indent = line_head_indent(paragraph, style, context);
    let ruby_leading = ruby_line_leading_separation(context.with_style(paragraph, style))?;
    let origin =
        WideOffset::<Inline>::from_wide(i64::from(indent).saturating_add(i64::from(ruby_leading)));
    let resolved = resolve_line_tabs_from_origin(
        paragraph,
        context,
        &LineTabInputs {
            style,
            advances: &planned.advances,
            reservations: &planned.reservations,
            adjustments: &[],
            origin,
        },
    )?;
    let content_width = resolved.advances.iter().fold(
        i64::from(indent).saturating_add(i64::from(ruby_leading)),
        |sum, advance| sum.saturating_add(i64::from(advance.units())),
    );
    Ok(NaturalLineBody {
        planned,
        origin,
        content_width,
        complete: resolved.complete,
        expansion: resolved.expansion,
    })
}

fn advances_with_sentence_space(
    advances: &[InlineExtent],
    space: InlineExtent,
) -> impl Iterator<Item = InlineExtent> + '_ {
    let mut body = advances.iter().copied();
    let ending = body.next_back().map(|last| last.clamped_add(space));
    body.chain(ending)
}

fn line_fit(preparation: &LinePreparation<'_>, occupied: i64) -> LineFit {
    const HALVES_PER_WHOLE: i64 = 2;
    let &LinePreparation {
        paragraph,
        style,
        context,
        is_last,
    } = preparation;
    let (content_width, sentence_space) =
        width_with_sentence_space(context.with_style(paragraph, style), occupied);
    let available = i64::from(paragraph.line_extent_units());
    let remaining = available.saturating_sub(content_width);
    let alignment_offset = match paragraph.alignment {
        Alignment::Start | Alignment::Justify => 0,
        Alignment::Center => remaining
            .max(0)
            .checked_div(HALVES_PER_WHOLE)
            .unwrap_or_default(),
        Alignment::End => remaining.max(0),
    };
    let justify = line_should_justify(
        paragraph.alignment,
        is_last,
        remaining,
        context.start.abs_diff(context.end),
    );
    LineFit {
        content_width,
        sentence_space,
        available,
        remaining,
        alignment_offset,
        justify,
        need: line_adjustment_need(remaining, justify),
    }
}

fn record_line_fit(preparation: &LinePreparation<'_>, fit: &LineFit, trace: &mut Trace) {
    if !trace.wants(Categories::PLACE) {
        return;
    }
    let context = preparation.context;
    trace.push(
        line_site(
            preparation.paragraph,
            context.ordinal(),
            context.start,
            context.end,
        ),
        Fact::LineFit {
            is_last: preparation.is_last,
            content_width: fit.content_width,
            available: fit.available,
            remaining: fit.remaining,
            cluster_count: context.start.abs_diff(context.end),
            justify: fit.justify,
            need: fit.need,
            alignment_offset: fit.alignment_offset,
        },
    );
}

/// A reusable whole-paragraph composer.
///
/// All temporary search memory is retained between calls.
/// The returned Layout owns its placements and never borrows this scratch state.
#[derive(Debug, Default)]
pub struct Composer {
    limits: CompositionLimits,
    pub(super) transitions: usize,
    pub(super) candidates: Vec<Candidate>,
    pub(super) nodes: Vec<Node>,
    /// The first search's nodes while a widow minimum's second search runs, so that a first arrangement that stands is reported with the costs that chose it.
    pub(super) natural_nodes: Vec<Node>,
    pub(super) chosen: Vec<usize>,
    pub(super) line_advances: Vec<i32>,
    pub(super) line_adjustments: Vec<i32>,
    pub(super) line_scratch: LineScratch,
    pub(super) prepared: PreparedParagraph,
    /// Whether the search weighs every contender for every candidate and skips none on the lower bound.
    ///
    /// That is the search `docs/decisions/line-break-cost.md` defines the answer by, and the one the pruned search is held to by the tests that set this.
    /// It exists in test builds only, so every composition a caller can ask for prunes.
    #[cfg(test)]
    pub(super) exhaustive: bool,
}

const fn missing_origin() -> ComposeError {
    ComposeError::invariant(InvariantId::SearchOriginMissing)
}

impl Composer {
    /// Build an empty reusable composer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            limits: CompositionLimits::DEFAULT,
            transitions: 0,
            candidates: Vec::new(),
            nodes: Vec::new(),
            natural_nodes: Vec::new(),
            chosen: Vec::new(),
            line_advances: Vec::new(),
            line_adjustments: Vec::new(),
            line_scratch: LineScratch::new(),
            prepared: PreparedParagraph::new(),
            #[cfg(test)]
            exhaustive: false,
        }
    }

    /// Build a reusable composer with explicit deterministic resource limits.
    #[must_use]
    pub const fn with_limits(limits: CompositionLimits) -> Self {
        Self {
            limits,
            transitions: 0,
            candidates: Vec::new(),
            nodes: Vec::new(),
            natural_nodes: Vec::new(),
            chosen: Vec::new(),
            line_advances: Vec::new(),
            line_adjustments: Vec::new(),
            line_scratch: LineScratch::new(),
            prepared: PreparedParagraph::new(),
            #[cfg(test)]
            exhaustive: false,
        }
    }

    /// The limits used by subsequent composition calls.
    #[must_use]
    pub const fn limits(&self) -> CompositionLimits {
        self.limits
    }

    /// Search transitions and special inspections charged by the most recent composition.
    ///
    /// The count resets at the start of each composition, including an empty paragraph or a refusal.
    /// A charge that exceeds the limit is reported by [`ComposeError`] and is not added here.
    #[must_use]
    pub const fn search_transitions(&self) -> usize {
        self.transitions
    }

    /// Replace the limits used by subsequent composition calls.
    pub const fn set_limits(&mut self, limits: CompositionLimits) {
        self.limits = limits;
    }

    /// Normalize, choose breaks globally, and place one validated paragraph.
    ///
    /// # Errors
    ///
    /// [`ComposeError::ResourceLimit`] when the paragraph exceeds a [`CompositionLimits`] maximum.
    /// [`ComposeError::Invariant`] when an internal invariant fails.
    pub fn compose(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
    ) -> Result<Layout, ComposeError> {
        let mut trace = Trace::off();
        self.compose_inner(paragraph, style, &mut trace)
    }

    /// Compose one validated paragraph and record why it came out that way.
    ///
    /// The answer is the answer [`compose`](Self::compose) gives: both call one implementation, and the sink the untraced entry passes records nothing.
    /// Events are appended, so one buffer may serve a whole document, and a [`ComposeError`] still leaves behind the decisions taken before it.
    ///
    /// # Errors
    ///
    /// [`ComposeError::ResourceLimit`] when the paragraph exceeds a [`CompositionLimits`] maximum.
    /// [`ComposeError::Invariant`] when an internal invariant fails.
    pub fn compose_traced(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        trace: &mut Trace,
    ) -> Result<Layout, ComposeError> {
        self.compose_inner(paragraph, style, trace)
    }

    fn compose_inner(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        trace: &mut Trace,
    ) -> Result<Layout, ComposeError> {
        self.reset_for_call();
        if !paragraph.text.clusters().is_empty() {
            self.check_static_limits(paragraph)?;
        }
        super::ruby::validate_ruby_sources(paragraph)?;
        if paragraph.text.clusters().is_empty() {
            return Ok(Layout::empty());
        }
        self.prepare_candidates(paragraph);
        trace.enter(Phase::Prepare);
        self.prepare_indexes(paragraph, style);
        self.trace_paragraph(paragraph, style, trace);
        trace.enter(Phase::Search);
        if let Err(refusal) = self.search(ParagraphInput { paragraph, style }, trace, Widow::Allow)
        {
            self.trace_refusal(paragraph, &refusal, trace);
            return Err(refusal);
        }
        self.backtrack()?;
        if let Err(refusal) = self.buy_off_a_widow(paragraph, style, trace) {
            self.trace_refusal(paragraph, &refusal, trace);
            return Err(refusal);
        }
        trace.enter(Phase::Placement);
        self.place(paragraph, style, trace)
    }

    fn trace_paragraph(&self, paragraph: &Paragraph, style: &Style, trace: &mut Trace) {
        if trace.wants(Categories::PREPARE) {
            trace.push(
                Site::paragraph(
                    0..paragraph.text.clusters().len(),
                    0..paragraph.text.source().len(),
                ),
                Fact::ParagraphPrepared {
                    clusters: paragraph.text.clusters().len(),
                    candidates: self.candidates.len(),
                    constructs: paragraph.constructs.len(),
                    fast_measure: self.prepared.fast_measure,
                    line_extent: paragraph.line_extent,
                    writing_mode: paragraph.writing_mode,
                    alignment: paragraph.alignment,
                },
            );
        }
        record_classes(paragraph, style, trace);
    }

    pub(super) fn reset_for_call(&mut self) {
        self.transitions = 0;
        self.candidates.clear();
        self.nodes.clear();
        self.natural_nodes.clear();
        self.chosen.clear();
        self.line_advances.clear();
        self.line_adjustments.clear();
        self.line_scratch.clear();
        self.prepared.clear();
    }

    fn check_static_limits(&self, paragraph: &Paragraph) -> Result<(), ComposeError> {
        check_limit(
            CompositionResource::Clusters,
            self.limits.max_clusters(),
            paragraph.text.clusters().len(),
        )?;
        check_limit(
            CompositionResource::BreakCandidates,
            self.limits.max_break_candidates(),
            paragraph.breaks.len(),
        )?;
        check_limit(
            CompositionResource::Constructs,
            self.limits.max_constructs(),
            paragraph.constructs.len(),
        )?;
        check_limit(
            CompositionResource::TabStops,
            self.limits.max_tab_stops(),
            paragraph.tab_stops.len(),
        )
    }

    fn charge_transitions(&mut self, amount: usize) -> Result<(), ComposeError> {
        self.transitions = crate::limits::charged_search_transitions(
            self.transitions,
            amount,
            self.limits.max_search_transitions(),
        )?;
        Ok(())
    }

    pub(super) fn prepare_candidates(&mut self, paragraph: &Paragraph) {
        self.candidates.clear();
        self.candidates.push(Candidate {
            offset: 0,
            mandatory: true,
            discretionary: false,
        });
        self.candidates.extend(
            paragraph
                .breaks
                .iter()
                .filter(|opportunity| !is_internal_furiwake_offset(paragraph, opportunity.offset()))
                .map(|opportunity| Candidate {
                    offset: opportunity.offset(),
                    mandatory: opportunity.is_mandatory(),
                    discretionary: opportunity.is_discretionary(),
                }),
        );
    }

    pub(super) fn prepare_indexes(&mut self, paragraph: &Paragraph, style: &Style) {
        self.prepared.candidate_ordinals.extend(
            self.candidates
                .iter()
                .map(|candidate| cluster_index_at_or_after(paragraph, candidate.offset)),
        );
        self.prepared
            .legal_candidates
            .extend(self.candidates.iter().map(|candidate| {
                candidate.mandatory || break_is_legal(paragraph, style, candidate.offset)
            }));

        self.prepared.regular = paragraph.constructs.is_empty()
            && !paragraph
                .line_tabs
                .iter()
                .copied()
                .any(core::convert::identity);
        self.prepared.fast_measure = !paragraph
            .line_tabs
            .iter()
            .copied()
            .any(core::convert::identity)
            && paragraph.constructs.iter().all(|construct| {
                matches!(
                    construct.structure(),
                    ConstructKind::TateChuYoko(_)
                        | ConstructKind::Emphasis { .. }
                        | ConstructKind::ReferenceMark { .. }
                        | ConstructKind::Script { .. }
                        | ConstructKind::Formula(_)
                )
            });
        if !self.prepared.fast_measure {
            return;
        }
        self.prepare_measurement_indexes(paragraph, style);
    }

    fn prepare_measurement_indexes(&mut self, paragraph: &Paragraph, style: &Style) {
        let cluster_count = paragraph.text.clusters().len();
        self.prepared
            .natural_prefix
            .reserve(cluster_count.saturating_add(1));
        self.prepared
            .minimum_prefix
            .reserve(cluster_count.saturating_add(1));
        self.prepared
            .reduction_prefix
            .reserve(cluster_count.saturating_add(1));
        self.prepared.line_end_reduction.reserve(cluster_count);
        self.prepared.natural_prefix.push(0);
        self.prepared.minimum_prefix.push(0);
        self.prepared.reduction_prefix.push(0);

        for ordinal in 0..cluster_count {
            let natural = i64::from(effective_cluster_advance(paragraph, style, ordinal));
            let previous_natural = self.prepared.natural_prefix.last().copied().unwrap_or(0);
            self.prepared
                .natural_prefix
                .push(previous_natural.saturating_add(natural));

            let minimum = if sets_nothing_at_a_line_head(paragraph, style, ordinal) {
                0
            } else {
                i64::from(cluster_own_advance(paragraph, ordinal))
            };
            let previous_minimum = self.prepared.minimum_prefix.last().copied().unwrap_or(0);
            self.prepared
                .minimum_prefix
                .push(previous_minimum.saturating_add(minimum));

            self.line_scratch.reduction_sites.clear();
            if paragraph
                .text
                .clusters()
                .get(ordinal.saturating_add(1))
                .is_some()
            {
                append_word_space_reduction_site(
                    paragraph,
                    ordinal,
                    0,
                    &mut self.line_scratch.reduction_sites,
                );
                append_table_reduction_sites(
                    ParagraphInput { paragraph, style },
                    ordinal,
                    0,
                    &mut self.line_scratch.reduction_sites,
                );
            }
            let capacity = self.line_scratch.reduction_capacity();
            let previous_capacity = self.prepared.reduction_prefix.last().copied().unwrap_or(0);
            self.prepared
                .reduction_prefix
                .push(previous_capacity.saturating_add(capacity));
            self.prepared.line_head_reduction.push(
                if sets_nothing_at_a_line_head(paragraph, style, ordinal) {
                    capacity
                } else {
                    0
                },
            );

            self.line_scratch.reduction_sites.clear();
            append_line_end_reduction_site(
                ParagraphInput { paragraph, style },
                ordinal,
                0,
                &mut self.line_scratch.reduction_sites,
            );
            self.prepared
                .line_end_reduction
                .push(self.line_scratch.reduction_capacity());
        }
    }

    /// Say that the paragraph was refused, and how much work had been charged for it.
    ///
    /// The refusal itself is the caller's `ComposeError`; what a reader cannot recover from that is how far the search had got, so that is what this records.
    fn trace_refusal(&self, paragraph: &Paragraph, refusal: &ComposeError, trace: &mut Trace) {
        if trace.wants(Categories::SEARCH) {
            let Some((_, limit, _)) = refusal.resource_limit() else {
                return;
            };
            trace.push(
                Site::paragraph(
                    0..paragraph.text.clusters().len(),
                    0..paragraph.text.source().len(),
                ),
                Fact::SearchRefused {
                    charged: self.transitions,
                    limit,
                },
            );
        }
    }

    /// §3.5.4's own mechanism, in two passes.
    ///
    /// > The intent of widow adjustment of paragraphs is to avoid that the last line of a
    /// > paragraph contains less than a given number of characters.
    ///
    /// The paragraph is arranged first without the minimum.
    /// Where the last line falls short,
    /// it is arranged again *with* it — and the second arrangement is taken only if it satisfies the minimum and has the **same number of lines**, because §3.5.4's own figures buy a short last line off by shortening the line before it, and taking a line away is not shortening the one before the last.
    /// Where nothing can, the first arrangement stands and `layout.widow` says so.
    ///
    /// It had been one pass with the shortfall in the cost, which meant a widow could be bought with **a line that does not fit the measure**: a paragraph whose minimum no arrangement could reach was composed past its own 行長 to avoid a short last line,
    /// and `layout.overfull` reported the result.
    /// The measure is the 基本版面's own design parameter and §3.5.4 states an intent about the text on it; an intent does not outrank the page.
    /// `docs/decisions/widow-threshold.md` records the reading.
    fn buy_off_a_widow(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        trace: &mut Trace,
    ) -> Result<(), ComposeError> {
        let Widow::MinimumClusters(minimum) = paragraph.widow else {
            return Ok(());
        };
        if self.widow_is_satisfied(paragraph) {
            return Ok(());
        }
        let natural_clusters = self.last_line_clusters(paragraph);
        let natural = core::mem::take(&mut self.chosen);
        core::mem::swap(&mut self.nodes, &mut self.natural_nodes);
        self.search(ParagraphInput { paragraph, style }, trace, paragraph.widow)?;
        self.backtrack()?;
        let bought_clusters = self.last_line_clusters(paragraph);
        let bought = self.chosen.len() == natural.len() && self.widow_is_satisfied(paragraph);
        if trace.wants(Categories::WIDOW) {
            trace.push(
                Site::paragraph(
                    0..paragraph.text.clusters().len(),
                    0..paragraph.text.source().len(),
                ),
                Fact::WidowPass {
                    minimum: usize::from(minimum),
                    natural_clusters,
                    natural_lines: natural.len().saturating_sub(1),
                    bought_clusters,
                    bought_lines: self.chosen.len().saturating_sub(1),
                    bought,
                },
            );
        }
        if bought {
            return Ok(());
        }
        self.chosen = natural;
        core::mem::swap(&mut self.nodes, &mut self.natural_nodes);
        Ok(())
    }

    /// How many clusters the arrangement now chosen leaves on its last line.
    fn last_line_clusters(&self, paragraph: &Paragraph) -> usize {
        let Some(last) = self.chosen.len().checked_sub(2) else {
            return 0;
        };
        let start = self.candidates[self.chosen[last]].offset;
        let end = self.candidates[self.chosen[last.saturating_add(1)]].offset;
        cluster_index_at_or_after(paragraph, end)
            .saturating_sub(cluster_index_at_or_after(paragraph, start))
    }

    /// Whether the arrangement now chosen gives its last line the minimum the caller asked.
    fn widow_is_satisfied(&self, paragraph: &Paragraph) -> bool {
        let Widow::MinimumClusters(minimum) = paragraph.widow else {
            return true;
        };
        let Some(last) = self.chosen.len().checked_sub(2) else {
            return true;
        };
        let start = self.candidates[self.chosen[last]].offset;
        let end = self.candidates[self.chosen[last.saturating_add(1)]].offset;
        let count = cluster_index_at_or_after(paragraph, end)
            .saturating_sub(cluster_index_at_or_after(paragraph, start));
        count >= usize::from(minimum)
    }

    fn search(
        &mut self,
        input: ParagraphInput<'_>,
        trace: &mut Trace,
        widow: Widow,
    ) -> Result<(), ComposeError> {
        let ParagraphInput { paragraph, .. } = input;
        self.initialize_search()?;
        #[cfg(not(test))]
        let prunes = self.prepared.regular;
        #[cfg(test)]
        let prunes = self.prepared.regular && !self.exhaustive;
        let pass = SearchPass {
            input,
            widow,
            em: paragraph_em(paragraph),
            prunes,
        };

        let mut mandatory_partition_start = 0_usize;
        for end in 1..self.candidates.len() {
            let candidate = *self.candidates.get(end).ok_or_else(missing_origin)?;
            if !self
                .prepared
                .legal_candidates
                .get(end)
                .copied()
                .ok_or_else(missing_origin)?
            {
                if trace.wants(Categories::KINSOKU) {
                    let ordinal = *self
                        .prepared
                        .candidate_ordinals
                        .get(end)
                        .ok_or_else(missing_origin)?;
                    trace.push(
                        Site::paragraph(ordinal..ordinal, candidate.offset..candidate.offset),
                        Fact::SearchCandidateRefused { candidate: end },
                    );
                }
                continue;
            }
            for start in (mandatory_partition_start..end).rev() {
                if self.search_edge(&pass, CandidateEdge { start, end }, trace)? {
                    break;
                }
            }
            if candidate.mandatory {
                mandatory_partition_start = end;
            }
        }
        Ok(())
    }

    fn initialize_search(&mut self) -> Result<(), ComposeError> {
        self.nodes.clear();
        self.nodes.resize(
            self.candidates.len(),
            Node {
                cost: UNREACHED,
                edge: NOTHING,
                previous: 0,
                line_count: 0,
            },
        );
        let Some(origin) = self.nodes.first_mut() else {
            return Err(ComposeError::invariant(InvariantId::SearchOriginMissing));
        };
        *origin = Node {
            cost: NOTHING,
            edge: NOTHING,
            previous: 0,
            line_count: 0,
        };
        Ok(())
    }

    fn candidate_line(
        &self,
        edge: CandidateEdge,
        index: usize,
    ) -> Result<CandidateLine, ComposeError> {
        let ordinals = &self.prepared.candidate_ordinals;
        let context = LineContext {
            start: *ordinals.get(edge.start).ok_or_else(missing_origin)?,
            end: *ordinals.get(edge.end).ok_or_else(missing_origin)?,
            index,
        };
        Ok(CandidateLine {
            edge,
            context,
            source_start: self
                .candidates
                .get(edge.start)
                .ok_or_else(missing_origin)?
                .offset,
            candidate: *self.candidates.get(edge.end).ok_or_else(missing_origin)?,
            is_last: edge.end.checked_add(1) == Some(self.candidates.len()),
        })
    }

    fn search_edge(
        &mut self,
        pass: &SearchPass<'_>,
        edge: CandidateEdge,
        trace: &mut Trace,
    ) -> Result<bool, ComposeError> {
        self.charge_transitions(1)?;
        let start = *self.nodes.get(edge.start).ok_or_else(missing_origin)?;
        if start.cost == UNREACHED {
            return Ok(false);
        }
        let line = self.candidate_line(edge, start.line_count)?;
        if !self.prepared.regular {
            self.charge_transitions(
                line.context
                    .end
                    .saturating_sub(line.context.start)
                    .saturating_add(pass.input.paragraph.constructs.len()),
            )?;
        }
        let measurement = self.measure_candidate_line(pass.input, line)?;
        let charges = Self::candidate_charges(pass, line, &measurement);
        let total_cost = cost_sum(start.cost, charges.edge_cost);
        let current = self.nodes.get_mut(edge.end).ok_or_else(missing_origin)?;
        let accepted = search_candidate_precedes(total_cost, edge.start, *current);
        if accepted {
            *current = Node {
                cost: total_cost,
                edge: charges.edge_cost,
                previous: edge.start,
                line_count: line.context.index.saturating_add(1),
            };
        }
        let evaluation = CandidateEvaluation {
            line,
            measurement,
            charges,
            total_cost,
            best_cost: current.cost,
            accepted,
        };
        Self::record_candidate(&evaluation, trace);
        Ok(self.search_bound_stops(pass, &evaluation, trace))
    }

    fn measure_candidate_line(
        &mut self,
        input: ParagraphInput<'_>,
        line: CandidateLine,
    ) -> Result<CandidateMeasurement, ComposeError> {
        let ParagraphInput { paragraph, style } = input;
        let CandidateLine {
            context,
            source_start,
            candidate,
            is_last,
            ..
        } = line;
        let LineContext {
            start: start_ordinal,
            end: end_ordinal,
            index: line_number,
        } = context;
        let tabbed = paragraph
            .line_tabs
            .get(start_ordinal..end_ordinal)
            .is_some_and(|signs| signs.iter().any(|sign| *sign));
        let measured_width = if tabbed {
            let work = end_ordinal
                .checked_sub(start_ordinal)
                .and_then(|span| span.checked_add(1))
                .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
            self.charge_transitions(work)?;
            self.prepare_line_body(
                &LinePreparation {
                    paragraph,
                    style,
                    context: LineContext {
                        start: start_ordinal,
                        end: end_ordinal,
                        index: line_number,
                    },
                    is_last,
                },
                &mut Trace::off(),
            )?
            .fitting_width
        } else if self.prepared.fast_measure {
            fast_measure_line(&self.prepared, context.with_style(paragraph, style))
        } else {
            measure_line(input, source_start, candidate.offset, line_number)?
        };
        let available = i64::from(paragraph.line_extent_units());
        let reduced_extent = if tabbed {
            measured_width
        } else if self.prepared.fast_measure {
            fast_width_after_available_reduction(
                &self.prepared,
                context.with_style(paragraph, style),
                LineMeasure {
                    natural: measured_width,
                    available,
                },
            )
        } else {
            width_after_available_reduction_with_scratch(
                input,
                &(source_start..candidate.offset),
                LineMeasure {
                    natural: measured_width,
                    available,
                },
                &mut self.line_scratch.reduction_sites,
            )
        };
        Ok(CandidateMeasurement {
            natural_width: measured_width,
            reduced_width: reduced_extent,
            available,
        })
    }

    fn candidate_charges(
        pass: &SearchPass<'_>,
        line: CandidateLine,
        measurement: &CandidateMeasurement,
    ) -> CandidateCharges {
        let ParagraphInput { paragraph, style } = pass.input;
        let CandidateLine {
            source_start,
            candidate,
            is_last,
            ..
        } = line;
        let delta = measurement
            .available
            .saturating_sub(measurement.reduced_width);
        let shortfall = line_shortfall(delta, pass.em);
        let badness = line_badness(shortfall, is_last, style.adjustment_preference());
        let discretionary = if candidate.discretionary {
            DISCRETIONARY_CHARGE
        } else {
            0
        };
        let warichu = warichu_break_penalty(paragraph, candidate.offset);
        let formula = formula_break_penalty(paragraph, candidate.offset);
        let widow = if is_last {
            widow_penalty(pass.widow, paragraph, source_start, candidate.offset)
        } else {
            0
        };
        let charges = component_sum(
            component_sum(discretionary, warichu),
            component_sum(formula, widow),
        );
        let edge_cost = SearchCost {
            overrun: line_overrun(delta),
            rest: component_sum(badness, charges),
        };
        CandidateCharges {
            delta,
            shortfall,
            badness,
            discretionary,
            warichu,
            formula,
            widow,
            edge_cost,
        }
    }

    fn record_candidate(evaluation: &CandidateEvaluation, trace: &mut Trace) {
        let CandidateLine {
            edge: CandidateEdge { start, end },
            context,
            source_start,
            candidate,
            is_last,
        } = evaluation.line;
        let LineContext {
            start: start_ordinal,
            end: end_ordinal,
            ..
        } = context;
        let CandidateMeasurement {
            natural_width: measured_width,
            reduced_width: reduced_extent,
            available,
        } = evaluation.measurement;
        let CandidateCharges {
            delta,
            shortfall,
            badness,
            discretionary,
            warichu,
            formula,
            widow,
            edge_cost,
        } = evaluation.charges;
        let cost = evaluation.total_cost;
        let accepted = evaluation.accepted;
        if trace.wants(Categories::SEARCH_CANDIDATES) {
            trace.push(
                Site::paragraph(start_ordinal..end_ordinal, source_start..candidate.offset),
                Fact::SearchCandidate {
                    start_candidate: start,
                    end_candidate: end,
                    natural_width: measured_width,
                    reduced_width: reduced_extent,
                    available,
                    delta,
                    shortfall,
                    badness,
                    discretionary,
                    warichu,
                    formula,
                    widow,
                    edge_cost,
                    total_cost: cost,
                    is_last,
                    accepted,
                },
            );
        }
    }

    fn search_bound_stops(
        &self,
        pass: &SearchPass<'_>,
        evaluation: &CandidateEvaluation,
        trace: &mut Trace,
    ) -> bool {
        let CandidateLine {
            edge: CandidateEdge { start, end },
            context,
            source_start,
            candidate,
            ..
        } = evaluation.line;
        let LineContext {
            start: start_ordinal,
            end: end_ordinal,
            ..
        } = context;
        let available = evaluation.measurement.available;
        if pass.prunes {
            let minimum_width = fast_minimum_width(&self.prepared, start_ordinal, end_ordinal);
            if search_lower_bound_exceeds(minimum_width, available, evaluation.best_cost) {
                if trace.wants(Categories::SEARCH_CANDIDATES) {
                    trace.push(
                        Site::paragraph(start_ordinal..end_ordinal, source_start..candidate.offset),
                        Fact::SearchBoundStop {
                            start_candidate: start,
                            end_candidate: end,
                            minimum_width,
                            available,
                            best_cost: evaluation.best_cost,
                        },
                    );
                }
                return true;
            }
        }
        false
    }

    fn backtrack(&mut self) -> Result<(), ComposeError> {
        self.chosen.clear();
        let Some(mut cursor) = self.nodes.len().checked_sub(1) else {
            return Err(ComposeError::invariant(InvariantId::SearchOriginMissing));
        };
        while let Some(node) = self.nodes.get(cursor) {
            if node.cost == UNREACHED {
                break;
            }
            self.chosen.push(cursor);
            if cursor == 0 {
                self.chosen.reverse();
                return Ok(());
            }
            if node.previous >= cursor {
                break;
            }
            cursor = node.previous;
        }
        self.chosen.clear();
        Err(ComposeError::invariant(InvariantId::SearchOriginMissing))
    }

    /// Place every line the search chose, one after another along the block axis.
    ///
    /// Each line's block origin is the exact sum of the exact block extents of the lines before it, negated in vertical writing, and it is handed to the line unclamped, so that the line clamps each of its own block coordinates once, from its exact value (`docs/decisions/integer-contract-edges.md`).
    fn place(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        trace: &mut Trace,
    ) -> Result<Layout, ComposeError> {
        let mut layout = Layout::empty();
        let mut block_cursor = WideOffset::<Block>::zero();
        for line_index in 0..self.chosen.windows(2).len() {
            let Some(&[start, end, ..]) = self.chosen.get(line_index..) else {
                return Err(missing_origin());
            };
            let line = self.candidate_line(CandidateEdge { start, end }, line_index)?;
            self.trace_line_choice(line, trace)?;
            let block_origin = line_origin(paragraph.writing_mode, block_cursor);
            let start_cluster = line.context.start;
            let end_cluster = line.context.end;
            let (line, exact_width, exact_block_extent) = self.place_line(
                &LinePreparation {
                    paragraph,
                    style,
                    context: line.context,
                    is_last: line.is_last,
                },
                block_origin,
                trace,
            )?;
            report_frame_contradictions(
                paragraph,
                start_cluster,
                end_cluster,
                &mut layout.diagnostics,
            );
            if exact_width > i64::from(paragraph.line_extent_units()) {
                layout.diagnostics.push(Diagnostic {
                    code: DiagnosticCode::Overfull,
                    severity: Severity::Warning,
                    range: Some(line.range.clone()),
                });
            }
            block_cursor =
                block_cursor.advanced_by(exact_block_extent.max(WideExtent::from_wide(1_i64)));
            layout.lines.push(line);
        }
        add_widow_diagnostic(paragraph, &mut layout);
        Ok(layout)
    }

    /// Report one line the search settled on, and what that line alone cost.
    ///
    /// The edge cost is the one the search charged the line when it kept the pair, the term it added to reach the line's end; the running total is recoverable by addition and is not restated here.
    fn trace_line_choice(
        &self,
        choice: CandidateLine,
        trace: &mut Trace,
    ) -> Result<(), ComposeError> {
        if !trace.wants(Categories::SEARCH) {
            return Ok(());
        }
        let start_candidate = choice.edge.start;
        let end_candidate = choice.edge.end;
        let edge_cost = self
            .nodes
            .get(end_candidate)
            .ok_or_else(missing_origin)?
            .edge;
        let clusters = choice.context.start..choice.context.end;
        let bytes = choice.source_start..choice.candidate.offset;
        let line = match u32::try_from(choice.context.index) {
            Ok(line) => line,
            Err(_) => u32::MAX,
        };
        trace.push(
            Site::on_line(line, clusters, bytes),
            Fact::LineChosen {
                line,
                start_candidate,
                end_candidate,
                edge_cost,
            },
        );
        Ok(())
    }

    /// Place one line at its exact `block_origin`, and answer the line with its exact width and its exact block extent, in that order, as they are before they are clamped.
    ///
    /// A layout reports every length as an `i32`, the exact value clamped to that range where it lies outside it (`docs/decisions/integer-contract-edges.md`).
    /// Whether a line runs past the measure is a fact about its exact width, what the line's clusters and the space between them add up to less what hangs, and `layout.overfull` is decided by it: a line one unit past a measure of `i32::MAX` reports an extent equal to the measure and is still past it.
    /// Where the next line starts is a fact about this line's exact block extent, its body with the room its annotations take, which can pass `i32::MAX` however small each of its parts is.
    ///
    /// The body is placed against the line's own origin, every block coordinate an offset from it, and [`place_attachments`] adds the exact origin to each once the annotations have said how much room they take, so that no block coordinate is ever computed from a clamped origin.
    /// Each cluster's exact inline position is kept beside the one it reports, and [`place_attachments`] sets every annotation from its base's exact position, so that no inline position is computed from a clamped one either.
    fn prepare_line_body(
        &mut self,
        preparation: &LinePreparation<'_>,
        trace: &mut Trace,
    ) -> Result<PlannedLineBody, ComposeError> {
        if joint::required(preparation) {
            return joint::prepare(self, preparation, trace);
        }
        let &LinePreparation {
            paragraph,
            style,
            context,
            ..
        } = preparation;
        let natural = natural_line_body(preparation)?;
        let fit = line_fit(preparation, natural.content_width);
        record_line_fit(preparation, &fit, trace);
        trace_line_spacing(paragraph, style, context, trace);
        prepare_line_adjustments_with_scratch(
            LineAdjustmentContext {
                paragraph,
                style,
                recorder: LineRecorder {
                    line: context.ordinal(),
                    start: context.start,
                    end: context.end,
                    trace,
                },
            },
            super::adjustment::LineAdjustment::new(fit.need, natural.expansion),
            &mut self.line_adjustments,
            &mut self.line_scratch,
        )?;
        self.finish_line_body(preparation, &PendingLineBody { natural, fit }, trace)
    }

    fn finish_line_body(
        &mut self,
        preparation: &LinePreparation<'_>,
        pending: &PendingLineBody,
        trace: &mut Trace,
    ) -> Result<PlannedLineBody, ComposeError> {
        let &LinePreparation {
            paragraph,
            style,
            context,
            ..
        } = preparation;
        let PendingLineBody { natural, fit } = pending;
        let resolved = resolve_line_tabs_from_origin(
            paragraph,
            context,
            &LineTabInputs {
                style,
                advances: &natural.planned.advances,
                reservations: &natural.planned.reservations,
                adjustments: &self.line_adjustments,
                origin: natural.origin,
            },
        )?;
        self.line_advances.clear();
        self.line_advances.extend(
            advances_with_sentence_space(&resolved.advances, fit.sentence_space)
                .map(InlineExtent::units),
        );
        let rendered = render_line_body(
            &LineBodyInput {
                style,
                paragraph,
                context,
                advances: &self.line_advances,
                adjustments: &self.line_adjustments,
                initial_origin: natural
                    .origin
                    .advanced_by(WideExtent::from_wide(fit.alignment_offset)),
            },
            trace,
        )?;
        record_resolved_tabs(
            paragraph,
            &TabRecording {
                line: context,
                body: &rendered.placed,
            },
            &resolved,
            trace,
        )?;
        let occupied = WideOffset::from_wide(fit.alignment_offset)
            .extent_to(rendered.cursor)
            .units();
        let hanging = hanging_amount(
            ParagraphInput {
                paragraph,
                style: preparation.style,
            },
            context.end,
            occupied,
            fit.available,
        );
        let final_width = line_width(occupied, hanging);
        let ruby = plan_line_ruby(preparation, &rendered, trace)?;
        Ok(PlannedLineBody {
            rendered,
            ruby,
            alignment_offset: fit.alignment_offset,
            fitting_width: candidate_fitting_width(
                fit,
                final_width,
                natural.complete && resolved.complete,
            ),
            jidori: None,
        })
    }

    fn place_line(
        &mut self,
        preparation: &LinePreparation<'_>,
        block_origin: WideOffset<Block>,
        trace: &mut Trace,
    ) -> Result<(Line, i64, WideExtent<Block>), ComposeError> {
        let body = self.prepare_line_body(preparation, trace)?;
        self.finish_placed_line(preparation, PositionedLine { body, block_origin }, trace)
    }

    fn finish_placed_line(
        &mut self,
        preparation: &LinePreparation<'_>,
        positioned: PositionedLine,
        trace: &mut Trace,
    ) -> Result<(Line, i64, WideExtent<Block>), ComposeError> {
        let &LinePreparation {
            paragraph,
            style,
            context,
            ..
        } = preparation;
        let PositionedLine { body, block_origin } = positioned;
        let clusters = &paragraph.text.clusters()[context.start..context.end];
        let PlannedLineBody {
            rendered,
            ruby,
            alignment_offset,
            jidori,
            ..
        } = body;
        let RenderedLineBody {
            placed,
            cursor,
            block_extent,
        } = rendered;

        trace_placed_clusters(
            context,
            &placed.clusters,
            |offset| block_origin.translated_by(offset).narrow(),
            trace,
        );

        let range = clusters
            .first()
            .zip(clusters.last())
            .map_or(0..0, |(first, last)| first.range().start..last.range().end);
        let occupied = WideOffset::<Inline>::from_wide(alignment_offset)
            .extent_to(cursor)
            .units();
        let hanging = placed_line_hanging(context.with_style(paragraph, style), occupied, trace);
        record_line_reasoning(
            &JidoriRecording {
                paragraph,
                style,
                context,
                runs: jidori.as_deref(),
            },
            trace,
        )?;
        let PlacedBody {
            clusters: placed,
            exact_inline,
        } = placed;
        let mut line = Line {
            range,
            inline_origin: WideOffset::<Inline>::from_wide(alignment_offset).narrow(),
            block_origin: block_origin.narrow(),
            inline_extent: WideExtent::<Inline>::from_wide(line_width(occupied, hanging)).narrow(),
            block_extent,
            clusters: placed,
            attachments: Vec::new(),
            trims: line_trims(paragraph, context.start, context.end),
        };
        let exact_block_extent = place_attachments(
            AttachmentInput {
                input: context.with_style(paragraph, style),
                exact: ExactLine {
                    block_origin,
                    positions: &exact_inline,
                    ruby: Some(ruby),
                },
            },
            &mut line,
            &mut self.line_scratch.construct_ordinals,
            trace,
        )?;
        trace_line_finished(
            line_site(paragraph, context.ordinal(), context.start, context.end),
            &line,
            trace,
        );
        Ok((line, line_width(occupied, hanging), exact_block_extent))
    }
}

const fn line_origin(mode: WritingMode, block_cursor: WideOffset<Block>) -> WideOffset<Block> {
    match mode {
        WritingMode::HorizontalTb => block_cursor,
        WritingMode::VerticalRl => block_cursor.reflected(),
    }
}

fn placed_line_hanging(input: LineInput<'_>, occupied: i64, trace: &mut Trace) -> i64 {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let available = i64::from(paragraph.line_extent_units());
    let hanging = hanging_amount(
        ParagraphInput { paragraph, style },
        context.end,
        occupied,
        available,
    );
    if hanging != 0 && trace.wants(Categories::HANGING) {
        trace.push(
            line_site(paragraph, context.ordinal(), context.start, context.end),
            Fact::Hanging {
                occupied,
                available,
                amount: hanging,
            },
        );
    }
    hanging
}

fn plan_line_ruby(
    preparation: &LinePreparation<'_>,
    body: &RenderedLineBody,
    trace: &Trace,
) -> Result<PlannedRubyAttachments, ComposeError> {
    let context = preparation.context;
    let clusters = preparation
        .paragraph
        .text
        .clusters()
        .get(context.start..context.end)
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    let source_range = clusters
        .first()
        .zip(clusters.last())
        .map_or(0..0, |(first, last)| first.range().start..last.range().end);
    plan_ruby_attachments(
        &RubyAttachmentsInput {
            paragraph: preparation.paragraph,
            style: preparation.style,
            context,
            line: RubyLineView {
                source_range,
                clusters: &body.placed.clusters,
                exact_inline: &body.placed.exact_inline,
            },
        },
        &RubyTraceBudget {
            categories: if trace.wants(Categories::RUBY) {
                Categories::RUBY
            } else {
                Categories::NONE
            },
            max_events: trace.max_events(),
        },
        None,
    )
}

pub(super) struct RenderedLineBody {
    pub(super) placed: PlacedBody,
    pub(super) cursor: WideOffset<Inline>,
    pub(super) block_extent: BlockExtent,
}

pub(super) struct LineBodyInput<'a> {
    pub(super) style: &'a Style,
    pub(super) paragraph: &'a Paragraph,
    pub(super) context: LineContext,
    pub(super) advances: &'a [i32],
    pub(super) adjustments: &'a [i32],
    pub(super) initial_origin: WideOffset<Inline>,
}

struct BodyRenderStep {
    previous_ordinal: usize,
    next_local: usize,
}

struct PositionedLineBodyInput<'a, 'b> {
    line: &'a LineBodyInput<'b>,
    ordinal: usize,
    local: usize,
}

pub(super) struct FuriwakeBodyInput {
    pub(super) source: Range<usize>,
    pub(super) columns: u16,
    pub(super) line_gap: BlockExtent,
}

pub(super) fn render_line_body(
    input: &LineBodyInput<'_>,
    trace: &mut Trace,
) -> Result<RenderedLineBody, ComposeError> {
    render_line_body_with_pressure(input, &[], trace)
}

pub(super) fn render_line_body_with_pressure(
    input: &LineBodyInput<'_>,
    charges: &[WideExtent<Inline>],
    trace: &mut Trace,
) -> Result<RenderedLineBody, ComposeError> {
    let clusters = input
        .paragraph
        .text
        .clusters()
        .get(input.context.start..input.context.end)
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    if !charges.is_empty() && charges.len() != clusters.len() {
        return Err(ComposeError::invariant(InvariantId::ClusterSourceInvalid));
    }
    let mut body = RenderedLineBody {
        placed: PlacedBody::with_capacity(clusters.len()),
        cursor: input.initial_origin,
        block_extent: line_block_extent(input.paragraph, input.context.start, input.context.end),
    };
    let mut local = 0;
    while local < clusters.len() {
        let ordinal = input.context.start.saturating_add(local);
        let unit = parallel_unit_at(
            input.paragraph,
            ordinal,
            &(input.context.start..input.context.end),
        )?;
        let positioned = PositionedLineBodyInput {
            line: input,
            ordinal,
            local,
        };
        let step = match unit {
            Some(unit) => render_parallel_body(&positioned, &mut body, unit, trace)?,
            None => render_ordinary_body(&positioned, &mut body)?,
        };
        body.cursor = body
            .cursor
            .advanced_by(body_pressure_at(charges, &(local..step.next_local))?);
        let boundary = step.previous_ordinal.saturating_sub(input.context.start);
        body.cursor = body.cursor.advanced_by(WideExtent::from_wide(i64::from(
            input.adjustments.get(boundary).copied().unwrap_or(0_i32),
        )));
        local = step.next_local;
    }
    Ok(body)
}

pub(super) fn body_pressure_at(
    charges: &[WideExtent<Inline>],
    consumed: &Range<usize>,
) -> Result<WideExtent<Inline>, ComposeError> {
    if charges.is_empty() {
        return Ok(WideExtent::zero());
    }
    let invalid = || ComposeError::invariant(InvariantId::ClusterSourceInvalid);
    let selected = charges.get(consumed.clone()).ok_or_else(invalid)?;
    let (head, tail) = selected.split_first().ok_or_else(invalid)?;
    if *head < WideExtent::zero() || tail.iter().any(|held| *held != WideExtent::zero()) {
        return Err(invalid());
    }
    Ok(*head)
}

fn render_parallel_body(
    positioned: &PositionedLineBodyInput<'_, '_>,
    body: &mut RenderedLineBody,
    unit: ParallelUnit,
    trace: &mut Trace,
) -> Result<BodyRenderStep, ComposeError> {
    let input = positioned.line;
    let ordinal = positioned.ordinal;
    let local = positioned.local;
    match unit {
        ParallelUnit::Furiwake {
            source: group,
            columns,
            gap: line_gap,
            ..
        } => render_furiwake_body(
            positioned,
            body,
            FuriwakeBodyInput {
                source: group,
                columns,
                line_gap,
            },
            trace,
        ),
        ParallelUnit::Warichu { source: group, .. } => {
            let segment = warichu_segment(
                input.paragraph,
                input.style,
                group,
                input.context.start..input.context.end,
            );
            if trace.wants(Categories::STRUCTURE) {
                trace.push(
                    line_site(
                        input.paragraph,
                        input.context.ordinal(),
                        ordinal,
                        segment.range.end,
                    ),
                    Fact::Warichu {
                        first_width: segment.first_width,
                        second_width: segment.second_width,
                        advance: segment.advance,
                    },
                );
            }
            place_warichu_segment(
                ConstructPlacement {
                    paragraph: input.paragraph,
                    inline: body.cursor,
                    line_extent: body.block_extent,
                },
                &segment,
                &mut body.placed,
            )?;
            let charged = input
                .advances
                .get(local)
                .copied()
                .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
            body.cursor = body
                .cursor
                .advanced_by(WideExtent::from_wide(i64::from(charged)));
            Ok(BodyRenderStep {
                previous_ordinal: segment.range.end.saturating_sub(1),
                next_local: local.saturating_add(segment.range.end.saturating_sub(ordinal)),
            })
        },
        ParallelUnit::TateChuYoko(group) => {
            render_tate_chu_yoko_body(positioned, body, group, trace)
        },
    }
}

fn render_furiwake_body(
    positioned: &PositionedLineBodyInput<'_, '_>,
    body: &mut RenderedLineBody,
    furiwake: FuriwakeBodyInput,
    trace: &mut Trace,
) -> Result<BodyRenderStep, ComposeError> {
    let input = positioned.line;
    let ordinal = positioned.ordinal;
    let local = positioned.local;
    let columns = furiwake.columns;
    let segment = furiwake_segment(input.paragraph, furiwake, input.context.end);
    if trace.wants(Categories::STRUCTURE) {
        trace.push(
            line_site(
                input.paragraph,
                input.context.ordinal(),
                ordinal,
                segment.range.end,
            ),
            Fact::Furiwake {
                columns,
                lanes: segment.lanes.len(),
                line_gap: segment.line_gap,
                advance: segment.advance,
                block_extent: segment.block_extent,
            },
        );
    }
    body.block_extent = body.block_extent.max(segment.block_extent);
    place_furiwake_segment(
        ConstructPlacement {
            paragraph: input.paragraph,
            inline: body.cursor,
            line_extent: body.block_extent,
        },
        &segment,
        &mut body.placed,
    )?;
    let charged = input
        .advances
        .get(local)
        .copied()
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    body.cursor = body
        .cursor
        .advanced_by(WideExtent::from_wide(i64::from(charged)));
    Ok(BodyRenderStep {
        previous_ordinal: segment.range.end.saturating_sub(1),
        next_local: local.saturating_add(segment.range.end.saturating_sub(ordinal)),
    })
}

fn render_tate_chu_yoko_body(
    positioned: &PositionedLineBodyInput<'_, '_>,
    body: &mut RenderedLineBody,
    group: Range<usize>,
    trace: &mut Trace,
) -> Result<BodyRenderStep, ComposeError> {
    let input = positioned.line;
    let ordinal = positioned.ordinal;
    let local = positioned.local;
    let group_end = group.end.min(input.context.end);
    let member_count = group_end.saturating_sub(ordinal);
    let horizontal_width = (ordinal..group_end).fold(0_i64, |sum, member| {
        sum.saturating_add(i64::from(cluster_own_advance(input.paragraph, member)))
    });
    let horizontal_extent = WideExtent::<Block>::from_wide(horizontal_width).narrow();
    body.block_extent = body.block_extent.max(horizontal_extent);
    if trace.wants(Categories::STRUCTURE) {
        trace.push(
            line_site(input.paragraph, input.context.ordinal(), ordinal, group_end),
            Fact::TateChuYoko {
                members: member_count,
                horizontal_width: ExactBlockExtent::from_wide(WideExtent::<Block>::from_wide(
                    horizontal_width,
                )),
                block_extent: horizontal_extent,
            },
        );
    }
    place_tate_chu_yoko_group(
        ConstructPlacement {
            paragraph: input.paragraph,
            inline: body.cursor,
            line_extent: body.block_extent,
        },
        ordinal..group_end,
        horizontal_extent,
        &mut body.placed,
    )?;
    let charged = input
        .advances
        .get(local)
        .copied()
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    body.cursor = body
        .cursor
        .advanced_by(WideExtent::from_wide(i64::from(charged)));
    Ok(BodyRenderStep {
        previous_ordinal: group_end.saturating_sub(1),
        next_local: local.saturating_add(member_count),
    })
}

fn render_ordinary_body(
    positioned: &PositionedLineBodyInput<'_, '_>,
    body: &mut RenderedLineBody,
) -> Result<BodyRenderStep, ComposeError> {
    let input = positioned.line;
    let ordinal = positioned.ordinal;
    let local = positioned.local;
    let cluster = input
        .paragraph
        .text
        .clusters()
        .get(ordinal)
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    let advance = input
        .advances
        .get(local)
        .copied()
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    let size = cluster
        .size_override()
        .unwrap_or_else(|| input.paragraph.text.size());
    let frame = cluster
        .frame_override()
        .unwrap_or_else(|| input.paragraph.text.frame());
    body.block_extent = body.block_extent.max(size.block());
    let (writing_mode, transform) = local_orientation(input.paragraph, ordinal, frame);
    body.placed.push(body.cursor, |inline| ClusterPlacement {
        origin: PlacementOrigin::Cluster(ordinal),
        range: cluster.range(),
        inline,
        block: BlockOffset::zero(),
        advance: WideExtent::<Inline>::from_wide(i64::from(advance)).narrow(),
        size,
        frame,
        writing_mode,
        transform,
    });
    body.cursor = body
        .cursor
        .advanced_by(WideExtent::from_wide(i64::from(advance)));
    Ok(BodyRenderStep {
        previous_ordinal: ordinal,
        next_local: local.saturating_add(1),
    })
}

fn trace_line_finished(site: Site, line: &Line, trace: &mut Trace) {
    if trace.wants(Categories::PLACE) {
        trace.push(
            site,
            Fact::LineFinished {
                inline_origin: line.inline_origin,
                block_origin: line.block_origin,
                inline_extent: line.inline_extent,
                block_extent: line.block_extent,
                clusters: line.clusters.len(),
                attachments: line.attachments.len(),
            },
        );
    }
}

/// A line's exact width: what its clusters and the space between them occupy, less what hangs past the measure.
///
/// It is the width `layout.overfull` is decided by and the width the line's reported extent is clamped from (`docs/decisions/integer-contract-edges.md`); `hanging` is never more than `occupied`, and the saturation this states is never reached.
const fn line_width(occupied: i64, hanging: i64) -> i64 {
    occupied.saturating_sub(hanging)
}

/// The block extent a line takes, decided before anything on it is placed.
///
/// A construct is centered in its line and the line is as wide as its widest construct, so the two cannot be settled in one pass: a construct placed against the extent known so far is centered against a number that a later construct on the same line can still raise.
/// This walks the same branches the placement loop does and answers only the extent question, so the placement loop can start from the answer.
/// `docs/adr/0030-a-construct-is-centered-in-its-line.md` records what centering against the extent known so far cost.
///
/// Annotations are not counted.
/// They are reserved after the body is placed and stand beside it, so a construct is centered in the body the line composed,
/// not in the room its ruby needed.
fn line_block_extent(
    paragraph: &Paragraph,
    start_cluster: usize,
    end_cluster: usize,
) -> BlockExtent {
    let mut extent = paragraph.text.size().block();
    let mut ordinal = start_cluster;
    while ordinal < end_cluster {
        if let Some((group, columns, line_gap)) = furiwake_cluster_range(paragraph, ordinal)
            .filter(|(group, _, _)| group.start == ordinal)
        {
            let segment = furiwake_segment(
                paragraph,
                FuriwakeBodyInput {
                    source: group,
                    columns,
                    line_gap,
                },
                end_cluster,
            );
            extent = extent.max(segment.block_extent);
            ordinal = segment.range.end.max(ordinal.saturating_add(1));
        } else if let Some(group) = warichu_cluster_range(paragraph, ordinal)
            .filter(|group| group.start.max(start_cluster) == ordinal)
        {
            ordinal = group.end.min(end_cluster).max(ordinal.saturating_add(1));
        } else if let Some(group) =
            tate_chu_yoko_cluster_range(paragraph, ordinal).filter(|group| group.start == ordinal)
        {
            let group_end = group.end.min(end_cluster);
            let horizontal_extent =
                (ordinal..group_end).fold(WideExtent::<Block>::zero(), |sum, member| {
                    sum.saturating_add(WideExtent::from_wide(i64::from(cluster_own_advance(
                        paragraph, member,
                    ))))
                });
            extent = extent.max(horizontal_extent.narrow());
            ordinal = group_end.max(ordinal.saturating_add(1));
        } else {
            let cluster = &paragraph.text.clusters()[ordinal];
            let size = cluster
                .size_override()
                .unwrap_or_else(|| paragraph.text.size());
            extent = extent.max(size.block());
            ordinal = ordinal.saturating_add(1);
        }
    }
    extent
}

/// Where a construct of `construct_extent` starts, centered in a line of `line_extent`, as an offset from the line's block origin.
///
/// The answer is the construct's **low** edge along the physical block axis,
/// which is the block-start edge in `HorizontalTb` and the block-end edge in `VerticalRl`, because that axis runs backwards there.
/// Callers that name a cell by its block-start edge add the cell's own extent back in vertical writing; `place_furiwake_segment` and `place_warichu_segment` do that for their lanes and the tate-chu-yoko loop does it for its members.
///
/// When the construct is wider than the line the surplus is split evenly, which is the same expression: a line already grew to hold anything that could be wider, so this is centering, not clamping.
///
/// It is an offset and not a coordinate because the line's origin may lie past `i32::MAX`, and a coordinate computed from the origin a response reports would be computed from a clamped number; [`place_attachments`] adds the exact origin to it.
pub(super) fn construct_block_start(
    writing_mode: WritingMode,
    line_extent: BlockExtent,
    construct_extent: BlockExtent,
) -> WideOffset<Block> {
    let line_extent = WideExtent::from_extent(line_extent);
    let surplus = line_extent
        .saturating_sub(WideExtent::from_extent(construct_extent))
        .half_trunc();
    match writing_mode {
        WritingMode::HorizontalTb => WideOffset::zero().advanced_by(surplus),
        WritingMode::VerticalRl => WideOffset::zero()
            .retreated_by(line_extent)
            .advanced_by(surplus),
    }
}

/// Every conditional space this line took out of a caller's advance, in cluster order.
///
/// The composer works in one geometry — the specification's, in which §3.1.2's five classes occupy half an em and every conditional space is explicit at a boundary — and a caller who declares `Frame::FullEm` has supplied that space inside the advance.
/// Subtracting it is `frame_trim`'s; saying so is this, because ADR 0002 requires that nothing this library takes off a caller's own measurement is taken in silence.
///
/// The address is §3.1.2 itself rather than a Table 1 cell.
/// A trim states where a space already lives, and §3.1.2 is the sentence that says it lives inside the advance; a Table 1 cell says how much a *boundary* spends, which is a different statement about a different quantity (ADR 0014).
fn line_trims(paragraph: &Paragraph, start_cluster: usize, end_cluster: usize) -> Vec<Trim> {
    let mut trims = Vec::new();
    for ordinal in start_cluster..end_cluster {
        let trim = frame_trim(paragraph, ordinal);
        if trim.is_empty() {
            continue;
        }
        if trim.before > 0_i32 {
            trims.push(Trim {
                cluster: ordinal,
                amount: WideExtent::<Inline>::from_wide(i64::from(trim.before)).narrow(),
                side: TrimSide::Before,
                jlreq: TRIM_RULE,
            });
        }
        if trim.after > 0_i32 {
            trims.push(Trim {
                cluster: ordinal,
                amount: WideExtent::<Inline>::from_wide(i64::from(trim.after)).narrow(),
                side: TrimSide::After,
                jlreq: TRIM_RULE,
            });
        }
    }
    trims
}

/// Say what class each cluster composes under, and what decided it.
///
/// A class is a function of an occurrence ([ADR 0008](https://github.com/P4suta/jlreq/blob/main/docs/adr/0008-classification-is-a-function-of-an-occurrence.md)),
/// so the same code point can be two classes in one paragraph and every table lookup downstream turns on which.
/// Five published readings answer questions nobody could see being answered — the ambiguous context, the unlisted code point, the compatibility ideograph, the qualified grouped numeral, the inexpressible advance — and this is where each of them becomes visible.
///
/// `listed` is the class the code point alone would carry, present only where a construct overrode it.
/// Where the two agree there is nothing to say, and saying it would double the width of the commonest event in the family.
fn record_classes(paragraph: &Paragraph, style: &Style, trace: &mut Trace) {
    if !trace.wants(Categories::CLASSIFY) {
        return;
    }
    let clusters = paragraph.text.clusters();
    for ordinal in 0..clusters.len() {
        let class = class_of_cluster_with_style(paragraph, style, ordinal);
        let construct = paragraph
            .find_construct_containing(ordinal, |construct| {
                matches!(
                    construct.structure(),
                    ConstructKind::Ruby(_)
                        | ConstructKind::Emphasis { .. }
                        | ConstructKind::Script { .. }
                        | ConstructKind::ReferenceMark { .. }
                        | ConstructKind::TateChuYoko(_)
                )
            })
            .map(|(found, _)| found);
        let listed = construct
            .map(|_| listed_class_of_cluster(paragraph, Some(style), ordinal))
            .filter(|listed| *listed != class);
        trace.push(
            Site::paragraph(
                ordinal..ordinal.saturating_add(1),
                clusters.get(ordinal).map_or(0..0, crate::Cluster::range),
            ),
            Fact::ClusterClassified {
                ordinal,
                class,
                listed,
                construct,
            },
        );
    }
}

/// The sentence a trim rests on.
const TRIM_RULE: RuleAddress = rule_address::SECTION_3_1_2;

/// The two explanations a finished line owes that nothing else on it states.
fn record_line_reasoning(
    input: &JidoriRecording<'_>,
    trace: &mut Trace,
) -> Result<(), ComposeError> {
    record_trims(input.paragraph, input.context, trace);
    record_jidori(input, trace)
}

/// Say what §3.1.2 took out of each advance on this line, and what it was taken from.
///
/// `Line::trims` reports the amounts because a caller needs them to rebuild the cell it declared.
/// This says the same thing with the two numbers the *reasoning* turns on — the advance in hand and the half em it is normalized to — so a corpus-wide half em that moves shows up as a trace diff rather than only as a geometry one.
fn record_trims(paragraph: &Paragraph, context: LineContext, trace: &mut Trace) {
    let line = context.ordinal();
    let start_cluster = context.start;
    let end_cluster = context.end;
    if !trace.wants(Categories::TRIM) {
        return;
    }
    for ordinal in start_cluster..end_cluster {
        let trim = frame_trim(paragraph, ordinal);
        if trim.is_empty() {
            continue;
        }
        let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
            continue;
        };
        let size = cluster
            .size_override()
            .unwrap_or_else(|| paragraph.text.size());
        trace.push(
            boundary_site(
                paragraph,
                line,
                start_cluster,
                ordinal.saturating_sub(start_cluster),
            ),
            Fact::FrameTrimmed {
                ordinal,
                supplied: cluster.advance_units(),
                intrinsic: crate::spec::half_inline_size(size),
                before: trim.before,
                after: trim.after,
            },
        );
    }
}

/// Say how much room §3.7.3's stated cell count left a run, and where the room went.
///
/// Measurement, placement, and this trace use the same line-local plan.
fn record_jidori(input: &JidoriRecording<'_>, trace: &mut Trace) -> Result<(), ComposeError> {
    if !trace.wants(Categories::JIDORI) {
        return Ok(());
    }
    let JidoriRecording {
        paragraph,
        style,
        context,
        runs,
    } = *input;
    let legacy = match runs {
        Some(_) => None,
        None => Some(super::jidori::plan_line(paragraph, style, context)?),
    };
    let selected = runs
        .or_else(|| legacy.as_ref().map(|planned| planned.runs.as_slice()))
        .ok_or_else(|| ComposeError::invariant(InvariantId::ClusterSourceInvalid))?;
    let line = context.ordinal();
    let LineContext {
        start: start_cluster,
        end: end_cluster,
        ..
    } = context;
    for (ordinal, construct) in paragraph.constructs.iter().enumerate() {
        let ConstructKind::Jidori { range, cells } = construct.structure() else {
            continue;
        };

        let range = cluster_index_at_or_after(paragraph, range.start)
            ..cluster_index_at_or_after(paragraph, range.end);
        if range.start < start_cluster || range.end > end_cluster || range.start >= range.end {
            continue;
        }
        let cells = *cells;
        let held = selected.iter().find(|plan| plan.range == range).cloned();
        let plan = match held {
            Some(plan) => plan,
            None if runs.is_some() => continue,
            None => jidori_plan(context.with_style(paragraph, style), range.clone(), cells)?,
        };
        let natural = plan.natural;
        let target =
            i64::from(paragraph.text.size().inline_units()).saturating_mul(i64::from(cells));
        trace.push(
            line_site(paragraph, line, range.start, range.end),
            Fact::Jidori {
                construct: ordinal,
                cells,
                natural,
                target,
                surplus: target.saturating_sub(natural).max(0),
                sites: plan.opened_boundaries(),
            },
        );
    }
    Ok(())
}

/// Say so where a declared ideographic frame and the advance beside it cannot both be true.
///
/// `Frame::FullEm` states that the caller's advance holds §3.1.2's conditional space as well as the character.
/// An advance at or below the half em §3.1.2 calls the intrinsic width holds no such space, so the two statements contradict each other.
/// The layout is still produced from the advance the caller supplied — ADR 0002 does not let this library rewrite a measurement to fit a declaration — and the contradiction is reported rather than absorbed.
///
/// ADR 0019 recorded a `FrameContradictsAdvance` **error** the design no longer needed, and the identifier then existed in that one sentence and nowhere else: a caller declaring the ideographic frame with a half-em advance was neither normalized nor refused nor told.
/// This is the third answer, and the one ADR 0017's Consequences already assumed.
fn report_frame_contradictions(
    paragraph: &Paragraph,
    start_cluster: usize,
    end_cluster: usize,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for ordinal in start_cluster..end_cluster {
        let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
            continue;
        };
        let frame = cluster
            .frame_override()
            .unwrap_or_else(|| paragraph.text.frame());
        let class = class_of_cluster(paragraph, ordinal);
        if crate::spec::full_em_trim_weights(class, frame).is_none() {
            continue;
        }
        let size = cluster
            .size_override()
            .unwrap_or_else(|| paragraph.text.size());
        if cluster.advance_units() > crate::spec::half_inline_size(size) {
            continue;
        }
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::FrameContradictsAdvance,
            severity: Severity::Warning,
            range: Some(cluster.range()),
        });
    }
}
