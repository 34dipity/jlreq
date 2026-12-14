// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{vec, vec::Vec};
use core::ops::Range;

use crate::arith::{
    clamped_metric_difference, clamped_metric_sum, clamped_wide_difference, clamped_wide_sum,
    wide_product,
};
use crate::axis::{Inline, WideExtent};
use crate::construct::{ConstructKind, RubyKind, RubyRun, is_math_token};
use crate::layout::{ClusterPlacement, PlacementOrigin};
use crate::model::{ClusterRole, WritingMode};
use crate::paragraph::Paragraph;
use crate::style::{
    ExpansionOrder, HangingPunctuation, JapaneseLatinExpansionCeiling, LineEndFullStopComma,
    LineEndPunctuation, ReductionTable, Remainder, Style,
};
use crate::trace::{Categories, Fact, Site, Trace};

use super::composition::{
    ComplexIdentity, ComplexKind, DistributionScratch, ExpansionSite, FuriwakeBodyInput,
    JidoriPlan, LineContext, LineInput, LineScratch, ParagraphInput, ReductionSite, segment_units,
};
use super::distribution::hand_out_remainder;
use super::placement::{break_is_legal, cl_08_same_kind, clamp_i32, line_unit_next_local};
use super::ruby::{
    boundary_space_after_with_style, boundary_touches_tab, class_of_cluster,
    class_of_cluster_with_style, contextual_punctuation_is_solid, half_rounded_up,
    is_western_word_space, placed_boundary_space_after_with_style, ruby_boundary_separation_after,
    sets_nothing_at_a_line_head,
};
use super::search::{
    cluster_index_at_or_after, formula_cluster_range, furiwake_cluster_range,
    is_internal_jidori_boundary, is_internal_stacked_boundary, tate_chu_yoko_cluster_range,
    warichu_cluster_range,
};
use super::special::{
    furiwake_segment, quarter_inline_size, single_cluster_character, warichu_segment,
};

#[cfg(kani)]
mod kani_laws;

mod center_growth;
mod expansion_plan;
mod expansion_window;

pub(super) use center_growth::CenterGrowth;
pub(super) use expansion_plan::{ExpansionPlan, PrefixExpansion};
pub(super) use expansion_window::{ExpansionWindow, ObservedMarker, TabAnchor};

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

pub(super) fn boundary_expansion_site(
    paragraph: &Paragraph,
    style: &Style,
    before: usize,
) -> ExpansionSite {
    let Some(cluster) = paragraph.text.clusters().get(before) else {
        return ExpansionSite::None;
    };
    let Some(after) = before.checked_add(1) else {
        return ExpansionSite::None;
    };
    let Some(after_cluster) = paragraph.text.clusters().get(after) else {
        return ExpansionSite::None;
    };
    if is_western_word_space(paragraph, before) {
        return western_space_expansion_site(
            ParagraphInput { paragraph, style },
            before,
            after,
            cluster,
        );
    }
    if expansion_inside_complex(paragraph, before, after, cluster.range().end) {
        return ExpansionSite::None;
    }

    let before_class = class_of_cluster_with_style(paragraph, style, before);
    let after_class = class_of_cluster_with_style(paragraph, style, after);
    let before_character = single_cluster_character(paragraph, cluster);
    let after_character = single_cluster_character(paragraph, after_cluster);
    if before_class == 8
        && after_class == 8
        && cl_08_same_kind(style, before_character, after_character)
    {
        return ExpansionSite::None;
    }
    if before_class == 27 && after_class == 13 {
        let role = cluster.role();
        if role == Some(ClusterRole::QuantitySymbol)
            || before_character.is_some_and(|character| character.is_ascii_digit())
        {
            return ExpansionSite::None;
        }
    }
    let Some(cell) = crate::spec::expansion_cell(before_class, after_class) else {
        return ExpansionSite::None;
    };
    let before_size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let after_size = after_cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let before_solid = before_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, cluster, character));
    let after_solid = after_character.is_some_and(|character| {
        contextual_punctuation_is_solid(paragraph, after_cluster, character)
    });
    let boundary = crate::spec::TableOneBoundary {
        order: style.reduction_table(),
        classes: crate::spec::ClassPair {
            before: before_class,
            after: after_class,
        },
        before_size,
        after_size,
        solid: crate::spec::SolidSides {
            before: before_solid,
            after: after_solid,
        },
    };
    table_expansion_site(ParagraphInput { paragraph, style }, before, boundary, cell)
}

fn table_expansion_site(
    input: ParagraphInput<'_>,
    before: usize,
    boundary: crate::spec::TableOneBoundary,
    cell: &crate::generated::RawRangedCell,
) -> ExpansionSite {
    let ParagraphInput { paragraph, style } = input;
    let crate::spec::TableOneBoundary {
        classes:
            crate::spec::ClassPair {
                before: before_class,
                after: after_class,
            },
        before_size,
        after_size,
        ..
    } = boundary;
    let components = crate::spec::table_one_space_components(boundary);
    let weight = match components {
        [0_i32, amount] if amount > 0_i32 => after_size.inline_units(),
        _ => before_size.inline_units(),
    };
    if before_class == crate::spec::WESTERN_CHARACTER
        && after_class == crate::spec::WESTERN_CHARACTER
        && style.expansion_order() == ExpansionOrder::Implementation
    {
        return ExpansionSite::Site {
            weight,
            bounded: None,
            residual: true,
        };
    }
    if cell.residual {
        return ExpansionSite::Site {
            weight,
            bounded: None,
            residual: true,
        };
    }
    let Some(limit) = cell.limit else {
        return ExpansionSite::None;
    };
    let current = placed_boundary_space_after_with_style(paragraph, style, before);
    let ceiling = table_five_withholds_expansion(
        style,
        weight,
        expansion_ceiling(
            style,
            crate::spec::ClassPair::new(before_class, after_class),
            weight,
            crate::spec::scale_spec_units(weight, limit),
        ),
    );
    let cap = clamped_metric_difference(ceiling, current).max(0_i32);
    if cap == 0 {
        ExpansionSite::None
    } else {
        ExpansionSite::Site {
            weight,
            bounded: Some((cap, cell.stage)),
            residual: false,
        }
    }
}

fn western_space_expansion_site(
    input: ParagraphInput<'_>,
    before: usize,
    after: usize,
    cluster: &crate::Cluster,
) -> ExpansionSite {
    let ParagraphInput { paragraph, style } = input;
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size())
        .inline_units();
    let cap = clamped_metric_difference(
        half_rounded_up(size),
        effective_cluster_body_advance(paragraph, before),
    )
    .max(0_i32);
    let after_class = class_of_cluster_with_style(paragraph, style, after);
    let residual = crate::spec::expansion_cell(26, after_class).is_some_and(|cell| cell.residual);
    ExpansionSite::Site {
        weight: size,
        bounded: (cap > 0).then_some((cap, 1)),
        residual,
    }
}

fn expansion_inside_complex(
    paragraph: &Paragraph,
    before: usize,
    after: usize,
    boundary: usize,
) -> bool {
    let before_complex = expansion_complex_at(paragraph, before);
    let after_complex = expansion_complex_at(paragraph, after);
    if let (Some(before_complex), Some(after_complex)) = (before_complex, after_complex) {
        if before_complex == after_complex {
            return true;
        }
    }
    paragraph
        .find_construct_containing(before, |construct| match construct.structure() {
            ConstructKind::TateChuYoko(range)
            | ConstructKind::Warichu(range)
            | ConstructKind::Formula(range)
            | ConstructKind::Furiwake { range, .. }
            | ConstructKind::Jidori { range, .. }
            | ConstructKind::Script { range, .. } => range.start < boundary && boundary < range.end,
            ConstructKind::Ruby(_)
            | ConstructKind::Emphasis { .. }
            | ConstructKind::ReferenceMark { .. } => false,
        })
        .is_some()
}

