// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read the candidate order, the pruning predicate and the two-pass replacement rule.
//!
//! All ranks here are reachable candidates with nonnegative widths on a regular line.
//! The minimum applies to the predecessors offered at one endpoint.

use super::center::{Error, definitions, required};
use super::{Entry, Tree};

const ROOT: &str = "crates/jlreq-core/src/lib.rs";
const MODEL: &str = "proofs/lean/Jlreq/Search.lean";
const TRACE: &str = "crates/jlreq-core/src/trace.rs";
const PIPELINE: &str = "crates/jlreq-core/src/pipeline.rs";
const SEARCH: &str = "crates/jlreq-core/src/pipeline/search.rs";
const COST: &str = "crates/jlreq-core/src/pipeline/cost.rs";
const PAGINATION: &str = "crates/jlreq-core/src/pipeline/composition/pagination.rs";
const COMPOSER: &str = "crates/jlreq-core/src/pipeline/composition.rs";

pub(super) fn check(tree: &Tree, entries: &[Entry]) -> Result<(), Error> {
    if !tree.paths.contains(ROOT) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    for (suffix, binding) in [
        ("picture_priority", "compare"),
        ("picture_address", "picture_columns"),
        ("failed_source", "failed_table"),
        ("failure_priority", "failed_table"),
        ("source_bound", "page_search"),
        ("last_source", "page_search"),
        ("carried_split", "advance"),
        ("pending_line", "ends_paragraph"),
        ("blank_edge", "ends_paragraph"),
        ("expiry", "advance"),
        ("native_deadlines", "advance"),
        ("short_suffix", "advance"),
        ("prefix_priority", "page_search"),
        ("projected_score", "compare"),
        ("capped_frontier", "keep"),
        ("minimum", "search_candidate_precedes"),
        ("backtrack_exact", "backtrack"),
        ("backtrack_offsets", "backtrack"),
        ("backtrack_partition", "backtrack"),
        ("tie", "search_candidate_precedes"),
        ("earlier_starts_lose", "fast_minimum_width"),
        ("pruning", "search_lower_bound_exceeds"),
        ("same_lines", "buy_off_a_widow"),
    ] {
        let name = format!("Jlreq.Search.{suffix}");
        if !entries
            .iter()
            .any(|entry| entry.name == name && entry.rust == binding)
        {
            return Err(Error::Missing(name));
        }
    }
    for module in ["search", "cost", "composition"] {
        tree.module_link(PIPELINE, module)?;
    }
    tree.primitives(required(tree, TRACE)?, ORDER)?;
    tree.primitives(required(tree, COST)?, OVERRUN)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/arith.rs")?,
        DIFFERENCE,
    )?;
    tree.primitives(required(tree, COMPOSER)?, WIDOW)?;
    tree.module_link(PIPELINE, "ruby")?;
    if !entries.iter().any(|entry| {
        entry.name == "Jlreq.Bisect.probes_length" && entry.rust == "search_phonetic_expansion"
    }) {
        return Err(Error::Missing("Jlreq.Bisect.probes_length".to_owned()));
    }
    tree.primitives(
        required(tree, "crates/jlreq-core/src/pipeline/ruby.rs")?,
        RUBY_BISECTION,
    )?;
    check_page_search(tree)?;
    let search = required(tree, SEARCH)?;
    check_widths(tree)?;
    for comparison in ["<", ">"] {
        if tree
            .primitives(search, &CANDIDATES.replace("COMPARE", comparison))
            .is_ok()
        {
            let projection = TERMS.replace("COMPARE", comparison);
            return definitions(tree, MODEL, "Search", &projection);
        }
    }
    Err(Error::Unsupported("candidate comparison or overrun bound"))
}

/// Check both passes of the paragraph search, including the stored predecessor and both cost components.
pub(super) fn check_line_search(tree: &Tree) -> Result<(), Error> {
    let composer = required(tree, COMPOSER)?;
    tree.primitives(composer, LINE_SEARCH)?;
    tree.primitives(composer, SEARCH_CHARGES)?;
    tree.module_link(COMPOSER, "joint")?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/pipeline/composition/joint.rs")?,
        JOINT_REPAIRS,
    )?;
    check_widths(tree)?;
    tree.primitives(composer, WIDOW)?;
    tree.primitives(required(tree, TRACE)?, ORDER)?;
    tree.primitives(required(tree, COST)?, OVERRUN)?;
    tree.primitives(required(tree, COST)?, PREFIX_COST)?;
    tree.primitives(required(tree, COST)?, LINE_PRICES)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/arith.rs")?,
        PRODUCT_COST,
    )?;
    tree.primitives(composer, EDGE_CHARGES)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/pipeline/special.rs")?,
        DISPLAY_PENALTY,
    )?;
    tree.primitives(required(tree, "crates/jlreq-core/src/arith.rs")?, ADD_COST)?;
    tree.primitives(required(tree, SEARCH)?, &CANDIDATES.replace("COMPARE", "<"))
}

fn check_widths(tree: &Tree) -> Result<(), Error> {
    tree.module_link(PIPELINE, "adjustment")?;
    let adjustment = required(tree, "crates/jlreq-core/src/pipeline/adjustment.rs")?;
    tree.primitives(adjustment, TERMINAL_REDUCTION)?;
    tree.primitives(adjustment, OWN_ADVANCE)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/arith.rs")?,
        WIDTH_SUMS,
    )?;
    tree.primitives(required(tree, SEARCH)?, WIDTH_FLOOR)?;
    tree.primitives(required(tree, COMPOSER)?, WIDTH_PREFIX)
}

const RUBY_BISECTION: &str = r"
/// Find a fitting expansion for a jukugo compound by the bisection in `Jlreq.Bisect`.
///
/// The search retains both endpoint plans and rebuilds an interior answer once.
/// The nonnegative `i64` interval needs at most 63 halvings by `Jlreq.Bisect.probes_length`.
fn search_phonetic_expansion<Plan>(
    maximum_expansion: i64,
    mut build: impl FnMut(i64) -> Option<Plan>,
) -> Option<Plan> {
    build(0).or_else(|| {
        let mut lower = 1_i64;
        let mut upper = maximum_expansion;
        let upper_plan = build(upper)?;
        for _ in 1..i64::BITS {
            if lower >= upper {
                break;
            }
            let middle = lower.checked_add(upper.checked_sub(lower)?.checked_div(2)?)?;
            if build(middle).is_some() {
                upper = middle;
            } else {
                lower = middle.checked_add(1)?;
            }
        }
        if lower == maximum_expansion {
            Some(upper_plan)
        } else {
            build(lower)
        }
    })
}
";

const OWN_ADVANCE: &str = r#"
/// The width a cluster of the paragraph's own text occupies, in the geometry composition works in.
///
/// The caller's advance less whatever §3.1.2 says is already inside it.
/// Every place that means "how wide is this character" reads this rather than `Cluster::advance`, because ADR 0017 decides that there is one geometry and it is the specification's: a warichu's own bracket, a tate-chu-yoko run's members, the floor a line can shrink to and a ruby's overhang bound are all the same question, and two of them answering it differently is how the five commonest punctuation classes end up half an em apart.
pub(super) fn cluster_own_advance(paragraph: &Paragraph, ordinal: usize) -> i32 {
    paragraph.text.clusters().get(ordinal).map_or(0, |cluster| {
        clamped_metric_difference(
            cluster.advance_units(),
            frame_trim(paragraph, ordinal).total(),
        )
    })
}

impl FrameTrim {
    const fn total(self) -> i32 {
        clamped_metric_sum(self.before, self.after)
    }
}
"#;

const WIDTH_SUMS: &str = r"
/// Combine signed layout metrics, clamping at the 32-bit reporting bounds.
pub(crate) const fn clamped_metric_sum(left: i32, right: i32) -> i32 {
    left.saturating_add(right)
}

/// Subtract signed layout metrics, clamping at the 32-bit reporting bounds.
pub(crate) const fn clamped_metric_difference(left: i32, right: i32) -> i32 {
    left.saturating_sub(right)
}

/// Accumulate signed distances, clamping at the 64-bit working bounds.
pub(crate) const fn clamped_wide_sum(left: i64, right: i64) -> i64 {
    left.saturating_add(right)
}
";

const TERMINAL_REDUCTION: &str = r"
pub(super) fn append_line_end_reduction_site(
    input: ParagraphInput<'_>,
    ordinal: usize,
    boundary: usize,
    sites: &mut Vec<ReductionSite>,
) {
    let ParagraphInput { paragraph, style } = input;
    let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
        return;
    };
    let before = class_of_cluster_with_style(paragraph, style, ordinal);
    let Some(cell) = crate::spec::reduction_cell(style.reduction_table(), before, 0) else {
        return;
    };
    let Some(limit) = cell.limit.filter(|_| cell.stage != 0) else {
        return;
    };
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let current = line_end_space_after(paragraph, style, ordinal);
    let floor = crate::spec::scale_spec_units(segment_units(size.inline()), limit);
    let trailing = ReductionSite {
        boundary,
        weight: segment_units(size.inline()),
        capacity: clamped_metric_difference(current, floor),
        stage: cell.stage,
        discrete: cell.two_valued,
    };
    pair_final_dot(sites, before, trailing);
    push_reduction_site(sites, trailing);
}