/// §E.1's own exception: Table 5 withholds the expansion of a quarter em.
///
/// > `1/4–1/2`: A quarter em space by default, which is expandable equally, with respect to
/// > the corresponding character size, to take up to a maximum of a half em space. **However
/// > if Table 5 of §D is adopted as the method of inter-character spacing reduction for line
/// > adjustment, this quarter em space shall not be expanded.**
///
/// The sentence is a `shall not`, so it is behavior rather than a policy: nothing chooses between two readings of it.
/// What chooses is `adjustment.reduction_table`, one step earlier and for its own reasons, and this is the consequence that follows.
///
/// Capping the ceiling at a quarter em states it exactly, and touches only the cells the sentence names: a `1/4–1/2` cell starts at a quarter em and can no longer rise above it,
/// so it offers nothing; a `0–1/4` cell is already capped there and is unchanged, which is what "this quarter em space" — the one the notation's own lower bound names —
/// distinguishes.
///
/// It is applied to the **resolved** ceiling, after §3.8.4 step (b)'s Japanese/Latin choice has had its say, because that choice replaces the table's own ceiling rather than narrowing it.
/// Two sentences constrain the same boundary and the stricter one wins; a cap applied to the table value alone would be silently ignored at exactly the nine coordinates step (b) names, which is where the two disagreed before this was written.
///
/// `docs/decisions/expansion-ladder-scope.md` recorded the exclusion as unimplemented in every engine and as a defect of the derivation rather than a reading.
/// It is neither a reading nor a row of `questions.tsv`; it is this.
fn table_five_withholds_expansion(style: &Style, weight: i32, ceiling: i32) -> i32 {
    const QUARTERS_PER_WHOLE: i32 = 4;
    if style.reduction_table() == ReductionTable::Table5 {
        return ceiling.min(crate::spec::scale_spec_units(
            weight,
            crate::generated::UNITS_PER_EM
                .checked_div(QUARTERS_PER_WHOLE)
                .unwrap_or_default(),
        ));
    }
    ceiling
}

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
            crate::arith::Em720::new(240).resolve_units(weight)
        },
        JapaneseLatinExpansionCeiling::Rigid => quarter_rounded_up(weight),
    }
}

/// The expansion site at the boundary after the cluster at `before` on the line from `line_start` to `line_end`.
///
/// There is none after a line-head cluster that [`sets_nothing_at_a_line_head`], where space would stand at the line head, nor before a line-end Western word space, where §B.2 note 13 says the line shows none.
fn boundary_expansion_site_on_line(
    paragraph: &Paragraph,
    style: &Style,
    before: usize,
    line: &Range<usize>,
) -> ExpansionSite {
    let line_start = line.start;
    let line_end = line.end;
    if (before == line_start && sets_nothing_at_a_line_head(paragraph, style, before))
        || (before.checked_add(1).is_some_and(|after| {
            after.checked_add(1) == Some(line_end) && is_western_word_space(paragraph, after)
        }))
        || boundary_touches_tab(paragraph, before)
    {
        ExpansionSite::None
    } else {
        boundary_expansion_site(paragraph, style, before)
    }
}

pub(super) fn expansion_complex_at(
    paragraph: &Paragraph,
    ordinal: usize,
) -> Option<ComplexIdentity> {
    let cluster = paragraph.text.clusters().get(ordinal)?.range();
    let (construct, candidate) = paragraph.find_construct_containing(ordinal, |candidate| {
        matches!(
            candidate.structure(),
            ConstructKind::Script { .. } | ConstructKind::Ruby(_)
        ) || (paragraph.writing_mode == WritingMode::VerticalRl
            && matches!(candidate.structure(), ConstructKind::TateChuYoko(_)))
    })?;
    match candidate.structure() {
        ConstructKind::Script { .. } => Some(ComplexIdentity {
            kind: ComplexKind::Ornamented,
            construct,
            member: 0,
        }),
        ConstructKind::Ruby(ruby) => {
            let (kind, member) = match ruby.kind() {
                RubyKind::Mono => (
                    ComplexKind::SimpleRuby,
                    ruby.runs()
                        .iter()
                        .position(|run| {
                            let range = run.base();
                            range.start <= cluster.start && cluster.end <= range.end
                        })
                        .unwrap_or(0),
                ),
                RubyKind::Group => (ComplexKind::SimpleRuby, 0),
                RubyKind::Jukugo => (ComplexKind::JukugoRuby, 0),
            };
            Some(ComplexIdentity {
                kind,
                construct,
                member,
            })
        },
        ConstructKind::TateChuYoko(_) => Some(ComplexIdentity {
            kind: ComplexKind::TateChuYoko,
            construct,
            member: 0,
        }),
        ConstructKind::Emphasis { .. }
        | ConstructKind::Warichu(_)
        | ConstructKind::Furiwake { .. }
        | ConstructKind::Jidori { .. }
        | ConstructKind::ReferenceMark { .. }
        | ConstructKind::Formula(_) => None,
    }
}

#[derive(Clone, Copy)]
pub(super) struct LineAdjustment {
    pub(super) need: i64,
    pub(super) expansion: ExpansionPlan,
}

impl LineAdjustment {
    pub(super) const fn new(need: i64, expansion: ExpansionPlan) -> Self {
        Self { need, expansion }
    }
}

fn consumed_expansion_boundary(
    next: usize,
    line_count: usize,
) -> Result<Option<usize>, crate::ComposeError> {
    let boundary = next
        .checked_sub(1)
        .filter(|_| next <= line_count)
        .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))?;
    Ok((next < line_count).then_some(boundary))
}

pub(super) struct LineAdjustmentContext<'a> {
    pub(super) paragraph: &'a Paragraph,
    pub(super) style: &'a Style,
    pub(super) recorder: LineRecorder<'a>,
}

impl LineAdjustmentContext<'_> {
    fn record_expansion_sites(&mut self, sites: &[ExpansionSite]) {
        if !self.recorder.trace.wants(Categories::EXPAND) {
            return;
        }
        for (boundary, site) in sites.iter().enumerate() {
            if let ExpansionSite::Site {
                weight,
                bounded,
                residual,
            } = *site
            {
                self.recorder.trace.push(
                    boundary_site(
                        self.paragraph,
                        self.recorder.line,
                        self.recorder.start,
                        boundary,
                    ),
                    Fact::ExpansionSite {
                        boundary,
                        weight,
                        cap: bounded.map(|(cap, _)| cap),
                        stage: bounded.map(|(_, stage)| stage),
                        residual,
                    },
                );
            }
        }
    }

    fn record_reduction_sites(&mut self, sites: &[ReductionSite]) {
        if !self.recorder.trace.wants(Categories::REDUCE) {
            return;
        }
        for site in sites {
            self.recorder.trace.push(
                boundary_site(
                    self.paragraph,
                    self.recorder.line,
                    self.recorder.start,
                    site.boundary,
                ),
                Fact::ReductionSite {
                    boundary: site.boundary,
                    weight: site.weight,
                    capacity: site.capacity,
                    stage: site.stage,
                    discrete: site.discrete,
                },
            );
        }
    }
}

pub(super) fn prepare_line_adjustments_with_scratch(
    mut context: LineAdjustmentContext<'_>,
    input: LineAdjustment,
    adjustments: &mut Vec<i32>,
    scratch: &mut LineScratch,
) -> Result<(), crate::ComposeError> {
    let LineAdjustment { need, expansion } = input;
    let line_start = context.recorder.start;
    let line_end = context.recorder.end;
    adjustments.clear();
    adjustments.resize((line_start..line_end).len(), 0_i32);
    match need.cmp(&0) {
        core::cmp::Ordering::Less => {
            prepare_line_reductions_with_scratch(
                context,
                clamped_wide_difference(0, need),
                adjustments,
                scratch,
            );
            return Ok(());
        },
        core::cmp::Ordering::Equal => return Ok(()),
        core::cmp::Ordering::Greater => {},
    }

    collect_line_expansion_sites(
        &context,
        adjustments.len(),
        &mut scratch.expansion_sites,
        |_, site| site,
    )?;
    let allocation = expansion.allocation_for(need, &scratch.expansion_sites);
    for (boundary, site) in scratch.expansion_sites.iter_mut().enumerate() {
        *site = expansion.project(boundary, *site);
    }
    apply_line_expansion(&mut context, allocation.suffix, adjustments, scratch);
    if let Some((prefix, amount)) = allocation.prefix {
        collect_line_expansion_sites(
            &context,
            adjustments.len(),
            &mut scratch.expansion_sites,
            |boundary, site| prefix.project(boundary, site),
        )?;
        apply_line_expansion(&mut context, amount, adjustments, scratch);
    }
    Ok(())
}

fn collect_line_expansion_sites(
    context: &LineAdjustmentContext<'_>,
    count: usize,
    sites: &mut Vec<ExpansionSite>,
    project: impl Fn(usize, ExpansionSite) -> ExpansionSite,
) -> Result<(), crate::ComposeError> {
    let paragraph = context.paragraph;
    let style = context.style;
    let line = context.recorder.start..context.recorder.end;
    sites.clear();
    sites.resize((1..count).len(), ExpansionSite::None);
    let mut local = 0;
    while local < count {
        let next = line_unit_next_local(paragraph, &line, local)?;
        if let Some(boundary) = consumed_expansion_boundary(next, count)? {
            let site = sites.get_mut(boundary).ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
            let before = line.start.checked_add(boundary).ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
            *site = project(
                boundary,
                boundary_expansion_site_on_line(paragraph, style, before, &line),
            );
        }
        local = next;
    }
    Ok(())
}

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
        let take = remaining.min(capacity);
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
                } if *residual || bounded.is_some_and(|(_, stage)| (2..=3).contains(&stage)) => {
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

/// The line being set and the sink, carried together.
///
/// The span travels with the ordinal because a site event needs both, and two separate arguments are two things a caller can desynchronize — the defect ADR 0019 names.
pub(super) struct LineRecorder<'a> {
    pub(super) line: u32,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) trace: &'a mut Trace,
}

/// Report the mojikumi (文字組み) spacing at each boundary of a line.
///
/// This runs as its own pass rather than from inside the spacing helpers, which the paragraph-wide prefix sums and the search both reach — instrumenting them would flood a trace with measurements of lines that were never set.
/// The applied amount is read from the same function composition reads, so the trace cannot report an amount the engine did not use; the two table terms beside it say where that amount came from, and their sum differing from it is a construct having stated the spacing instead.
pub(super) fn trace_line_spacing(
    paragraph: &Paragraph,
    style: &Style,
    context: LineContext,
    trace: &mut Trace,
) {
    let line = context.ordinal();
    let line_start = context.start;
    let line_end = context.end;
    if !trace.wants(Categories::SPACING) {
        return;
    }
    let clusters = paragraph.text.clusters();
    let members = line_start..line_end;
    for (boundary, (ordinal, after_ordinal)) in members.clone().zip(members.skip(1)).enumerate() {
        let (Some(before), Some(after)) = (clusters.get(ordinal), clusters.get(after_ordinal))
        else {
            continue;
        };
        let before_class = class_of_cluster_with_style(paragraph, style, ordinal);
        let after_class = class_of_cluster_with_style(paragraph, style, after_ordinal);
        let before_size = before
            .size_override()
            .unwrap_or_else(|| paragraph.text.size());
        let after_size = after
            .size_override()
            .unwrap_or_else(|| paragraph.text.size());
        let before_solid = single_cluster_character(paragraph, before)
            .is_some_and(|character| contextual_punctuation_is_solid(paragraph, before, character));
        let after_solid = single_cluster_character(paragraph, after)
            .is_some_and(|character| contextual_punctuation_is_solid(paragraph, after, character));
        let [before_term, after_term] =
            crate::spec::table_one_space_components(crate::spec::TableOneBoundary {
                order: style.reduction_table(),
                classes: crate::spec::ClassPair {
                    before: before_class,
                    after: after_class,
                },
                before_size,
                after_size,
                solid: crate::spec::SolidSides {
                    before: before_solid,
                    after: after_solid,
                },
            });
        trace.push(
            boundary_site(paragraph, line, line_start, boundary),
            Fact::BoundarySpace {
                before_class,
                after_class,
                before_size: before_size.inline_units(),
                after_size: after_size.inline_units(),
                before_solid,
                after_solid,
                before_term,
                after_term,
                applied: boundary_space_after_with_style(paragraph, style, ordinal),
            },
        );
    }
}

/// Report every cluster a line placed, once the line has placed them all.
///
/// This reads the emitted placements rather than the branches that produced them, so one pass covers ordinary clusters, warichu and furiwake sublines, and tate-chu-yoko members alike, and none of them can be instrumented differently from the others by accident.
///
/// A placement's block coordinate is still an offset from the line's block origin here, and `reported_block` answers the coordinate reported for an offset: the line's exact origin with the offset, clamped, before the room the line's annotations take has moved it.
pub(super) fn trace_placed_clusters(
    context: LineContext,
    placed: &[ClusterPlacement],
    reported_block: impl Fn(crate::BlockOffset) -> crate::BlockOffset,
    trace: &mut Trace,
) {
    if !trace.wants(Categories::PLACE_CLUSTERS) {
        return;
    }
    let line = context.ordinal();
    for placement in placed {
        let ordinal = match placement.origin {
            PlacementOrigin::Cluster(ordinal) | PlacementOrigin::Construct(ordinal) => ordinal,
        };
        trace.push(
            Site::on_line(line, context.start..context.end, placement.range.clone()),
            Fact::ClusterPlaced {
                ordinal,
                inline: placement.inline,
                block: reported_block(placement.block),
                advance: placement.advance,
                transform: placement.transform,
            },
        );
    }
}

/// The whole line, as a site.
pub(super) fn line_site(
    paragraph: &Paragraph,
    line: u32,
    line_start: usize,
    line_end: usize,
) -> Site {
    Site::on_line(
        line,
        line_start..line_end,
        cluster_range_bytes(paragraph, line_start, line_end),
    )
}

/// One boundary within a line, as a site.
///
/// `boundary` is the ordinal the ladder uses — an offset from the line's first cluster —
/// so it is resolved back to a paragraph position before it is recorded, because every core position a caller sees is a paragraph position.
pub(super) fn boundary_site(
    paragraph: &Paragraph,
    line: u32,
    line_start: usize,
    boundary: usize,
) -> Site {
    let position = line_start
        .checked_add(boundary)
        .and_then(|ordinal| ordinal.checked_add(1).map(|end| (ordinal, end)));
    let Some((ordinal, end)) = position else {
        return Site::on_line(line, usize::MAX..usize::MAX, 0..0);
    };
    Site::on_line(
        line,
        ordinal..end,
        cluster_range_bytes(paragraph, ordinal, end),
    )
}

fn cluster_range_bytes(paragraph: &Paragraph, start: usize, end: usize) -> Range<usize> {
    let clusters = paragraph.text.clusters();
    let first = clusters
        .get(start)
        .map_or(0, |cluster| cluster.range().start);
    let last = end
        .checked_sub(1)
        .and_then(|ordinal| clusters.get(ordinal))
        .map_or(first, |cluster| cluster.range().end);
    first..last
}