pub(super) fn hanging_amount(
    input: ParagraphInput<'_>,
    line_end: usize,
    occupied: i64,
    available: i64,
) -> i64 {
    let ParagraphInput { paragraph, style } = input;
    if style.hanging_punctuation() != HangingPunctuation::Hanging || occupied <= available {
        return 0;
    }
    let Some(ordinal) = line_end.checked_sub(1) else {
        return 0;
    };
    if !matches!(
        class_of_cluster_with_style(paragraph, style, ordinal),
        crate::spec::FULL_STOP | crate::spec::COMMA
    ) {
        return 0;
    }
    clamped_wide_difference(occupied, available)
        .min(i64::from(effective_cluster_body_advance(paragraph, ordinal)).max(0))
}

pub(super) fn push_reduction_site(sites: &mut Vec<ReductionSite>, site: ReductionSite) {
    if site.capacity > 0_i32 && site.stage != 0 {
        sites.push(site);
    }
}
";

const WIDTH_FLOOR: &str = r"
pub(super) fn fast_measure_line(prepared: &PreparedParagraph, input: LineInput<'_>) -> i64 {
    let LineInput {
        paragraph,
        style,
        context: line,
    } = input;
    let start = line.start;
    let end = line.end;
    let Some(last) = (start..end).next_back() else {
        return i64::from(line_head_indent(paragraph, style, line));
    };
    let head_sets_nothing = sets_nothing_at_a_line_head(paragraph, style, start);
    let total = range_sum(&prepared.natural_prefix, start, end);
    let last_natural = range_sum(&prepared.natural_prefix, last, end);
    let mut extent = clamped_wide_difference(total, last_natural);
    if !(is_western_word_space(paragraph, last) || (start == last && head_sets_nothing)) {
        extent = clamped_wide_sum(
            extent,
            i64::from(effective_cluster_body_advance(paragraph, last)),
        );
        extent = clamped_wide_sum(
            extent,
            i64::from(line_end_space_after(paragraph, style, last)),
        );
    }
    if let Some(next) = (start..end).nth(1).filter(|_| head_sets_nothing) {
        let head = range_sum(&prepared.natural_prefix, start, next);
        extent = clamped_wide_difference(extent, head);
    }
    let occupied = clamped_wide_sum(extent, i64::from(line_head_indent(paragraph, style, line)));
    super::ruby::width_with_sentence_space(input, occupied).0
}

pub(super) fn fast_width_after_available_reduction(
    prepared: &PreparedParagraph,
    input: LineInput<'_>,
    measure: LineMeasure,
) -> i64 {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let start = context.start;
    let end = context.end;
    let LineMeasure {
        natural: natural_extent,
        available,
    } = measure;
    let need = clamped_wide_difference(natural_extent, available);
    let Some(last) = (start..end).next_back().filter(|_| need > 0) else {
        return natural_extent;
    };
    let head_capacity = prepared
        .line_head_reduction
        .get(start)
        .copied()
        .unwrap_or(0);
    let internal_capacity = clamped_wide_difference(
        range_sum(&prepared.reduction_prefix, start, last),
        head_capacity,
    );
    let line_end_capacity = prepared.line_end_reduction.get(last).copied().unwrap_or(0);
    let capacity = clamped_wide_sum(internal_capacity.max(0), line_end_capacity);
    let reduced = clamped_wide_difference(natural_extent, need.min(capacity));
    clamped_wide_difference(
        reduced,
        hanging_amount(ParagraphInput { paragraph, style }, end, reduced, available),
    )
}

pub(super) struct WidthStep {
    pub(super) own: i64,
    pub(super) natural: i64,
    pub(super) capacity: i64,
}

impl WidthStep {
    pub(super) fn minimum(self, through: i64) -> Option<i64> {
        through.checked_add(i64::from(i32::MAX).checked_mul(3)?)?;
        let net = self.natural.checked_sub(self.capacity)?;
        (self.own >= 0 && self.capacity >= 0 && net >= 0 && through >= self.natural)
            .then_some(self.own.min(net))
    }
}

pub(super) fn fast_minimum_width(prepared: &PreparedParagraph, start: usize, end: usize) -> i64 {
    let Some(last) = end.checked_sub(1) else {
        return 0;
    };
    if start >= last || prepared.minimum_prefix.get(end).is_none() {
        return 0;
    }
    range_sum(&prepared.minimum_prefix, start, last)
}

pub(super) fn range_sum(prefix: &[i64], start: usize, end: usize) -> i64 {
    let end = prefix.get(end).copied().unwrap_or(i64::MAX);
    let start = prefix.get(start).copied().unwrap_or(0);
    clamped_wide_difference(end, start)
}
";