#[cfg(test)]
pub(super) fn prepare_line_adjustments(
    input: LineInput<'_>,
    need: i64,
    adjustments: &mut Vec<i32>,
) -> Result<(), crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let mut scratch = LineScratch::new();

    let mut trace = Trace::off();
    prepare_line_adjustments_with_scratch(
        LineAdjustmentContext {
            paragraph,
            style,
            recorder: LineRecorder {
                line: context.ordinal(),
                start: context.start,
                end: context.end,
                trace: &mut trace,
            },
        },
        LineAdjustment::new(need, ExpansionPlan::linear(ExpansionWindow::WholeLine)),
        adjustments,
        &mut scratch,
    )
}

fn prepare_line_reductions_with_scratch(
    mut context: LineAdjustmentContext<'_>,
    mut need: i64,
    adjustments: &mut [i32],
    scratch: &mut LineScratch,
) {
    collect_reduction_sites(
        ParagraphInput {
            paragraph: context.paragraph,
            style: context.style,
        },
        &(context.recorder.start..context.recorder.end),
        &mut scratch.reduction_sites,
    );
    context.record_reduction_sites(&scratch.reduction_sites);
    let LineAdjustmentContext {
        paragraph,
        style,
        recorder,
    } = context;
    let LineRecorder {
        line,
        start: line_start,
        end: line_end,
        trace,
    } = recorder;
    for stage in 1_u8..=6 {
        let stage_need = need;
        let Some(remaining) =
            apply_discrete_stage(stage, &scratch.reduction_sites, need, adjustments)
        else {
            break;
        };
        need = remaining;
        let discrete_taken = clamped_wide_difference(stage_need, need);

        if need <= 0 {
            if trace.wants(Categories::REDUCE) {
                trace.push(
                    line_site(paragraph, line, line_start, line_end),
                    Fact::ReductionStage {
                        stage,
                        need: stage_need,
                        discrete_taken,
                        capacity: 0,
                        taken: 0,
                        remaining: need,
                    },
                );
            }
            break;
        }
        let capacity = prepare_reduction_stage(scratch, stage);
        let take = need.min(capacity);
        distribute_reduction_with_scratch(
            take,
            &scratch.stage_reductions,
            style.remainder(),
            AdjustmentAllocation {
                adjustments,
                scratch: &mut scratch.distribution,
            },
        );
        need = clamped_wide_difference(need, take);
        if trace.wants(Categories::REDUCE) {
            trace.push(
                line_site(paragraph, line, line_start, line_end),
                Fact::ReductionStage {
                    stage,
                    need: stage_need,
                    discrete_taken,
                    capacity,
                    taken: take,
                    remaining: need,
                },
            );
        }
    }
}

/// D.2 note 5 makes the two sides of a final middle dot one choice in step three.
fn apply_discrete_stage(
    stage: u8,
    sites: &[ReductionSite],
    mut need: i64,
    adjustments: &mut [i32],
) -> Option<i64> {
    if need <= 0 {
        return None;
    }
    for site in sites {
        if site.stage == stage && site.discrete {
            apply_reduction(site.boundary, i64::from(site.capacity), adjustments);
            need = clamped_wide_difference(need, i64::from(site.capacity));
        }
    }
    Some(need)
}

fn prepare_reduction_stage(scratch: &mut LineScratch, stage: u8) -> i64 {
    scratch.stage_reductions.clear();
    scratch.stage_reductions.extend(
        scratch
            .reduction_sites
            .iter()
            .copied()
            .filter(|site| site.stage == stage && !site.discrete),
    );
    scratch.stage_reductions.iter().fold(0_i64, |sum, site| {
        clamped_wide_sum(sum, i64::from(site.capacity))
    })
}

/// Every reduction site of the line from `line_start` to `line_end`, boundary by boundary, the line-end site last.
///
/// A line-head cluster that [`sets_nothing_at_a_line_head`] offers nothing at the boundary after it, neither its own site nor Appendix D's cell there.
/// Neither it nor the Table 1 space after it was set, so a site there would give back space the line does not hold, and the character after it would be set before the line's origin.
/// The line first took back the width of a line-head Western word space a second time ([ADR 0032](https://github.com/P4suta/jlreq/blob/main/docs/adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md)), and then Table 3's half em before an opening bracket and quarter em before a middle dot after that space and after the one em a sentence-final mark carries (`docs/decisions/nothing-before-the-line-head.md`).
/// The last cluster's own site is [`append_line_end_reduction_site`]'s, because the loop stops one short of the line end.
fn collect_reduction_sites(
    input: ParagraphInput<'_>,
    line: &Range<usize>,
    sites: &mut Vec<ReductionSite>,
) {
    let ParagraphInput { paragraph, style } = input;
    let line_start = line.start;
    sites.clear();
    let mut members = line.clone().enumerate();
    let last = members.next_back();
    for (boundary, ordinal) in members {
        if is_internal_jidori_boundary(paragraph, ordinal)
            || is_internal_stacked_boundary(paragraph, ordinal)
            || (ordinal == line_start && sets_nothing_at_a_line_head(paragraph, style, ordinal))
        {
            continue;
        }
        append_word_space_reduction_site(paragraph, ordinal, boundary, sites);
        append_table_reduction_sites(input, ordinal, boundary, sites);
    }
    if let Some((boundary, ordinal)) = last {
        append_line_end_reduction_site(input, ordinal, boundary, sites);
    }
}

#[cfg(test)]
pub(super) fn reduction_sites(
    paragraph: &Paragraph,
    style: &Style,
    line_start: usize,
    line_end: usize,
) -> Vec<ReductionSite> {
    let mut sites = Vec::new();
    collect_reduction_sites(
        ParagraphInput { paragraph, style },
        &(line_start..line_end),
        &mut sites,
    );
    sites
}

#[derive(Clone, Copy)]
pub(super) struct LineMeasure {
    pub(super) natural: i64,
    pub(super) available: i64,
}

pub(super) fn width_after_available_reduction_with_scratch(
    input: ParagraphInput<'_>,
    source: &Range<usize>,
    measure: LineMeasure,
    sites: &mut Vec<ReductionSite>,
) -> i64 {
    let ParagraphInput { paragraph, style } = input;
    let LineMeasure {
        natural: natural_extent,
        available,
    } = measure;
    let need = clamped_wide_difference(natural_extent, available);
    if need <= 0 {
        return natural_extent;
    }
    let line_start = cluster_index_at_or_after(paragraph, source.start);
    let line_end = cluster_index_at_or_after(paragraph, source.end);
    collect_reduction_sites(
        ParagraphInput { paragraph, style },
        &(line_start..line_end),
        sites,
    );
    let capacity = sites.iter().fold(0_i64, |sum, site| {
        clamped_wide_sum(sum, i64::from(site.capacity))
    });
    let reduced = clamped_wide_difference(natural_extent, need.min(capacity));
    clamped_wide_difference(
        reduced,
        hanging_amount(
            ParagraphInput { paragraph, style },
            line_end,
            reduced,
            available,
        ),
    )
}

#[cfg(test)]
pub(super) fn width_after_available_reduction(
    input: ParagraphInput<'_>,
    source: &Range<usize>,
    measure: LineMeasure,
) -> i64 {
    let mut sites = Vec::new();
    width_after_available_reduction_with_scratch(input, source, measure, &mut sites)
}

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
    let floor = crate::spec::scale_spec_units(size.inline_units(), limit);
    let trailing = ReductionSite {
        boundary,
        weight: size.inline_units(),
        capacity: clamped_metric_difference(current, floor),
        stage: cell.stage,
        discrete: cell.two_valued,
    };
    pair_final_dot(sites, before, trailing);
    push_reduction_site(sites, trailing);
}

/// The last component before a final dot belongs to the dot.
/// A preceding comma or dot keeps its own component at its original step.
fn pair_final_dot(sites: &mut [ReductionSite], before: u8, site: ReductionSite) {
    if let Some(incoming) = sites.last_mut().filter(|incoming| {
        before == crate::spec::MIDDLE_DOT
            && site.discrete
            && site.capacity > 0_i32
            && incoming.boundary.checked_add(1) == Some(site.boundary)
            && incoming.stage == 4
    }) {
        incoming.stage = site.stage;
        incoming.discrete = true;
    }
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

/// The first-stage site of a Western word space set inside a line, which gives back its width down to a quarter em.
///
/// Nothing is appended for any other cluster.
/// A caller asks this only of a space that is set; at a line head the space sets nothing and has nothing to give back.
pub(super) fn append_word_space_reduction_site(
    paragraph: &Paragraph,
    ordinal: usize,
    boundary: usize,
    sites: &mut Vec<ReductionSite>,
) {
    let Some(cluster) = paragraph
        .text
        .clusters()
        .get(ordinal)
        .filter(|_| is_western_word_space(paragraph, ordinal))
    else {
        return;
    };
    let capacity = clamped_metric_difference(
        effective_cluster_body_advance(paragraph, ordinal),
        quarter_inline_size(paragraph, cluster),
    )
    .max(0_i32);
    push_reduction_site(
        sites,
        ReductionSite {
            boundary,
            weight: cluster
                .size_override()
                .unwrap_or_else(|| paragraph.text.size())
                .inline_units(),
            capacity,
            stage: 1,
            discrete: false,
        },
    );
}

pub(super) fn append_table_reduction_sites(
    input: ParagraphInput<'_>,
    ordinal: usize,
    boundary: usize,
    sites: &mut Vec<ReductionSite>,
) {
    let ParagraphInput { paragraph, style } = input;
    let clusters = paragraph.text.clusters();
    let Some(before_cluster) = clusters.get(ordinal) else {
        return;
    };
    let Some(next) = ordinal.checked_add(1) else {
        return;
    };
    let Some(after_cluster) = clusters.get(next) else {
        return;
    };
    let before = class_of_cluster_with_style(paragraph, style, ordinal);
    let after = class_of_cluster_with_style(paragraph, style, next);
    let before_size = before_cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let after_size = after_cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let before_character = single_cluster_character(paragraph, before_cluster);
    let after_character = single_cluster_character(paragraph, after_cluster);
    let before_solid = before_character.is_some_and(|character| {
        contextual_punctuation_is_solid(paragraph, before_cluster, character)
    });
    let after_solid = after_character.is_some_and(|character| {
        contextual_punctuation_is_solid(paragraph, after_cluster, character)
    });
    let components = crate::spec::table_one_space_components(crate::spec::TableOneBoundary {
        order: style.reduction_table(),
        classes: crate::spec::ClassPair { before, after },
        before_size,
        after_size,
        solid: crate::spec::SolidSides {
            before: before_solid,
            after: after_solid,
        },
    });
    let current = placed_boundary_space_after_with_style(paragraph, style, ordinal).max(0_i32);
    if current == 0_i32 {
        return;
    }

    if append_special_reduction_sites(
        style.reduction_table(),
        ReductionBoundary {
            classes: crate::spec::ClassPair::new(before, after),
            components,
            weights: [before_size.inline_units(), after_size.inline_units()],
        },
        boundary,
        sites,
    ) {
        return;
    }

    let Some(cell) = crate::spec::reduction_cell(style.reduction_table(), before, after) else {
        return;
    };
    let active = match components {
        [amount, 0_i32] if amount > 0_i32 => Some((amount, before_size.inline_units())),
        [0_i32, amount] if amount > 0_i32 => Some((amount, after_size.inline_units())),
        _ => None,
    };
    let (Some((amount, weight)), Some(_)) = (active, cell.limit) else {
        return;
    };
    let floor = crate::spec::scale_spec_units(weight, cell.limit.unwrap_or(0_i32));
    push_reduction_site(
        sites,
        ReductionSite {
            boundary,
            weight,
            capacity: amount
                .min(current)
                .checked_sub(floor)
                .map_or(0_i32, |capacity| capacity.max(0_i32)),
            stage: cell.stage,
            discrete: cell.two_valued,
        },
    );
}

#[derive(Clone, Copy)]
pub(super) struct ReductionBoundary {
    pub(super) classes: crate::spec::ClassPair,
    pub(super) components: [i32; 2],
    pub(super) weights: [i32; 2],
}

pub(super) fn append_special_reduction_sites(
    table: ReductionTable,
    input: ReductionBoundary,
    boundary: usize,
    sites: &mut Vec<ReductionSite>,
) -> bool {
    let ReductionBoundary {
        classes: crate::spec::ClassPair { before, after },
        components,
        weights,
    } = input;
    let [left, right] = components;
    let [left_weight, right_weight] = weights;
    let mut push = |amount: i32, weight: i32, floor: i32, stage: u8| {
        push_reduction_site(
            sites,
            ReductionSite {
                boundary,
                weight,
                capacity: clamped_metric_difference(amount, floor),
                stage,
                discrete: false,
            },
        );
    };
    match (before, after, table) {
        (5, 5, ReductionTable::Table3) => {
            push(left, left_weight, 0_i32, 4);
            push(right, right_weight, 0_i32, 4);
        },
        (5, 5, ReductionTable::Table4) => {
            push(left, left_weight, 0_i32, 2);
            push(right, right_weight, 0_i32, 2);
        },
        (5 | 6, 5, ReductionTable::Table5) => {},
        (6, 5, ReductionTable::Table3) => push(right, right_weight, 0_i32, 4),
        (6 | 7, 5, ReductionTable::Table4) => push(right, right_weight, 0_i32, 2),
        (7, 5, ReductionTable::Table3) => {
            push(left, left_weight, 0_i32, 5);
            push(right, right_weight, 0_i32, 4);
        },
        (7, 5, ReductionTable::Table5) => {
            push(left, left_weight, quarter_rounded_up(left_weight), 3);
        },
        _ => return false,
    }
    true
}

pub(super) fn quarter_rounded_up(value: i32) -> i32 {
    const QUARTERS_PER_WHOLE: i32 = 4;
    let whole = value.checked_div(QUARTERS_PER_WHOLE).unwrap_or_default();
    clamped_metric_sum(
        whole,
        i32::from(value.checked_rem(QUARTERS_PER_WHOLE) != Some(0)),
    )
}

pub(super) fn push_reduction_site(sites: &mut Vec<ReductionSite>, site: ReductionSite) {
    if site.capacity > 0_i32 && site.stage != 0 {
        sites.push(site);
    }
}

#[derive(Clone, Copy)]
/// The exact common level of a weighted distribution, together with the amount its sites can take.
struct WeightedLevel {
    /// The amount to distribute, no more than the capacities hold.
    target: i128,
    /// The numerator of the common level after every reached capacity is removed.
    numerator: i128,
    /// The denominator of the common level, the weights of the sites still below capacity.
    denominator: i128,
}

impl WeightedLevel {
    /// Settle the common level for `amount` over matching positive `weights` and non-negative `capacities`.
    fn for_weights(amount: i64, weights: &[i32], capacities: &[i64]) -> Self {
        let held = capacities
            .iter()
            .map(|capacity| i128::from(*capacity))
            .sum();
        let target = i128::from(amount.max(0_i64)).min(held);
        let mut level = Self {
            target,
            numerator: target,
            denominator: weights
                .iter()
                .map(|weight| i128::from((*weight).max(1_i32)))
                .sum(),
        };
        for _ in 0..=weights.len() {
            let (full, open) = weights.iter().zip(capacities).fold(
                (0_i128, 0_i128),
                |(full, open), (weight, capacity)| {
                    if level.holds_ceiling(*weight, *capacity) {
                        (full.saturating_add(i128::from(*capacity)), open)
                    } else {
                        (full, open.saturating_add(i128::from((*weight).max(1_i32))))
                    }
                },
            );
            let settled = Self {
                target,
                numerator: target.saturating_sub(full),
                denominator: open,
            };
            if settled.numerator == level.numerator && settled.denominator == level.denominator {
                break;
            }
            level = settled;
        }
        level
    }

    /// Whether a site of `weight` takes all of `capacity` at this level.
    fn holds_ceiling(self, weight: i32, capacity: i64) -> bool {
        i128::from(capacity).saturating_mul(self.denominator)
            <= self.numerator.saturating_mul(i128::from(weight.max(1_i32)))
    }

    /// The site's exact share rounded down, and whether that share has a nonzero fractional part.
    fn floor_share(self, weight: i32, capacity: i64) -> (i64, bool) {
        if self.holds_ceiling(weight, capacity) {
            return (capacity, false);
        }
        let scaled = self.numerator.saturating_mul(i128::from(weight.max(1_i32)));
        let share = match scaled.checked_div(self.denominator) {
            Some(share) => share,
            None => 0_i128,
        };
        let share = match i64::try_from(share) {
            Ok(share) => share,
            Err(_) => i64::MAX,
        };
        let fractional = match scaled.checked_rem(self.denominator) {
            Some(remainder) => remainder != 0_i128,
            None => false,
        };
        (share, fractional)
    }
}

/// Fill `scratch.assigned` from the weights and capacities already held by `scratch`.
fn weighted_shares_into(amount: i64, remainder: Remainder, scratch: &mut DistributionScratch) {
    scratch.assigned.clear();
    scratch.remainder_eligible.clear();
    if let ([_], [capacity]) = (scratch.weights.as_slice(), scratch.capacities.as_slice()) {
        scratch.assigned.push(amount.max(0_i64).min(*capacity));
        scratch.remainder_eligible.push(false);
        return;
    }
    let level = WeightedLevel::for_weights(amount, &scratch.weights, &scratch.capacities);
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

struct AdjustmentAllocation<'a> {
    adjustments: &'a mut [i32],
    scratch: &'a mut DistributionScratch,
}

fn distribute_reduction_with_scratch(
    amount: i64,
    sites: &[ReductionSite],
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
    scratch.weights.extend(sites.iter().map(|site| site.weight));
    scratch.capacities.clear();
    scratch
        .capacities
        .extend(sites.iter().map(|site| i64::from(site.capacity.max(0_i32))));
    weighted_shares_into(amount, remainder, scratch);
    for (site, take) in sites.iter().zip(&scratch.assigned) {
        apply_reduction(site.boundary, *take, adjustments);
    }
}

#[cfg(test)]
pub(super) fn distribute_reduction(
    amount: i64,
    sites: &[ReductionSite],
    remainder: Remainder,
    adjustments: &mut [i32],
) {
    let mut scratch = DistributionScratch::new();
    distribute_reduction_with_scratch(
        amount,
        sites,
        remainder,
        AdjustmentAllocation {
            adjustments,
            scratch: &mut scratch,
        },
    );
}

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
fn capped_round_robin_into(
    amount: i64,
    capacities: &[i64],
    remainder: Remainder,
    shares: &mut Vec<i64>,
) {
    let mut scratch = DistributionScratch::new();
    scratch.weights.resize(capacities.len(), 1_i32);
    scratch
        .capacities
        .extend(capacities.iter().map(|capacity| (*capacity).max(0_i64)));
    weighted_shares_into(amount, remainder, &mut scratch);
    shares.clear();
    shares.extend_from_slice(&scratch.assigned);
}

fn apply_reduction(boundary: usize, amount: i64, adjustments: &mut [i32]) {
    if let Some(adjustment) = adjustments.get_mut(boundary) {
        *adjustment = clamped_metric_difference(*adjustment, clamp_i32(amount));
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

#[cfg(test)]
pub(super) fn distribute_adjustment(
    amount: i64,
    sites: &[(usize, i32, Option<i32>)],
    remainder: Remainder,
    adjustments: &mut [i32],
) {
    let mut scratch = DistributionScratch::new();
    distribute_adjustment_with_scratch(
        amount,
        sites,
        remainder,
        AdjustmentAllocation {
            adjustments,
            scratch: &mut scratch,
        },
    );
}

pub(super) fn effective_cluster_advance(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> i32 {
    clamped_metric_sum(
        effective_cluster_body_advance(paragraph, ordinal),
        boundary_space_after_with_style(paragraph, style, ordinal),
    )
}

pub(super) fn effective_cluster_body_advance(paragraph: &Paragraph, ordinal: usize) -> i32 {
    if let Some((group, columns, line_gap)) = furiwake_cluster_range(paragraph, ordinal) {
        if group.start != ordinal {
            return 0;
        }
        segment_units(
            furiwake_segment(
                paragraph,
                FuriwakeBodyInput {
                    source: group,
                    columns,
                    line_gap,
                },
                paragraph.text.clusters().len(),
            )
            .advance,
        )
    } else {
        nested_cluster_body_advance(paragraph, ordinal)
    }
}

pub(super) enum SourceMemberBody {
    LineTab,
    Shaped {
        advance: crate::InlineExtent,
        trim: crate::InlineExtent,
    },
    Formula {
        inline: crate::InlineExtent,
    },
    Turned {
        block: crate::BlockExtent,
    },
}

impl SourceMemberBody {
    pub(super) fn inline_extent(self) -> crate::InlineExtent {
        match self {
            Self::LineTab => crate::InlineExtent::zero(),
            Self::Shaped { advance, trim } => {
                let origin = crate::axis::WideOffset::zero();
                origin
                    .advanced_by(WideExtent::from_extent(trim))
                    .extent_to(origin.advanced_by(WideExtent::from_extent(advance)))
                    .narrow()
            },
            Self::Formula { inline } => inline,
            Self::Turned { block } => crate::InlineExtent::from_units(block.units()),
        }
    }
}

pub(super) fn source_member_body_advance(
    paragraph: &Paragraph,
    ordinal: usize,
) -> Option<crate::InlineExtent> {
    let cluster = paragraph.text.clusters().get(ordinal)?;
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let metric = if paragraph.line_tabs.get(ordinal).copied() == Some(true) {
        SourceMemberBody::LineTab
    } else if tate_chu_yoko_cluster_range(paragraph, ordinal).is_some() {
        SourceMemberBody::Turned {
            block: size.block(),
        }
    } else if formula_cluster_range(paragraph, ordinal).is_some()
        && single_cluster_character(paragraph, cluster).is_some_and(is_math_token)
    {
        SourceMemberBody::Formula {
            inline: size.inline(),
        }
    } else {
        SourceMemberBody::Shaped {
            advance: cluster.advance(),
            trim: crate::InlineExtent::from_units(frame_trim(paragraph, ordinal).total()),
        }
    };
    Some(metric.inline_extent())
}

pub(super) fn nested_cluster_body_advance(paragraph: &Paragraph, ordinal: usize) -> i32 {
    nested_advance_override(paragraph, ordinal)
        .unwrap_or_else(|| cluster_own_advance(paragraph, ordinal))
}

fn nested_advance_override(paragraph: &Paragraph, ordinal: usize) -> Option<i32> {
    let clusters = paragraph.text.clusters();
    let Some(cluster) = clusters.get(ordinal) else {
        return Some(0);
    };
    if let Some(group) = tate_chu_yoko_cluster_range(paragraph, ordinal) {
        if group.start != ordinal {
            return Some(0);
        }
        let Some(members) = clusters.get(group) else {
            return Some(0);
        };
        Some(
            members
                .iter()
                .map(|member| {
                    member
                        .size_override()
                        .unwrap_or_else(|| paragraph.text.size())
                        .block_units()
                })
                .max()
                .unwrap_or(0),
        )
    } else if formula_cluster_range(paragraph, ordinal).is_some()
        && single_cluster_character(paragraph, cluster).is_some_and(is_math_token)
    {
        Some(
            cluster
                .size_override()
                .unwrap_or_else(|| paragraph.text.size())
                .inline_units(),
        )
    } else {
        None
    }
}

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

/// What §3.1.2's conditional space occupies inside a caller's own full-em advance.
///
/// Zero unless the cluster is one of the five classes §3.1.2 names *and* the frame it was declared on says the advance holds the appearance rather than the character.
/// The amount is the caller's own advance less the half em §3.1.2 calls the intrinsic width, split across the sides that section puts it on, so nothing here assumes an em the caller did not supply ([ADR 0002](https://github.com/P4suta/jlreq/blob/main/docs/adr/0002-caller-supplied-metrics.md)).
///
/// **Every measurement composition makes is made in the normalized geometry**, this one included, which is what ADR 0017's "composition works in one geometry, and it is the specification's" means for a ruby overhang budget: §3.3.8 names the adjacent *character* and "the half em spacing which is **added** after closing brackets (cl-02), full stops (cl-06) or commas (cl-07)" as two things a reading may hang over, and a geometry in which the space is inside the character has no second thing to name.
///
/// The class is read without the style, which is `boundary_space_after`'s own choice beside this one: all five are literal Appendix A listings, so none of the three classification policies can move them, and the advance path stays one function of the paragraph.
pub(super) fn frame_trim(paragraph: &Paragraph, ordinal: usize) -> FrameTrim {
    let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
        return FrameTrim::NONE;
    };
    let frame = cluster
        .frame_override()
        .unwrap_or_else(|| paragraph.text.frame());
    let class = class_of_cluster(paragraph, ordinal);
    let Some((before, after)) = crate::spec::full_em_trim_weights(class, frame) else {
        return FrameTrim::NONE;
    };
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let intrinsic = crate::spec::half_inline_size(size);
    let surplus = clamped_metric_difference(cluster.advance_units(), intrinsic);
    if surplus <= 0_i32 {
        return FrameTrim::NONE;
    }
    let weight = clamped_metric_sum(before, after);
    let each = surplus.checked_div(weight).unwrap_or(0_i32);
    let leading = clamp_i32(wide_product(each, before));
    FrameTrim {
        before: leading,

        after: clamped_metric_difference(surplus, leading),
    }
}

/// The two halves of one cluster's trim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FrameTrim {
    /// What stood before the character.
    pub(super) before: i32,
    /// What stood after it.
    pub(super) after: i32,
}

impl FrameTrim {
    /// Nothing was inside the advance.
    const NONE: Self = Self {
        before: 0,
        after: 0,
    };

    /// Everything taken out of the advance, both sides together.
    const fn total(self) -> i32 {
        clamped_metric_sum(self.before, self.after)
    }

    /// Whether anything was taken at all.
    pub(super) const fn is_empty(self) -> bool {
        self.total() == 0
    }
}

pub(super) fn ordinary_cluster_advance_on_line(
    input: LineInput<'_>,
    ordinal: usize,
) -> Result<i32, crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let line_start = context.start;
    let line_end = context.end;
    let owner = parallel_unit_range(paragraph, ordinal, &(line_start..line_end))?;
    let Some(boundary) = ruby_charge_boundary(ordinal, owner.as_ref()) else {
        return Ok(0);
    };
    Ok(clamped_metric_sum(
        effective_cluster_advance_on_line_without_ruby(
            paragraph,
            style,
            ordinal,
            &(line_start..line_end),
        ),
        ruby_boundary_separation_after(input, boundary)?,
    ))
}

const fn ruby_charge_boundary(ordinal: usize, unit: Option<&Range<usize>>) -> Option<usize> {
    match unit {
        None => Some(ordinal),
        Some(range) if ordinal == range.start && ordinal < range.end => range.end.checked_sub(1),
        Some(_) => None,
    }
}

pub(super) fn parallel_unit_range(
    paragraph: &Paragraph,
    ordinal: usize,
    line: &Range<usize>,
) -> Result<Option<Range<usize>>, crate::ComposeError> {
    Ok(parallel_unit_containing(paragraph, ordinal, line)?.map(|unit| unit.range().clone()))
}

pub(super) enum ParallelUnit {
    Furiwake {
        source: Range<usize>,
        range: Range<usize>,
        columns: u16,
        gap: crate::BlockExtent,
    },
    Warichu {
        source: Range<usize>,
        range: Range<usize>,
    },
    TateChuYoko(Range<usize>),
}

impl ParallelUnit {
    pub(super) const fn range(&self) -> &Range<usize> {
        match self {
            Self::Furiwake { range, .. }
            | Self::Warichu { range, .. }
            | Self::TateChuYoko(range) => range,
        }
    }
}

pub(super) fn parallel_unit_at(
    paragraph: &Paragraph,
    ordinal: usize,
    line: &Range<usize>,
) -> Result<Option<ParallelUnit>, crate::ComposeError> {
    if !line.contains(&ordinal) {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    let unit = preferred_parallel_unit(
        furiwake_cluster_range(paragraph, ordinal)
            .filter(|(range, _, _)| range.start == ordinal)
            .map(|(range, columns, gap)| ParallelUnit::Furiwake {
                range: range.start..range.end.min(line.end),
                source: range,
                columns,
                gap,
            }),
        || {
            warichu_cluster_range(paragraph, ordinal)
                .filter(|range| range.start.max(line.start) == ordinal)
                .map(|range| ParallelUnit::Warichu {
                    range: range.start.max(line.start)..range.end.min(line.end),
                    source: range,
                })
        },
        || {
            tate_chu_yoko_cluster_range(paragraph, ordinal)
                .filter(|range| range.start == ordinal)
                .map(|range| ParallelUnit::TateChuYoko(range.start..range.end.min(line.end)))
        },
    );
    if let Some(held) = &unit {
        checked_unit_end(ordinal, held.range(), line)?;
    }
    Ok(unit)
}

fn preferred_parallel_unit(
    furiwake: Option<ParallelUnit>,
    warichu: impl FnOnce() -> Option<ParallelUnit>,
    turned: impl FnOnce() -> Option<ParallelUnit>,
) -> Option<ParallelUnit> {
    furiwake.or_else(warichu).or_else(turned)
}

const fn checked_unit_end(
    cursor: usize,
    unit: &Range<usize>,
    line: &Range<usize>,
) -> Result<usize, crate::ComposeError> {
    if line.start <= cursor && cursor == unit.start && cursor < unit.end && unit.end <= line.end {
        Ok(unit.end)
    } else {
        Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ))
    }
}