const WIDTH_PREFIX: &str = r"
impl Composer {
    fn prepare_measurement_indexes(&mut self, paragraph: &Paragraph, style: &Style) {
        let cluster_count = paragraph.text.clusters().len();
        for prefix in [
            &mut self.prepared.natural_prefix,
            &mut self.prepared.minimum_prefix,
            &mut self.prepared.reduction_prefix,
        ] {
            if let Some(count) = cluster_count.checked_add(1) {
                prefix.reserve(count);
            }
            prefix.push(0);
        }
        self.prepared.line_end_reduction.reserve(cluster_count);
        self.prepared.line_head_reduction.reserve(cluster_count);

        for ordinal in 0..cluster_count {
            let natural = i64::from(effective_cluster_advance(paragraph, style, ordinal));
            let previous_natural = self.prepared.natural_prefix.last().copied().unwrap_or(0);
            let through = clamped_wide_sum(previous_natural, natural);
            self.prepared.natural_prefix.push(through);

            let own = if sets_nothing_at_a_line_head(paragraph, style, ordinal) {
                0
            } else {
                i64::from(cluster_own_advance(paragraph, ordinal))
            };

            self.line_scratch.reduction_sites.clear();
            if ordinal < paragraph.text.clusters().windows(2).len() {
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
            if let Some(previous_minimum) = self.prepared.minimum_prefix.last().copied() {
                let step = super::search::WidthStep {
                    own,
                    natural,
                    capacity,
                };
                if let Some(minimum) = step.minimum(through) {
                    self.prepared
                        .minimum_prefix
                        .push(clamped_wide_sum(previous_minimum, minimum));
                } else {
                    self.prepared.minimum_prefix.clear();
                }
            }
            let previous_capacity = self.prepared.reduction_prefix.last().copied().unwrap_or(0);
            self.prepared
                .reduction_prefix
                .push(clamped_wide_sum(previous_capacity, capacity));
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
}
";

const JOINT_REPAIRS: &str = r"
const REPAIR_TRANSITION: usize = 1;

fn settle(
    composer: &mut Composer,
    input: &LinePreparation<'_>,
    state: &mut JointState,
    inputs: &PassInputs<'_>,
) -> Result<CheckedJointPass, ComposeError> {
    loop {
        let mut pass = render(input, state, inputs)?;
        let mut repairs = phonetic_repairs(input, &pass, state, inputs.alignment)?;
        pass.ruby = ruby_plan(input, &pass.body, &state.overrides, inputs.trace)?;
        repairs.extend(ruby_repairs(input, &pass, inputs.alignment)?);
        repairs.extend(materialized_phonetic_repairs(
            input,
            &pass,
            inputs.alignment,
        )?);
        repairs.extend(jidori_repairs(input, &pass, state)?);
        let repairs = join_repairs(repairs)?;
        let Some((first, rest)) = repairs.split_first() else {
            return Ok(CheckedJointPass { pass });
        };
        for repair in core::iter::once(first).chain(rest) {
            composer.charge_transitions(REPAIR_TRANSITION)?;
            add_pressure(state, repair)?;
        }
    }
}
";

const SEARCH_CHARGES: &str = r"
impl Composer {
    fn charge_transitions(&mut self, amount: usize) -> Result<(), ComposeError> {
        self.transitions = crate::limits::charged_search_transitions(
            self.transitions,
            amount,
            self.limits.max_search_transitions(),
        )?;
        Ok(())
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
            reduced_line_width(
                context.with_style(paragraph, style),
                LineMeasure {
                    natural: measured_width,
                    available,
                },
                &mut self.line_scratch.reduction_sites,
            )?
        };
        Ok(CandidateMeasurement {
            natural_width: measured_width,
            reduced_width: reduced_extent,
            available,
        })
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
}
";

const DISPLAY_PENALTY: &str = r"
/// What a break at `offset` costs inside §3.7.4's independent formula line, a formula spanning the paragraph's whole source: nothing before a math symbol (cl-17), [`FORMULA_BEFORE_OPERATOR_CHARGE`] before a math operator (cl-18), and [`FORMULA_BEFORE_OTHER_CHARGE`] before anything else.
///
/// What stands after the break is the cluster that begins at `offset`, and it is a math symbol or a math operator by the test that sets a cluster of a formula one em wide and spaces it as one: its source text is a single scalar value Appendix A lists in the class, looked up as classification looks a key up.
/// A cluster of more than one scalar value is neither, whatever its first scalar is (docs/decisions/line-break-cost.md).
pub(super) fn formula_break_penalty(paragraph: &Paragraph, offset: usize) -> u64 {
    let boundary = cluster_index_at_or_after(paragraph, offset);
    let is_independent_formula = boundary.checked_sub(1).is_some_and(|ordinal| {
        paragraph
            .find_construct_containing(ordinal, |construct| {
                matches!(
                    construct.structure(),
                    ConstructKind::Formula(range)
                        if range.start == 0
                            && range.end == paragraph.text.source().len()
                            && range.start < offset
                            && offset < range.end
                )
            })
            .is_some()
    });
    if !is_independent_formula {
        return 0;
    }
    let after = paragraph
        .text
        .clusters()
        .get(boundary)
        .and_then(|cluster| single_cluster_character(paragraph, cluster));
    if after.is_some_and(is_math_symbol) {
        0
    } else if after.is_some_and(is_math_operator) {
        FORMULA_BEFORE_OPERATOR_CHARGE
    } else {
        FORMULA_BEFORE_OTHER_CHARGE
    }
}

pub(super) fn single_cluster_character(
    paragraph: &Paragraph,
    cluster: &crate::Cluster,
) -> Option<char> {
    let mut characters = paragraph.text.source().get(cluster.range())?.chars();
    let character = characters.next()?;
    characters.next().is_none().then_some(character)
}
";

const LINE_PRICES: &str = r"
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
";

const PRODUCT_COST: &str = r"
impl Em720 {
    pub(crate) const PER_EM: u16 = 720_u16;
}

/// `first × second`, or `ceiling` where the product is greater.
pub(crate) fn multiply_up_to(first: u64, second: u64, ceiling: u64) -> u64 {
    first.saturating_mul(second).min(ceiling)
}

/// `amount` taken `count` times, or `ceiling` where the product is greater.
///
/// A count too large for 64 bits is already past any ceiling a `u64` can state, so it gives the ceiling.
pub(crate) fn repeat_up_to(count: usize, amount: u64, ceiling: u64) -> u64 {
    match u64::try_from(count) {
        Ok(count) => multiply_up_to(count, amount, ceiling),
        Err(_) if amount == 0 => 0,
        Err(_) => ceiling,
    }
}
";

const EDGE_CHARGES: &str = r"
impl Composer {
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
        let delta = clamped_wide_difference(measurement.available, measurement.reduced_width);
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
}
";

const ADD_COST: &str = r"
/// `first + second`, or `ceiling` where the sum is greater.
///
/// Over non-negative operands the result is the exact sum clamped once, so a chain of these reaches `min(total, ceiling)` whatever order it adds in.
pub(crate) fn add_up_to(first: u64, second: u64, ceiling: u64) -> u64 {
    first.saturating_add(second).min(ceiling)
}
";

const PREFIX_COST: &str = r"
pub(super) const UNREACHED: SearchCost = SearchCost {
    overrun: u64::MAX,
    rest: u64::MAX,
};

pub(super) const NOTHING: SearchCost = SearchCost {
    overrun: 0,
    rest: 0,
};

pub(super) fn component_sum(first: u64, second: u64) -> u64 {
    add_up_to(first, second, COST_CEILING)
}

pub(super) fn cost_sum(first: SearchCost, second: SearchCost) -> SearchCost {
    SearchCost {
        overrun: component_sum(first.overrun, second.overrun),
        rest: component_sum(first.rest, second.rest),
    }
}
";

const LINE_SEARCH: &str = r"
impl Composer {
    pub fn compose(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
    ) -> Result<Layout, ComposeError> {
        let mut trace = Trace::off();
        self.compose_inner(paragraph, style, &mut trace)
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
            let clusters = line
                .context
                .end
                .checked_sub(line.context.start)
                .ok_or_else(missing_origin)?;
            let work = clusters
                .checked_add(pass.input.paragraph.constructs.len())
                .ok_or_else(|| {
                    ComposeError::new(
                        CompositionResource::SearchTransitions,
                        self.limits.max_search_transitions(),
                        usize::MAX,
                    )
                })?;
            self.charge_transitions(work)?;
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
                line_count: line
                    .context
                    .index
                    .checked_add(1)
                    .ok_or_else(missing_origin)?,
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
}
";

const TERMS: &str = "def follow (prev : Nat → Option Nat) : Nat → Nat → Option (List Nat)
  | 0, _ => none
  | fuel + 1, cursor =>
    match prev cursor with
    | none => none
    | some parent =>
      if cursor = 0 then some [0]
      else if parent < cursor then (follow prev fuel parent).map (cursor :: ·)
      else none

def backtrack (prev : Nat → Option Nat) : Nat → Option (List Nat)
  | 0 => none
  | last + 1 => (follow prev (last + 1) last).map List.reverse

def precedes (a b : Nat × Nat × Nat) : Bool :=
  decide (a.1 COMPARE b.1 ∨ (a.1 = b.1 ∧
    (a.2.1 COMPARE b.2.1 ∨ (a.2.1 = b.2.1 ∧ a.2.2 COMPARE b.2.2))))

def best (head : Nat × Nat × Nat) (tail : List (Nat × Nat × Nat)) : Nat × Nat × Nat :=
  tail.foldl (fun old c => if precedes c old then c else old) head

def stop (width available best : Nat) : Bool :=
  decide (width > available ∧ min (width - available) (2 ^ 62 - 1) > best)

structure WidthStep where
  own : Nat
  natural : Nat
  capacity : Nat
  omitted : Bool

structure LineEnd where
  body : Nat
  gap : Nat
  limit : Nat
  extra : Nat
  hangs : Bool

def stepMinimum (x : WidthStep) : Nat :=
  if x.omitted then 0 else min x.own (x.natural - x.capacity)

def visibleSteps : List WidthStep → List WidthStep
  | [] => []
  | x :: xs => if x.omitted then xs else x :: xs

def priceRange (prior xs : List WidthStep) (price : WidthStep → Nat) : Nat :=
  min ((prior ++ xs).map price).sum 9223372036854775807 -
    min (prior.map price).sum 9223372036854775807

def interiorPrice (prior xs : List WidthStep) (price : WidthStep → Nat) : Nat :=
  let total := priceRange prior xs price
  match xs with
  | [] => 0
  | x :: _ => if x.omitted then total - price x else total

def indexedMinimum (prior earlier shared rest : List WidthStep) : Nat :=
  let allSteps := prior ++ (earlier ++ shared) ++ rest
  if allSteps.all (fun x => decide (x.capacity ≤ x.natural)) = true ∧
      (allSteps.map WidthStep.natural).sum + 3 * 2147483647 ≤ 9223372036854775807 then
    priceRange (prior ++ earlier) shared stepMinimum
  else 0

def measuredWidth (prior xs : List WidthStep) (last : LineEnd) (available : Nat) : Nat :=
  let occupied := interiorPrice prior xs WidthStep.natural + last.body + last.gap + last.extra
  let capacity := interiorPrice prior xs WidthStep.capacity + (last.gap - last.limit)
  let reduced := occupied - min (occupied - available) capacity
  if last.hangs then reduced - min (reduced - available) last.body else reduced

def replace (natural bought minimum last : Nat) : Bool :=
  decide (bought = natural ∧ last ≥ minimum)";

const ORDER: &str = r"
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[non_exhaustive]
pub struct SearchCost {
    /// How far the lines run past the measure, added up, in the paragraph's own length unit.
    pub overrun: u64,
    /// Everything else the lines are charged: how far each falls short of the measure, squared and weighted, and the charges for a discretionary break, a divided warichu (割注), a divided formula and a widow, in units of 1/518,400 of a squared em.
    pub rest: u64,
}
";

const OVERRUN: &str = r"
pub(super) const COST_CEILING: u64 = 4_611_686_018_427_387_903;
pub(super) fn line_overrun(delta: i64) -> u64 {
    match u64::try_from(delta) {
        Ok(_) => 0,
        Err(_) => delta.unsigned_abs().min(COST_CEILING),
    }
}
";

const DIFFERENCE: &str = r"
/// Subtract signed distances, clamping at the 64-bit working bounds.
pub(crate) const fn clamped_wide_difference(left: i64, right: i64) -> i64 {
    left.saturating_sub(right)
}
";

const CANDIDATES: &str = r"
pub(super) fn search_candidate_precedes(cost: SearchCost, start: usize, current: Node) -> bool {
    (cost, start) COMPARE (current.cost, current.previous)
}

pub(super) fn search_lower_bound_exceeds(
    minimum_width: i64,
    available: i64,
    best_cost: SearchCost,
) -> bool {
    minimum_width > available
        && line_overrun(clamped_wide_difference(available, minimum_width)) > best_cost.overrun
}
";

const WIDOW: &str = r"
const fn missing_origin() -> ComposeError {
    ComposeError::invariant(InvariantId::SearchOriginMissing)
}

impl Composer {
    pub(super) fn reset_for_call(&mut self) {
        self.transitions = 0;
        self.unplaced = None;
        self.unplaced_table = None;
        self.candidates.clear();
        self.nodes.clear();
        self.natural_nodes.clear();
        self.chosen.clear();
        self.line_advances.clear();
        self.line_adjustments.clear();
        self.line_scratch.clear();
        self.prepared.clear();
    }

    fn buy_off_a_widow(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        trace: &mut Trace,
    ) -> Result<(), ComposeError> {
        let Widow::MinimumClusters(minimum) = paragraph.widow else {
            return Ok(());
        };
        let natural_clusters = self.last_line_clusters()?;
        if natural_clusters >= usize::from(minimum) {
            return Ok(());
        }
        let natural = core::mem::take(&mut self.chosen);
        core::mem::swap(&mut self.nodes, &mut self.natural_nodes);
        self.search(ParagraphInput { paragraph, style }, trace, paragraph.widow)?;
        self.backtrack()?;
        let bought_clusters = self.last_line_clusters()?;
        let bought = self.chosen.len() == natural.len() && bought_clusters >= usize::from(minimum);
        if trace.wants(Categories::WIDOW) {
            trace.push(
                Site::paragraph(
                    0..paragraph.text.clusters().len(),
                    0..paragraph.text.source().len(),
                ),
                Fact::WidowPass {
                    minimum: usize::from(minimum),
                    natural_clusters,
                    natural_lines: natural.windows(2).len(),
                    bought_clusters,
                    bought_lines: self.chosen.windows(2).len(),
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

    fn last_line_clusters(&self) -> Result<usize, ComposeError> {
        let [.., start, end] = self.chosen.as_slice() else {
            return Err(missing_origin());
        };
        let ordinals = &self.prepared.candidate_ordinals;
        let first = *ordinals.get(*start).ok_or_else(missing_origin)?;
        let last = *ordinals.get(*end).ok_or_else(missing_origin)?;
        last.checked_sub(first).ok_or_else(missing_origin)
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

    fn backtrack(&mut self) -> Result<(), ComposeError> {
        self.chosen.clear();
        let Some(mut cursor) = self.nodes.len().checked_sub(1) else {
            return Err(ComposeError::invariant(InvariantId::SearchOriginMissing));
        };
        for _ in &self.nodes {
            let Some(node) = self.nodes.get(cursor) else {
                break;
            };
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
}
";

/// Check the entry point, page plan validation and the search for reachable continuations.
pub(super) fn check_page_search(tree: &Tree) -> Result<(), Error> {
    tree.module_link(COMPOSER, "pagination")?;
    tree.primitives(required(tree, PAGINATION)?, GRAPH)?;
    page_terms(tree)
}

/// Project the comparison branches from the reachable page search.
fn page_terms(tree: &Tree) -> Result<(), Error> {
    let rust = required(tree, PAGINATION)?;
    for (key, overrun) in [
        (
            "if capped.overrun { 0 } else { path.cost.overrun }",
            "if capOver then 0 else a.1",
        ),
        (
            "if capped.overrun { path.cost.overrun } else { 0 }",
            "if capOver then a.1 else 0",
        ),
    ] {
        let grammar = PAGE_STEPS.replace("OVERRUN_KEY", key);
        for (test, relation) in [("==", "="), ("<=", "≤")] {
            let pattern = grammar.replace("SOURCE_TEST", test);
            for (order, before) in [
                (
                    "self.picture_columns().cmp(other.picture_columns())",
                    "a < b",
                ),
                (
                    "other.picture_columns().cmp(self.picture_columns())",
                    "b < a",
                ),
            ] {
                if tree
                    .primitives(rust, &pattern.replace("PICTURE_ORDER", order))
                    .is_ok()
                {
                    let projected = PAGE_TERMS
                        .replace("OVERRUN_KEY", overrun)
                        .replace("SOURCE_TEST", relation)
                        .replace("PICTURE_BEFORE", before);
                    return definitions(tree, MODEL, "Search", &projected);
                }
            }
        }
    }
    Err(Error::Unsupported("joint page and line search"))
}

const PAGE_TERMS: &str = "def pageLE (a b : Nat × Nat × Nat × Nat) : Bool :=
  decide (a.1 < b.1 ∨ (a.1 = b.1 ∧
    (a.2.1 < b.2.1 ∨ (a.2.1 = b.2.1 ∧
      (a.2.2.1 < b.2.2.1 ∨ (a.2.2.1 = b.2.2.1 ∧ a.2.2.2 ≤ b.2.2.2))))))

def masked (capOver capRest : Bool) (a : Nat × Nat × Nat × Nat) : Nat × Nat × Nat × Nat :=
  (OVERRUN_KEY, if capRest then 0 else a.2.1, a.2.2)

def appendScore (cap x y z : Nat) (a : Nat × Nat × Nat × Nat) : Nat × Nat × Nat × Nat :=
  (min cap (a.1 + x), min cap (a.2.1 + y), a.2.2.1 + z, a.2.2.2)

def choosePrefix (c d : Bool) (head : Nat × Nat × Nat × Nat)
    (tail : List (Nat × Nat × Nat × Nat)) : Nat × Nat × Nat × Nat :=
  tail.foldl (fun old a => if pageLE (masked c d a) (masked c d old) then a else old) head

def keepPrefixes (head : Nat × Nat × Nat × Nat)
    (tail : List (Nat × Nat × Nat × Nat)) : List (Nat × Nat × Nat × Nat) :=
  [choosePrefix false false head tail, choosePrefix false true head tail,
   choosePrefix true false head tail, choosePrefix true true head tail]

def laterTable (a b : Nat × Nat × Nat) : Nat × Nat × Nat :=
  if a.1 < b.1 ∨ (a.1 = b.1 ∧ (a.2.1 < b.2.1 ∨ (a.2.1 = b.2.1 ∧ a.2.2 ≤ b.2.2))) then b else a

def failedTable (start : Nat) (failure : Option (Nat × Nat × Nat)) : Option Nat :=
  failure.bind fun entry => if entry.1 SOURCE_TEST start then some entry.2.2 else none

def blockedAt (seen : Nat) (positions : List (Nat × Nat)) : Nat :=
  positions.foldl (fun furthest entry => max furthest entry.1) seen

def endsParagraph (keep empty : Bool) (start last : Nat) : Bool :=
  decide (start = last) || (empty && !keep)

def outstanding (seen : Nat) (limits : List Nat) : List Nat :=
  limits.filter fun deadline => decide (seen < deadline)

def splitCost (moved carried : Bool) (head total first last : Nat) : Nat :=
  let start := if head ≠ 0 ∧ head < first then 1 else 0
  let charged := if moved then start else if carried then start else 0
  let waiting := if head > 0 ∧ (moved ∨ carried) then [head + last] else []
  charged + (waiting.filter (fun n => decide (n > total))).length

def queued (cap x y z finish : Nat) (a : Nat × Nat × Nat × Nat) : Nat × Nat × Nat × Nat :=
  let score := appendScore cap x y z a
  (score.1, score.2.1, score.2.2.1, finish)

def earlierPictures : List Nat → List Nat → Bool
  | [], [] => false
  | [], _ :: _ => true
  | _ :: _, [] => false
  | a :: xs, b :: ys => if a = b then earlierPictures xs ys else decide (PICTURE_BEFORE)

def pictureIndex (width page column : Nat) : Nat :=
  (page - 1) * width + column";

const GRAPH: &str = r"
type Layer = BTreeMap<State, Vec<Path>>;
type Graph = BTreeMap<(usize, usize), Layer>;

struct Work<'a> {
    index: usize,
    candidates: Vec<super::Candidate>,
    failed_table: Option<(usize, usize, usize)>,
    prepared: super::PreparedParagraph,
    paragraph: Paragraph,
    style: &'a Style,
    plan: &'a PagePlan,
    widow: Widow,
}
";

const PAGE_STEPS: &str = r"
impl Step {
    fn move_objects_to(&mut self, page: &mut PageLayout) {
        for (index, item) in self.tables.drain(..) {
            page.tables.push(Registered { index, item });
        }
        for (index, position, rule) in self.pictures.drain(..) {
            let item = RelativeIllustration { position, rule };
            page.relative.push(Registered { index, item });
        }
    }

    fn short_widow(&self, paragraph: &Paragraph) -> bool {
        self.line.is_last
            && widow_penalty(
                paragraph.widow,
                paragraph,
                self.line.source_start,
                self.line.candidate.offset,
            ) > 0
    }

    const fn key(&self) -> (usize, usize, Reverse<usize>) {
        (
            self.paragraph_index,
            self.line.candidate.offset,
            Reverse(self.at.ordinal),
        )
    }
}

#[derive(Clone, Copy, Default)]
struct Ceilings {
    overrun: bool,
    rest: bool,
}

impl Advance {
    fn track_columns(&mut self, plan: &PagePlan, unobstructed: bool) -> Result<(), ComposeError> {
        let after = PagePlan::reserved(self.state.at, &self.state.active);
        let free = unobstructed
            && self.step.released.is_empty()
            && self.state.active.is_empty()
            && self.step.tables.is_empty()
            && self.step.pictures.is_empty()
            && self.step.notes.is_empty()
            && self.state.remaining.is_none()
            && self.state.booked.is_none();
        self.state
            .spans
            .record(
                (plan, self.step.paragraph_index),
                (self.step.at, after),
                free,
            )
            .ok_or_else(invalid)
    }

    fn record_line(&mut self, work: &Work<'_>, movable: bool) -> Option<()> {
        let start = (work.index, self.step.line.source_start);
        if movable
            && self.step.notes.is_empty()
            && self.step.released.is_empty()
            && self.state.active.is_empty()
            && work.plan.may_displace(start)
        {
            self.state.trail.push(Trail {
                slot: self.step.at.used,
                paragraph: work.index,
                line: self.state.lines.checked_sub(1)?,
            });
        } else {
            self.state.trail.clear();
        }
        Some(())
    }

    fn split_cost(&mut self, plan: &PagePlan, first: Trail) -> Option<()> {
        if first.line == 0 {
            return Some(());
        }
        let until = first.line.checked_add(usize::from(plan.widow()))?;
        let mut cost = plan.orphan_cost(first.line);
        if first.paragraph == self.step.paragraph_index && !self.step.line.is_last {
            if until > self.state.lines {
                self.state.pending.push(until);
            }
        } else {
            let short = self
                .state
                .trail
                .iter()
                .filter(|row| row.paragraph == first.paragraph && row.slot >= first.slot)
                .count()
                < usize::from(plan.widow());
            cost = cost.checked_add(PagePlan::widow_cost(usize::from(short))?)?;
        }
        self.space = self.space.checked_add(cost)?;
        Some(())
    }

    fn enter_booked(&mut self, plan: &PagePlan) -> Option<()> {
        if let Some(slot) = self.state.booked.take() {
            let used = PagePlan::reserved(self.state.at, &self.state.active);
            let spare = plan.break_cost(used, 0, self.state.remaining)?;
            self.space = self.space.checked_add(spare)?;
            self.state.at = slot;
            self.state.remaining = None;
            self.state.active.clear();
            self.state.trail.clear();
            self.state.table_split = true;
            self.state.keep = false;
        }
        Some(())
    }

    fn picture(&mut self, work: &Work<'_>, id: usize, picture: Illustration) -> Option<()> {
        let plan = work.plan;
        self.enter_booked(plan)?;
        let used = PagePlan::reserved(self.state.at, &self.state.active);
        let (bottom, room) = plan.relative_room(used, self.state.remaining);
        let placement = plan.relative_choice(picture, room)?;
        let mode = work.paragraph.writing_mode;
        let mut position = placement;
        let first = if placement == IllustrationPosition::ColumnFoot {
            self.state
                .trail
                .iter()
                .rev()
                .copied()
                .find(|row| plan.relative_space(bottom, row.slot) >= picture.size().block())
                .and_then(|row| {
                    let (floor, after) = self.state.spans.suffix(plan, used, row.slot)?;
                    Some((row, floor, after))
                })
        } else {
            None
        };
        let at = if let Some((row, floor, after)) = first {
            self.split_cost(plan, row)?;
            self.shift = Some((row.slot, floor));
            self.state.at = after;
            self.state.remaining = None;
            PageSlot {
                used: row.slot,
                ..used
            }
        } else if placement == IllustrationPosition::AfterReference {
            used
        } else {
            position = IllustrationPosition::NextColumn;
            self.state.spans.next_fit(used, |at| {
                plan.relative_room(at, None).1 >= picture.size().block()
            })?
        };
        let limit = if position == IllustrationPosition::NextColumn {
            plan.relative_room(at, None).0
        } else {
            bottom
        };
        let (point, after) = plan.place_relative(mode, at, (picture, position, limit))?;
        self.step.pictures.push((id, point, position));
        self.state.trail.clear();
        match position {
            IllustrationPosition::AfterReference => {
                self.state.at = after;
                self.state.active.clear();
                self.state.keep &= plan.has_room(after);
            },
            IllustrationPosition::NextColumn => self.state.booked = Some(after),
            IllustrationPosition::ColumnFoot => {},
        }
        Some(())
    }
}

impl Path {
    fn picture_columns(&self) -> impl Iterator<Item = (usize, i32)> + '_ {
        self.steps.iter().flat_map(|step| {
            step.pictures
                .iter()
                .map(|(_, at, _)| (at.page(), at.column()))
        })
    }

    fn compare(&self, other: &Self, capped: Ceilings) -> Ordering {
        let key = |path: &Self| {
            (
                OVERRUN_KEY,
                if capped.rest { 0 } else { path.cost.rest },
                path.space,
            )
        };
        key(self)
            .cmp(&key(other))
            .then_with(|| {
                self.steps
                    .iter()
                    .map(Step::key)
                    .cmp(other.steps.iter().map(Step::key))
            })
            .then_with(|| PICTURE_ORDER)
    }

    fn extend(&self, edge: &Advance) -> Option<Self> {
        let mut steps = self.steps.clone();
        if let Some(fold) = edge.fold {
            let end =
                steps.partition_point(|step| step.paragraph_index < edge.step.paragraph_index);
            for (index, step) in steps
                .get_mut(end.checked_sub(fold.count)?..end)?
                .iter_mut()
                .enumerate()
            {
                step.at = fold.line(index)?;
            }
        }
        steps.push(edge.step.clone());
        if let Some((first, floor)) = edge.shift {
            let source = edge.step.at.ordinal;
            for step in steps
                .iter_mut()
                .rev()
                .take_while(|s| s.at.ordinal == source && s.at.used >= first)
            {
                step.at = step.at.shifted(first, floor)?;
            }
        }
        Some(Self {
            cost: cost_sum(self.cost, edge.cost),
            space: self.space.checked_add(edge.space)?,
            steps,
        })
    }

    fn keep(paths: &mut Vec<Self>, candidate: Self) {
        paths.push(candidate);
        if paths.len() == 1 {
            return;
        }
        let mut winners = Vec::new();
        for overrun in [false, true] {
            for rest in [false, true] {
                let capped = Ceilings { overrun, rest };
                if let Some((id, _)) = paths
                    .iter()
                    .enumerate()
                    .min_by(|(_, left), (_, right)| left.compare(right, capped))
                {
                    winners.push(id);
                }
            }
        }
        *paths = core::mem::take(paths)
            .into_iter()
            .enumerate()
            .filter_map(|(id, path)| winners.contains(&id).then_some(path))
            .collect();
    }
}

impl State {
    fn next_column(&self) -> Option<PageSlot> {
        let next = self.at.next()?;
        Some(
            self.booked
                .filter(|slot| slot.ordinal == next.ordinal)
                .unwrap_or(next),
        )
    }

    fn remaining_at(&self, slot: PageSlot) -> Option<BlockExtent> {
        self.remaining.filter(|_| slot.ordinal == self.at.ordinal)
    }

    fn next_paragraph(self) -> Self {
        Self {
            lines: 0,
            endnote: None,
            pending: Vec::new(),
            table_split: false,
            ..self
        }
    }

    const fn carried(&self) -> bool {
        self.table_split || (self.at.used == 0_i32 && self.remaining.is_some())
    }

    fn advance(
        &self,
        work: &Work<'_>,
        strip: LineSpace,
        priced: (CandidateLine, SearchCost),
    ) -> Option<Advance> {
        let plan = work.plan;
        let (line, cost) = priced;
        let step = Step {
            paragraph_index: work.index,
            line,
            at: strip.at,
            measure: strip.measure,
            inset: strip.inset,
            released: strip.released,
            heading: None,
            notes: Vec::new(),
            side_offsets: Vec::new(),
            tables: Vec::new(),
            pictures: Vec::new(),
        };
        let mut pending = self.pending.clone();
        let mut space = 0;
        let moved = step.at.ordinal != self.at.ordinal;
        if moved && (self.at.used > 0_i32 || self.remaining.is_some()) {
            space = plan.break_cost(
                PagePlan::reserved(self.at, &self.active),
                self.lines,
                self.remaining,
            )?;
        } else if self.carried() {
            space = plan.orphan_cost(self.lines);
        }
        if let Some(booked) = self.booked.filter(|slot| step.at.ordinal > slot.ordinal) {
            space = space.checked_add(plan.break_cost(booked, 0, None)?)?;
        }
        if self.lines > 0 && (moved || self.carried()) {
            pending.push(self.lines.checked_add(usize::from(plan.widow()))?);
        }
        let lines = self.lines.checked_add(1)?;
        pending.retain(|n| *n > lines);
        if step.line.is_last {
            space = space.checked_add(PagePlan::widow_cost(pending.len())?)?;
        }
        Some(Advance {
            closed: Vec::new(),
            state: Self {
                at: strip.after,
                keep: strip.active.iter().any(|band| band.is_heading()),
                active: strip.active,
                endnote: None,
                heading: Vec::new(),
                inline_rows: Vec::new(),
                table_split: false,
                remaining: self.remaining_at(strip.at),
                sides: self.sides,
                booked: self.booked.filter(|slot| slot.ordinal > step.at.ordinal),
                spans: self.spans.clone(),
                trail: if moved {
                    Vec::new()
                } else {
                    self.trail.clone()
                },
                lines,
                pending,
            },
            step,
            shift: None,
            fold: None,
            cost,
            space,
        })
    }
}

impl Work<'_> {
    const fn exchange(&mut self, composer: &mut Composer) {
        core::mem::swap(&mut self.candidates, &mut composer.candidates);
        core::mem::swap(&mut self.prepared, &mut composer.prepared);
    }

    const fn input(&self) -> ParagraphInput<'_> {
        ParagraphInput {
            paragraph: &self.paragraph,
            style: self.style,
        }
    }

    const fn preparation(&self, line: CandidateLine) -> LinePreparation<'_> {
        LinePreparation {
            paragraph: &self.paragraph,
            style: self.style,
            context: line.context,
            is_last: line.is_last,
        }
    }
}

const fn invalid() -> ComposeError {
    ComposeError::invariant(InvariantId::SearchOriginMissing)
}

impl Composer {
    #[must_use]
    pub const fn unplaced_paragraph(&self) -> Option<usize> {
        self.unplaced
    }

    #[must_use]
    pub const fn unplaced_table(&self) -> Option<usize> {
        self.unplaced_table
    }

    pub fn compose_pages(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        plan: &PagePlan,
    ) -> Result<PageLayout, PageError> {
        self.compose_page_sequence(&[(paragraph, style)], plan)?
            .pop()
            .ok_or(PageError::NoPlacement)
    }

    pub fn compose_page_sequence(
        &mut self,
        paragraphs: &[(&Paragraph, &Style)],
        plan: &PagePlan,
    ) -> Result<Vec<PageLayout>, PageError> {
        self.reset_for_call();
        let unpaired = self.validate_page_plan(paragraphs, plan)?;
        let mut work = Vec::new();
        for (index, &(paragraph, style)) in paragraphs.iter().enumerate() {
            self.check_static_limits(paragraph)?;
            super::super::ruby::validate_ruby_sources(paragraph)?;
            self.prepare_candidates(paragraph);
            self.prepare_indexes(paragraph, style);
            let mut block = Work {
                index,
                paragraph: Paragraph {
                    on_grid: true,
                    ..paragraph.clone()
                },
                style,
                plan,
                widow: Widow::Allow,
                candidates: Vec::new(),
                failed_table: None,
                prepared: super::PreparedParagraph::new(),
            };
            if block.paragraph.text.clusters().is_empty() {
                block.paragraph.widow = Widow::Allow;
            }
            block.exchange(self);
            work.push(block);
        }
        let mut path = self.page_search(&mut work, unpaired)?;
        let mut retry = false;
        for step in &path.steps {
            let block = work.get_mut(step.paragraph_index).ok_or_else(invalid)?;
            if step.short_widow(&block.paragraph) {
                block.widow = block.paragraph.widow;
                retry = true;
            }
        }
        if retry {
            let bought = self.page_search(&mut work, unpaired)?;
            if bought.steps.len() == path.steps.len()
                && bought.steps.iter().zip(&path.steps).all(|(after, before)| {
                    after.paragraph_index == before.paragraph_index
                        && work
                            .get(after.paragraph_index)
                            .is_some_and(|p| !after.short_widow(&p.paragraph))
                })
            {
                path = bought;
            }
        }
        let notes = path
            .steps
            .iter()
            .flat_map(|step| step.notes.iter().copied())
            .collect::<Vec<_>>();
        let offsets = path
            .steps
            .iter()
            .flat_map(|s| s.side_offsets.iter().copied())
            .collect::<Vec<_>>();
        let mut steps = path.steps.into_iter().peekable();
        let mut laid = Vec::new();
        for block in &mut work {
            block.exchange(self);
            let index = block.index;
            let rows = core::iter::from_fn(|| steps.next_if(|step| step.paragraph_index == index));
            laid.push(self.place_page(block, rows)?);
        }
        if steps.next().is_some() {
            return Err(PageError::NoPlacement);
        }
        plan.close_columns(&mut laid)
            .ok_or(PageError::NoPlacement)?;
        plan.place_notes(&notes, &offsets, &mut laid)
            .ok_or(PageError::NoPlacement)?;
        Ok(laid)
    }

    fn validate_page_plan(
        &mut self,
        paragraphs: &[(&Paragraph, &Style)],
        plan: &PagePlan,
    ) -> Result<Option<usize>, PageError> {
        let body = |i: usize| {
            paragraphs
                .get(i)
                .filter(|_| plan.inline_heading(i).is_none() && plan.endnote(i).is_none())
        };
        let source = |i| body(i).map(|(p, _)| (&p.text, p.writing_mode));
        plan.check_notes(source)?;
        plan.check_tables(source).map_err(|(id, error)| {
            self.unplaced_table = Some(id);
            error
        })?;
        if !plan.valid_anchors(|i| body(i).map(|(p, _)| &p.text))
            || !plan.relative_anchors(|i| body(i).map(|(p, _)| &p.text))
        {
            return Err(PageError::InvalidIllustrationAnchor);
        }
        let unpaired = plan.unpaired(|i| {
            paragraphs
                .get(i)
                .and_then(|(p, _)| (!p.text.clusters().is_empty()).then_some(p.writing_mode))
        });
        if let Some(index) = unpaired.filter(|&i| i >= paragraphs.len()) {
            self.unplaced = Some(index);
            return Err(PageError::NoPlacement);
        }
        if !plan.valid_headings(|i| {
            paragraphs
                .get(i)
                .is_some_and(|(p, _)| !p.text.clusters().is_empty())
        }) {
            return Err(PageError::NoPlacement);
        }
        Ok(unpaired)
    }

    fn page_search(
        &mut self,
        work: &mut [Work<'_>],
        unpaired: Option<usize>,
    ) -> Result<Path, PageError> {
        for block in work.iter_mut() {
            block.failed_table = None;
        }
        let mut graph = Graph::new();
        let mut queue = BTreeSet::from([(
            SearchCost::default(),
            0_u128,
            (0_usize, 0_usize),
            State::default(),
        )]);
        graph
            .entry((0, 0))
            .or_default()
            .entry(State::default())
            .or_default()
            .push(Path::default());
        while let Some((cost, space, address, state)) = queue.pop_first() {
            let layer = graph.get(&address).ok_or_else(invalid)?;
            let (index, start) = address;
            if index == work.len() {
                return self.complete_path(layer, work);
            }
            let Some(path) = layer
                .get(&state)
                .filter(|_| unpaired != Some(index))
                .and_then(|paths| paths.iter().find(|p| p.cost == cost && p.space == space))
                .cloned()
            else {
                continue;
            };
            let block = work.get_mut(index).ok_or_else(invalid)?;
            let last = block.candidates.len().checked_sub(1).ok_or_else(invalid)?;
            if block
                .plan
                .ends_paragraph(start, last, block.paragraph.text.clusters().is_empty())
            {
                let next = (index.checked_add(1).ok_or_else(invalid)?, 0);
                let dest = state.next_paragraph();
                let paths = graph
                    .entry(next)
                    .or_default()
                    .entry(dest.clone())
                    .or_default();
                Path::keep(paths, path);
                queue.extend([(cost, space, next, dest)]);
                continue;
            }
            block.exchange(self);
            for end in start.checked_add(1).ok_or_else(invalid)?..=last {
                self.charge_transitions(1)?;
                let line = self.candidate_line(CandidateEdge { start, end }, state.lines)?;
                if self
                    .prepared
                    .legal_candidates
                    .get(end)
                    .copied()
                    .ok_or_else(invalid)?
                {
                    for mut edge in self.page_placements(block, &state, line)? {
                        if block.plan.has_sidenotes() {
                            self.side_notes(block, &mut edge)?;
                        }
                        let targets = graph.entry((index, end)).or_default();
                        let dest = targets.entry(edge.state.clone()).or_default();
                        let candidate = path.extend(&edge).ok_or(PageError::NoPlacement)?;
                        let score = (candidate.cost, candidate.space);
                        Path::keep(dest, candidate);
                        if dest.iter().any(|item| (item.cost, item.space) == score) {
                            queue.extend([(score.0, score.1, (index, end), edge.state)]);
                        }
                    }
                }
                if line.candidate.mandatory {
                    break;
                }
            }
            block.exchange(self);
        }
        Err(self.page_failure(&graph, work))
    }

    fn page_failure(&mut self, graph: &Graph, work: &[Work<'_>]) -> PageError {
        let last = graph.last_key_value();
        self.unplaced = last.map(|(&(index, _), _)| index);
        self.unplaced_table = last.and_then(|(&(block, start), _)| {
            let item = work.get(block)?;
            let offset = item.candidates.get(start)?.offset;
            Self::failed_table(item.failed_table, offset)
        });
        if self.unplaced_table.is_some() {
            PageError::TableDoesNotFit
        } else {
            PageError::NoPlacement
        }
    }

    fn failed_table(failure: Option<(usize, usize, usize)>, start: usize) -> Option<usize> {
        let (origin, _, id) = failure?;
        (origin SOURCE_TEST start).then_some(id)
    }

    fn page_depth(
        &mut self,
        work: &Work<'_>,
        line: CandidateLine,
    ) -> Result<BlockExtent, ComposeError> {
        if work.paragraph.constructs.is_empty() {
            return Ok(line_block_extent(
                &work.paragraph,
                line.context.start,
                line.context.end,
            ));
        }
        let (_, _, depth) = self.place_line(
            &work.preparation(line),
            WideOffset::zero(),
            &mut Trace::off(),
        )?;
        Ok(depth.reserved)
    }

    fn page_placements(
        &mut self,
        work: &mut Work<'_>,
        state: &State,
        line: CandidateLine,
    ) -> Result<Vec<Advance>, PageError> {
        if let Some(note) = work.plan.endnote(work.index) {
            return self.endnote_candidates(work, state, (line, note));
        }
        if let Some(heading) = work.plan.inline_heading(work.index) {
            return self.inline_candidates(work, state, (line, heading));
        }
        if let Some(heading) = work.plan.spanning(work.index) {
            return self.spanning_candidates(work, state, (line, heading));
        }
        if let Some(heading) = work.plan.heading(work.index) {
            return self.heading_candidates(work, state, (line, heading));
        }
        let mut out = Vec::new();
        let at = state.at;
        let next = if (at.used == 0_i32 && state.remaining.is_none()) || state.keep {
            None
        } else {
            state.next_column()
        };
        let beyond = state
            .booked
            .filter(|slot| slot.ordinal.checked_sub(at.ordinal) == Some(1))
            .filter(|_| !state.keep || state.active.is_empty())
            .and_then(PageSlot::next);
        for start in [Some(at), next, beyond].into_iter().flatten() {
            let start = state.spans.start(start);
            self.charge_line(work, line)?;
            let Some((_, initial)) = work.plan.fit(start, work.paragraph.text.size().block())
            else {
                continue;
            };
            work.paragraph.line_extent = initial;
            let depth = self.page_depth(work, line)?;
            let active = if start.ordinal == at.ordinal {
                state.active.as_slice()
            } else {
                &[]
            };
            let range = (work.index, line.source_start)..(work.index, line.candidate.offset);
            let Some(strip) = work.plan.line_space(start, (range, depth), active) else {
                continue;
            };
            if state.keep && !active.is_empty() && strip.at != start {
                continue;
            }
            let occupied = PagePlan::reserved(strip.after, &strip.active);
            if !work
                .plan
                .above_notes(occupied, state.remaining_at(start), false)
            {
                continue;
            }
            let mut edge = self.price_slot(work, state, (line, strip))?;
            if !work.plan.has_sidenotes() {
                self.attach_notes(work, occupied, &mut edge)?;
            }
            if edge.state.booked.is_some() && edge.state.at.ordinal != start.ordinal {
                continue;
            }
            self.attach_pictures(work, &mut edge, !state.keep && active.is_empty())?;
            if self.attach_tables(work, &mut edge)? {
                edge.track_columns(work.plan, active.is_empty())?;
                out.push(edge);
            }
        }
        Ok(out)
    }

    fn attach_pictures(
        &mut self,
        work: &Work<'_>,
        edge: &mut Advance,
        movable: bool,
    ) -> Result<(), PageError> {
        let line = edge.step.line;
        let start = if edge.step.heading.is_some() {
            0
        } else {
            line.source_start
        };
        let range = (work.index, start)..(work.index, line.candidate.offset);
        edge.record_line(work, movable)
            .ok_or(PageError::NoPlacement)?;
        for (id, picture) in work.plan.relative_between(range) {
            self.charge_transitions(edge.state.trail.len().checked_add(1).ok_or_else(invalid)?)?;
            edge.picture(work, id, picture)
                .ok_or(PageError::NoPlacement)?;
        }
        Ok(())
    }

    fn attach_tables(
        &mut self,
        work: &mut Work<'_>,
        edge: &mut Advance,
    ) -> Result<bool, PageError> {
        let index = work.index;
        let line = edge.step.line;
        let range = (index, line.source_start)..(index, line.candidate.offset);
        if edge.state.booked.is_some() && work.plan.has_table(&range) {
            edge.enter_booked(work.plan).ok_or(PageError::NoPlacement)?;
        }
        let occupied = PagePlan::reserved(edge.state.at, &edge.state.active);
        let tables = match work.plan.place_tables(
            (occupied, edge.state.remaining),
            (work.paragraph.writing_mode, &edge.state.spans),
            range,
        ) {
            Ok(tables) => tables,
            Err((byte, id)) => {
                work.failed_table = work.failed_table.max(Some((line.source_start, byte, id)));
                return Ok(false);
            },
        };
        if !tables.parts.is_empty() {
            self.charge_transitions(tables.rows)?;
            edge.state.trail.clear();
            edge.state.table_split = tables.after.ordinal != edge.step.at.ordinal;
            edge.state.at = tables.after;
            edge.state.remaining = tables.remaining;
            edge.state.active.clear();
            edge.step.tables = tables.parts;
            edge.closed = tables.closed;
            edge.space = edge
                .space
                .checked_add(tables.slack)
                .ok_or(PageError::NoPlacement)?;
        }
        Ok(true)
    }

    fn side_notes(&mut self, work: &Work<'_>, edge: &mut Advance) -> Result<(), PageError> {
        let at = PagePlan::reserved(edge.state.at, &edge.state.active);
        let line = edge.step.line;
        let range = (work.index, line.source_start)..(work.index, line.candidate.offset);
        work.plan
            .release_sidenotes(
                &mut edge.step.notes,
                (at, &mut edge.state.remaining, &edge.closed),
                (range, &mut edge.state.sides),
            )
            .ok_or(PageError::NoPlacement)?;
        let next = work.index.checked_add(1).ok_or_else(invalid)?;
        if line.is_last
            && work.plan.heading(next).is_some_and(|h| {
                matches!(
                    h.start(),
                    HeadingStart::Page | HeadingStart::Recto | HeadingStart::Verso
                )
            })
        {
            let (last, cost) = work
                .plan
                .end_sidenotes(
                    (at, &mut edge.state.remaining),
                    (edge.state.sides.take(), work.index),
                    (&mut edge.step.notes, &mut edge.step.side_offsets),
                )
                .ok_or(PageError::NoPlacement)?;
            if last != at {
                edge.space = edge.space.checked_add(cost).ok_or_else(invalid)?;
                edge.state.at = last;
                edge.state.active.clear();
                edge.state.remaining = None;
                edge.state.trail.clear();
            }
        }
        self.charge_transitions(edge.step.notes.len())?;
        Ok(())
    }

    fn complete_path(&mut self, layer: &Layer, work: &[Work<'_>]) -> Result<Path, PageError> {
        let (state, selected) = layer
            .iter()
            .flat_map(|(state, paths)| paths.iter().map(move |p| (state, p)))
            .min_by(|(_, l), (_, r)| l.compare(r, Ceilings::default()))
            .ok_or(PageError::NoPlacement)?;
        let mut path = selected.clone();
        if let Some(first) = state.sides {
            let plan = work.first().ok_or_else(invalid)?.plan;
            let rows = &mut path.steps.last_mut().ok_or_else(invalid)?.notes;
            let before = rows.len();
            plan.finish_sidenotes(first, rows)
                .ok_or(PageError::NoPlacement)?;
            self.charge_transitions(rows.len().checked_sub(before).ok_or_else(invalid)?)?;
        }
        Ok(path)
    }

    fn attach_notes(
        &mut self,
        work: &Work<'_>,
        occupied: PageSlot,
        edge: &mut Advance,
    ) -> Result<(), PageError> {
        let line = edge.step.line;
        let index = work.index;
        let range = (index, line.source_start)..(index, line.candidate.offset);
        let notes = work
            .plan
            .reserve_notes((occupied, edge.state.remaining), &edge.state.spans, range)
            .ok_or(PageError::NoPlacement)?;
        self.charge_transitions(notes.placed.len())?;
        if notes.at.ordinal != occupied.ordinal {
            edge.state.at = notes.at;
            edge.state.table_split = true;
            edge.state.active.clear();
            edge.space = edge
                .space
                .checked_add(notes.slack)
                .ok_or(PageError::NoPlacement)?;
        }
        edge.state.remaining = notes.remaining;
        edge.step.notes = notes.placed;
        Ok(())
    }

    fn endnote_candidates(
        &mut self,
        work: &mut Work<'_>,
        state: &State,
        (line, note): (CandidateLine, Endnote),
    ) -> Result<Vec<Advance>, PageError> {
        let plan = work.plan;
        let mut out = Vec::new();
        let cell = work.paragraph.text.size().inline();
        let Some((measure, inset)) = plan.endnote_measure(note, cell, state.lines > 0) else {
            return Ok(out);
        };
        work.paragraph.line_extent = measure;
        let depth = self.page_depth(work, line)?;
        let current = PagePlan::reserved(state.at, &state.active);
        let first = state.endnote.unwrap_or((current, BlockExtent::zero()));
        let next = if state.keep || (current.used == 0_i32 && state.remaining.is_none()) {
            None
        } else {
            state.next_column().map(|at| (at, BlockExtent::zero()))
        };
        for (start, previous) in [Some(first), next].into_iter().flatten() {
            let at = state.spans.start(start);
            self.charge_line(work, line)?;
            let Some((strip, total)) =
                plan.endnote_space(note, (at, previous), (measure, inset, depth))
            else {
                continue;
            };
            if !plan.above_notes(strip.after, state.remaining_at(at), false) {
                continue;
            }
            let mut edge = self.price_slot(work, state, (line, strip))?;
            edge.state.endnote = Some((at, total));
            edge.state.trail.clear();
            edge.track_columns(plan, false)?;
            out.push(edge);
        }
        Ok(out)
    }

    fn inline_candidates(
        &mut self,
        work: &mut Work<'_>,
        state: &State,
        pair: (CandidateLine, InlineHeading),
    ) -> Result<Vec<Advance>, PageError> {
        let (line, heading) = pair;
        let mut out = Vec::new();
        let mode = work.paragraph.writing_mode;
        let range = line.context.start..line.context.end;
        let Some(shape) = heading.shape(&work.paragraph.text, range) else {
            return Ok(out);
        };
        let first = PagePlan::reserved(state.at, &state.active);
        let next =
            if state.inline_rows.is_empty() && (first.used > 0_i32 || state.remaining.is_some()) {
                state.next_column()
            } else {
                None
            };
        let row = CandidateLine {
            is_last: true,
            ..line
        };
        for at in [Some(first), next].into_iter().flatten() {
            let at = state.spans.start(at);
            self.charge_line(work, row)?;
            let Some((_, measure)) = work.plan.fit(at, work.paragraph.text.size().block()) else {
                continue;
            };
            work.paragraph.line_extent = measure;
            let (placed, _, depth) = self.place_line(
                &work.preparation(row),
                WideOffset::zero(),
                &mut Trace::off(),
            )?;
            let Some(metrics) = InlineHeading::metrics(
                placed.inline_origin(),
                placed.inline_extent(),
                depth.reserved,
            ) else {
                continue;
            };
            let mut rows = state.inline_rows.clone();
            rows.push(metrics);
            let Some((mut strip, centers)) = work.plan.inline_space(at, (shape, mode), &rows)
            else {
                continue;
            };
            let occupied = PagePlan::reserved(at, &strip.active);
            if !work
                .plan
                .above_notes(occupied, state.remaining_at(at), false)
            {
                continue;
            }
            if !line.is_last {
                strip.active.clear();
            }
            let mut edge = self.price_slot(work, state, (row, strip))?;
            if line.is_last {
                edge.step.heading = Some(centers);
                edge.state.keep = true;
                edge.state.trail.clear();
                edge.track_columns(work.plan, false)?;
            } else {
                edge.state.inline_rows = rows;
            }
            out.push(edge);
        }
        Ok(out)
    }

    fn spanning_candidates(
        &mut self,
        work: &mut Work<'_>,
        state: &State,
        row: (CandidateLine, SpanningHeading),
    ) -> Result<Vec<Advance>, PageError> {
        let (line, heading) = row;
        let mode = work.paragraph.writing_mode;
        let plan = work.plan;
        let first = PagePlan::reserved(state.at, &state.active);
        let Some(fold) = state
            .spans
            .turn(plan, (heading, mode), (first, state.booked))
        else {
            return Ok(Vec::new());
        };
        self.charge_line(work, line)?;
        self.charge_transitions(state.heading.len())?;
        let start = fold.heading().ok_or_else(invalid)?;
        let measure = plan.spanning_measure(heading).ok_or_else(invalid)?;
        work.paragraph.line_extent = measure;
        let mut depths = state.heading.clone();
        depths.push(self.page_depth(work, line)?);
        let block = heading.heading().with_start(HeadingStart::Auto);
        let Some((mut strip, positions)) = plan.heading_space((block, mode), start, &depths) else {
            return Ok(Vec::new());
        };
        if !plan.above_notes(strip.after, state.remaining_at(start), true) {
            return Ok(Vec::new());
        }
        strip.measure = measure;
        if !line.is_last {
            strip.at = state.at;
            strip.after = state.at;
        } else if start.ordinal < state.at.ordinal {
            strip.at = state.at;
        }
        let mut edge = self.price_slot(work, state, (line, strip))?;
        edge.step.at = start;
        if line.is_last {
            self.charge_transitions(fold.count)?;
            edge.fold = Some(fold);
            edge.state.booked = edge.state.booked.filter(|slot| fold.precedes(*slot));
            edge.step.heading = Some(positions);
            edge.state
                .spans
                .reserve(plan, fold, edge.state.at)
                .ok_or_else(invalid)?;
            edge.state.keep = true;
            edge.state.trail.clear();
        } else {
            edge.state.heading = depths;
        }
        Ok(alloc::vec![edge])
    }

    fn heading_candidates(
        &mut self,
        work: &mut Work<'_>,
        state: &State,
        row: (CandidateLine, BlockHeading),
    ) -> Result<Vec<Advance>, PageError> {
        let (line, heading) = row;
        let head = (heading, work.paragraph.writing_mode);
        let mut out = Vec::new();
        let first = PagePlan::reserved(state.at, &state.active);
        let optional = (state.booked.is_some() || heading.start() == HeadingStart::Auto)
            && state.heading.is_empty()
            && (first.used > 0_i32 || state.remaining.is_some());
        let next = if optional { state.next_column() } else { None };
        for start in [Some(first), next].into_iter().flatten() {
            let start = state.spans.start(start);
            self.charge_line(work, line)?;
            self.charge_transitions(state.heading.len())?;
            let mut depths = state.heading.clone();
            depths.push(work.paragraph.text.size().block());
            let Some((initial, _)) =
                state
                    .spans
                    .ordinary_heading(work.plan, head, (start, &depths))
            else {
                continue;
            };
            work.paragraph.line_extent = initial.measure;
            let measured = self.page_depth(work, line)?;
            *depths.last_mut().ok_or_else(invalid)? = measured;
            let Some((mut strip, positions)) =
                state
                    .spans
                    .ordinary_heading(work.plan, head, (start, &depths))
            else {
                continue;
            };

            if !work
                .plan
                .above_notes(strip.after, state.remaining_at(strip.at), true)
            {
                continue;
            }
            if state
                .booked
                .is_some_and(|slot| slot.ordinal == strip.at.ordinal && strip.at.used < slot.used)
            {
                continue;
            }
            if out.iter().any(|edge: &Advance| edge.step.at == strip.at) {
                continue;
            }
            let keep = line.is_last && work.plan.has_room(strip.after);
            if !line.is_last {
                strip.after = strip.at;
            }
            let mut edge = self.price_slot(work, state, (line, strip))?;
            edge.state.keep = keep;
            if line.is_last {
                edge.step.heading = Some(positions);
                self.attach_pictures(work, &mut edge, false)?;
                edge.track_columns(work.plan, false)?;
            } else {
                edge.state.heading = depths;
            }
            out.push(edge);
        }
        Ok(out)
    }

    fn charge_line(&mut self, work: &Work<'_>, line: CandidateLine) -> Result<(), ComposeError> {
        self.charge_transitions(1)?;
        if !self.prepared.regular {
            let amount = line
                .context
                .end
                .checked_sub(line.context.start)
                .and_then(|n| n.checked_add(work.paragraph.constructs.len()))
                .ok_or_else(invalid)?;
            self.charge_transitions(amount)?;
        }
        Ok(())
    }

    fn price_slot(
        &mut self,
        work: &mut Work<'_>,
        state: &State,
        placement: (CandidateLine, LineSpace),
    ) -> Result<Advance, PageError> {
        let (line, strip) = placement;
        let measure = strip.measure;
        work.paragraph.line_extent = measure;
        let pass = SearchPass {
            input: work.input(),
            widow: work.widow,
            em: paragraph_em(&work.paragraph),
            prunes: false,
        };
        let fit = self.measure_candidate_line(pass.input, line)?;
        let cost = Self::candidate_charges(&pass, line, &fit).edge_cost;
        state
            .advance(work, strip, (line, cost))
            .ok_or(PageError::NoPlacement)
    }

    fn place_page(
        &mut self,
        work: &mut Work<'_>,
        steps: impl Iterator<Item = Step>,
    ) -> Result<PageLayout, PageError> {
        let mut result = PageLayout {
            layout: Layout::empty(),
            max_reserved: BlockExtent::zero(),
            first: None,
            positions: Vec::new(),
            measures: Vec::new(),
            illustrations: Vec::new(),
            relative: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            tables: Vec::new(),
        };
        let mut cursor = WideOffset::<Block>::zero();
        let mode = work.paragraph.writing_mode;
        let endnote = work.plan.endnote(work.index);
        let mut rows = Vec::new();
        for mut step in steps {
            result.first.get_or_insert((mode, step.at));
            work.paragraph.line_extent = step.measure;
            let position = work
                .plan
                .position(step.at, mode, step.inset)
                .ok_or(PageError::NoPlacement)?;
            step.move_objects_to(&mut result);
            for band in step.released {
                let (index, item) = work
                    .plan
                    .picture(step.at, mode, band)
                    .ok_or(PageError::NoPlacement)?;
                result.illustrations.push(Registered { index, item });
            }
            let origin = super::line_origin(mode, cursor);
            let (line, occupied, depth) =
                self.place_line(&work.preparation(step.line), origin, &mut Trace::off())?;
            let context = step.line.context;
            report_frame_contradictions(
                &work.paragraph,
                context.start,
                context.end,
                &mut result.layout.diagnostics,
            );
            if occupied > i64::from(work.paragraph.line_extent_units()) {
                result.layout.diagnostics.push(Diagnostic {
                    code: DiagnosticCode::Overfull,
                    severity: Severity::Warning,
                    range: Some(line.range()),
                });
            }
            cursor = cursor.advanced_by(depth.full);
            result.max_reserved = result.max_reserved.max(depth.reserved);
            if endnote.is_some() {
                rows.push((step.at, step.inset, depth.reserved));
            }
            result.layout.lines.push(line);
            result.measures.push(step.measure);
            result
                .positions
                .push(position.with_interlinear(depth.before));
            if let Some(mut group) = step.heading {
                if result.positions.len() != group.len() {
                    return Err(PageError::NoPlacement);
                }
                for (cell, row) in group.iter_mut().zip(&result.positions) {
                    *cell = cell.with_interlinear(row.interlinear_before());
                }
                result.positions = group;
            }
        }
        if let Some(note) = endnote {
            let group = work
                .plan
                .endnote_positions(note, mode, &rows)
                .ok_or(PageError::NoPlacement)?;
            for (pos, at) in result.positions.iter_mut().zip(group) {
                *pos = at.with_interlinear(pos.interlinear_before());
            }
        }
        add_widow_diagnostic(&work.paragraph, &mut result.layout);
        Ok(result)
    }
}
";