pub(super) fn parallel_unit_containing(
    paragraph: &Paragraph,
    ordinal: usize,
    line: &Range<usize>,
) -> Result<Option<ParallelUnit>, crate::ComposeError> {
    if !line.contains(&ordinal) {
        return Ok(None);
    }
    let mut first = None;
    paragraph.visit_constructs_containing(ordinal, |_, construct| {
        let range = match construct.structure() {
            ConstructKind::Furiwake { range, .. } | ConstructKind::Warichu(range) => Some(range),
            ConstructKind::TateChuYoko(range)
                if paragraph.writing_mode == WritingMode::VerticalRl =>
            {
                Some(range)
            },
            ConstructKind::Ruby(_)
            | ConstructKind::TateChuYoko(_)
            | ConstructKind::Emphasis { .. }
            | ConstructKind::Jidori { .. }
            | ConstructKind::ReferenceMark { .. }
            | ConstructKind::Script { .. }
            | ConstructKind::Formula(_) => None,
        };
        if let Some(range) = range {
            let start = cluster_index_at_or_after(paragraph, range.start).max(line.start);
            first = Some(first.map_or(start, |held: usize| held.min(start)));
        }
    });
    let Some(mut cursor) = first else {
        return Ok(None);
    };
    while cursor <= ordinal {
        if let Some(unit) = parallel_unit_at(paragraph, cursor, line)? {
            let next = checked_unit_end(cursor, unit.range(), line)?;
            if unit.range().contains(&ordinal) {
                return Ok(Some(unit));
            }
            cursor = next;
        } else {
            cursor = cursor.checked_add(1).ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
        }
    }
    Ok(None)
}

pub(super) struct JidoriNatural {
    pub(super) cells: u16,
    pub(super) natural: WideExtent<Inline>,
}

pub(super) fn jidori_plan(
    input: LineInput<'_>,
    range: Range<usize>,
    cells: u16,
) -> Result<JidoriPlan, crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let base_advances = (context.start..context.end)
        .map(|member| {
            ordinary_cluster_advance_on_line(input, member).map(crate::InlineExtent::from_units)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let natural = super::jidori::natural_line_extent(
        paragraph,
        style,
        &super::jidori::NaturalLineSource {
            line: context,
            base_advances: &base_advances,
        },
        &range,
    )?;
    Ok(jidori_plan_from_natural(
        paragraph,
        style,
        range,
        &JidoriNatural { cells, natural },
    ))
}

/// A validated ruby partitions its base in source order.
/// A boundary at a run endpoint leaves both neighboring runs intact.
fn ruby_run_crosses(runs: &[RubyRun], offset: usize) -> bool {
    let first = runs.partition_point(|run| run.base().end <= offset);
    runs.get(first).is_some_and(|run| run.base().start < offset)
}

/// JLReq §3.7.3 keeps unbreakable sequences solid, including the base in Figure 85.
pub(super) fn jidori_allows_spacing(paragraph: &Paragraph, style: &Style, before: usize) -> bool {
    let Some(cluster) = paragraph.text.clusters().get(before) else {
        return false;
    };
    let offset = cluster.range().end;
    break_is_legal(paragraph, style, offset)
        && paragraph.find_construct_containing(before, |construct| {
            matches!(construct.structure(), ConstructKind::Ruby(ruby) if ruby_run_crosses(ruby.runs(), offset))
        }).is_none()
}

pub(super) fn jidori_plan_from_natural(
    paragraph: &Paragraph,
    style: &Style,
    range: Range<usize>,
    measured: &JidoriNatural,
) -> JidoriPlan {
    let natural = measured.natural.units();
    let target = wide_product(
        paragraph.text.size().inline_units(),
        i32::from(measured.cells),
    );
    let surplus = clamped_wide_difference(target, natural).max(0);
    let mut extra_after = vec![0_i32; range.len()];
    let mut eligible = Vec::new();
    for (index, (before, _)) in range.clone().zip(range.clone().skip(1)).enumerate() {
        if jidori_allows_spacing(paragraph, style, before) {
            eligible.push(index);
        }
    }
    let opened = eligible.len();
    if eligible.is_empty() {
        if let Some(last) = extra_after.last_mut() {
            *last = clamp_i32(surplus);
        }
    } else {
        let divisor = match i64::try_from(eligible.len()) {
            Ok(len) => len,
            Err(_) => i64::MAX,
        }
        .max(1);
        let quotient = surplus.checked_div(divisor).unwrap_or(0);
        let remainder = match usize::try_from(surplus.rem_euclid(divisor)) {
            Ok(remainder) => remainder,
            Err(_) => usize::MAX,
        };
        for ((position, &index), remaining) in
            eligible.iter().enumerate().zip((0..eligible.len()).rev())
        {
            let receives_remainder = match style.remainder() {
                Remainder::Leading => position < remainder,
                Remainder::Trailing => remaining < remainder,
            };
            if let Some(extra) = extra_after.get_mut(index) {
                *extra = clamp_i32(clamped_wide_sum(quotient, i64::from(receives_remainder)));
            }
        }
    }
    JidoriPlan {
        range,
        extra_after,
        opened,
        natural,
    }
}

/// The advance the cluster at `ordinal` takes on the line from `line_start` to `line_end`, with the Table 1 space after it or, at the line end, its line-end space, before any ruby separation.
///
/// A cluster [`sets_nothing_at_a_line_head`] takes nothing where it opens the line, the Table 1 space after it included.
/// For the one em after a sentence-final mark that is §3.1.6's "do not carry over the one em space usually appended after the dividing punctuation marks to the line head of the next line; the line in this case should be set tentsuki", about the character that is the em.
/// A Western word space takes nothing at the line end either, where §3.2.2 sets it solid too.
pub(super) fn effective_cluster_advance_on_line_without_ruby(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
    line: &Range<usize>,
) -> i32 {
    let line_start = line.start;
    let line_end = line.end;
    if let Some((group, columns, line_gap)) = furiwake_cluster_range(paragraph, ordinal) {
        if ordinal != group.start {
            return 0;
        }
        return segment_units(
            furiwake_segment(
                paragraph,
                FuriwakeBodyInput {
                    source: group,
                    columns,
                    line_gap,
                },
                line_end,
            )
            .advance,
        );
    }
    if let Some(group) = warichu_cluster_range(paragraph, ordinal) {
        let segment_start = group.start.max(line_start);
        if ordinal != segment_start {
            return 0;
        }
        return segment_units(
            warichu_segment(paragraph, style, group, line_start..line_end).advance,
        );
    }
    if (ordinal == line_start && sets_nothing_at_a_line_head(paragraph, style, ordinal))
        || (ordinal.checked_add(1) == Some(line_end) && is_western_word_space(paragraph, ordinal))
    {
        return 0;
    }
    if ordinal.checked_add(1) == Some(line_end) {
        return clamped_metric_sum(
            effective_cluster_body_advance(paragraph, ordinal),
            line_end_space_after(paragraph, style, ordinal),
        );
    }
    effective_cluster_advance(paragraph, style, ordinal)
}

/// Return the trailing space retained at a line break.
/// In tate-chu-yoko, the first member carries the trailing space for the entire run.
/// D.1 starts Table 4 with no space after a final middle dot.
/// B.2 notes 2 and 6 have separate style choices for closing brackets and commas.
pub(super) fn line_end_space_after(paragraph: &Paragraph, style: &Style, ordinal: usize) -> i32 {
    let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
        return 0;
    };
    if tate_chu_yoko_cluster_range(paragraph, ordinal).is_some() {
        return boundary_space_after_with_style(paragraph, style, ordinal);
    }
    let class = class_of_cluster_with_style(paragraph, style, ordinal);
    if (class == crate::spec::CLOSING_BRACKET
        && style.line_end_punctuation() == LineEndPunctuation::Solid)
        || (class == crate::spec::MIDDLE_DOT && style.reduction_table() == ReductionTable::Table4)
        || (class == crate::spec::COMMA
            && style.line_end_full_stop_comma() == LineEndFullStopComma::Jis)
    {
        return 0;
    }
    let size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let character = single_cluster_character(paragraph, cluster);
    let solid = character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, cluster, character));
    crate::spec::table_one_space(crate::spec::TableOneBoundary {
        order: style.reduction_table(),
        classes: crate::spec::ClassPair {
            before: class,
            after: 0,
        },
        before_size: size,
        after_size: size,
        solid: crate::spec::SolidSides {
            before: solid,
            after: false,
        },
    })
}
