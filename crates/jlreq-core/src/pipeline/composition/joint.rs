// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{vec, vec::Vec};
use core::ops::Range;

use crate::index::TypedIndex as _;
use crate::style::RubyOverhangIndent;

use super::{
    Composer, LineBodyInput, LinePreparation, LineRecorder, LineTabInputs, PlannedLineBody,
    PlannedRubyAttachments, RenderedLineBody, RubyAttachmentsInput, RubyLineView, RubyTraceBudget,
    TabRecording, candidate_fitting_width, cluster_index_at_or_after, hanging_amount, line_fit,
    line_head_indent, line_width, plan_ruby_attachments, prepare_line_adjustments_with_scratch,
    record_line_fit, record_resolved_tabs, render_line_body_with_pressure, trace_line_spacing,
};
use crate::axis::{Inline, InlineExtent, WideExtent, WideOffset};
use crate::construct::{ConstructKind, RubyKind};
use crate::layout::PlacementOrigin;
use crate::limits::{ComposeError, InvariantId};
use crate::pipeline::adjustment::{
    LineAdjustment, effective_cluster_advance_on_line_without_ruby, parallel_unit_containing,
    source_member_body_advance,
};
use crate::pipeline::jidori::{
    ConsumedSpanGeometry, JidoriPreparation, NaturalLineSource, PlannedLine, consumed_span_extent,
    plan_line_from_inputs, prepare_line_from_inputs, terminal_member_advance,
};
use crate::pipeline::placement::{
    JointTabInputs, ResolvedTabs, RubyActualTraceInput, RubyDistributionOverrides,
    RubySpanGeometry, RubyTraceWitness, is_line_tab_sign, resolve_line_tabs_with_pressure,
    ruby_trace_event_limit,
};
use crate::pipeline::ruby::{
    BaseDistributionInput, PhoneticActualRun, PhoneticPlacement, PhoneticPlacementInput,
    PhoneticReadingLimits, PhoneticRefusalCause, PhoneticSpace, RubyBodyInterval,
    RubyNeighborRequest, RubySide, base_distribution_plan_from_extent,
    ordinary_boundary_space_after_with_style, place_phonetic_readings, ruby_annotation_metrics,
    ruby_neighbor_overhang_with_space, uses_actual_phonetic_placement,
};
use crate::trace::{Categories, Event, Phase, Trace};

const REPAIR_TRANSITION: usize = 1;

#[cfg(kani)]
mod kani_laws;

pub(super) fn required(input: &LinePreparation<'_>) -> bool {
    let line = input.context;
    (line.start..line.end).any(|ordinal| is_line_tab_sign(input.paragraph, ordinal))
        && input.paragraph.constructs.iter().any(|construct| {
            matches!(construct.structure(), ConstructKind::Ruby(ruby)
                if cluster_index_at_or_after(input.paragraph, ruby.base().start) < line.end
                    && line.start < cluster_index_at_or_after(input.paragraph, ruby.base().end))
        })
}

struct JointState {
    base: Vec<InlineExtent>,
    planned: PlannedLine,
    pressure: Vec<WideExtent<Inline>>,
    reservations: Vec<WideExtent<Inline>>,
    leading: WideExtent<Inline>,
    overrides: RubyDistributionOverrides,
}

struct JointPass {
    body: RenderedLineBody,
    tabs: ResolvedTabs,
    ruby: PlannedRubyAttachments,
    events: Vec<Event>,
    /// The clearance that earlier repairs set after each unit, held by the unit's first member.
    clearances: Vec<WideExtent<Inline>>,
    /// The blank of each tab, which shrinks as the clearance after the tab grows.
    tab_blanks: Vec<WideExtent<Inline>>,
}

impl JointPass {
    fn clearance_after(
        &self,
        input: &LinePreparation<'_>,
        member: usize,
    ) -> Result<WideExtent<Inline>, ComposeError> {
        member_owner(input, member)?
            .start
            .checked_sub(input.context.start)
            .and_then(|head| self.clearances.get(head))
            .copied()
            .ok_or_else(invalid)
    }

    /// The repair that moves the text after `site` by `distance`.
    fn repair(
        &self,
        site: PressureSite,
        distance: WideExtent<Inline>,
    ) -> Result<Repair, ComposeError> {
        let blank = match site {
            PressureSite::Leading => WideExtent::zero(),
            PressureSite::After { head, .. } => *self.tab_blanks.get(head).ok_or_else(invalid)?,
        };
        Ok(Repair {
            site,
            amount: checked_pressure(blank, distance)?,
        })
    }
}

fn tab_blanks(tabs: &ResolvedTabs, reservations: &[InlineExtent]) -> Vec<WideExtent<Inline>> {
    tabs.advances
        .iter()
        .zip(&tabs.stops)
        .enumerate()
        .map(|(local, (advance, stop))| {
            if stop.is_none() {
                return WideExtent::zero();
            }
            let reserved = reservations
                .get(local)
                .copied()
                .unwrap_or_else(InlineExtent::zero);
            WideExtent::from_extent(*advance).clamped_sub(WideExtent::from_extent(reserved))
        })
        .collect()
}

struct CheckedJointPass {
    pass: JointPass,
}

enum RubyEnclosure {
    Enclosed,
    Clearance {
        leading: WideExtent<Inline>,
        trailing: WideExtent<Inline>,
    },
}

struct PassInputs<'a> {
    adjustments: &'a [i32],
    alignment: i64,
    sentence_space: InlineExtent,
    trace: &'a Trace,
}

struct SpanBoundary<'a> {
    owner: &'a Range<usize>,
    base: RubyBodyInterval,
    em: InlineExtent,
    alignment: i64,
}

struct RubyEdgeBound {
    limit: WideOffset<Inline>,
    allowance: InlineExtent,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PressureSite {
    Leading,
    After { head: usize, tail: usize },
}

struct Repair {
    site: PressureSite,
    amount: WideExtent<Inline>,
}

/// The written prefix holds one positive maximum per site and never reaches past the current item.
fn join_repairs(mut repairs: Vec<Repair>) -> Result<Vec<Repair>, ComposeError> {
    repairs.sort_unstable_by_key(|repair| repair.site);
    let mut used = 0_usize;
    for read in 0..repairs.len() {
        let Repair { site, amount } = *repairs.get(read).ok_or_else(invalid)?;
        let previous = repairs
            .get_mut(..used)
            .and_then(<[_]>::last_mut)
            .filter(|repair| repair.site == site);
        if let Some(last) = previous {
            last.amount = join_pressure_demand(last.amount, amount)?;
        } else if join_pressure_demand(WideExtent::zero(), amount)? > WideExtent::zero() {
            *repairs.get_mut(used).ok_or_else(invalid)? = Repair { site, amount };
            used = used.checked_add(1).ok_or_else(invalid)?;
        }
    }
    repairs.truncate(used);
    Ok(repairs)
}

fn join_pressure_demand(
    old: WideExtent<Inline>,
    requested: WideExtent<Inline>,
) -> Result<WideExtent<Inline>, ComposeError> {
    if old < WideExtent::zero() || requested < WideExtent::zero() {
        return Err(invalid());
    }
    Ok(old.max(requested))
}

pub(super) fn prepare(
    composer: &mut Composer,
    input: &LinePreparation<'_>,
    trace: &mut Trace,
) -> Result<PlannedLineBody, ComposeError> {
    let mut state = initial_state(input)?;
    let silent = Trace::off();
    let natural_inputs = PassInputs {
        adjustments: &[],
        alignment: 0,
        sentence_space: InlineExtent::zero(),
        trace: &silent,
    };
    let initial = render(input, &state, &natural_inputs)?;
    freeze_distributions(input, &initial.ruby, &mut state)?;
    let natural = settle(composer, input, &mut state, &natural_inputs)?;
    let content_width = occupied_width(input, &natural.pass.body, 0);
    let fit = line_fit(input, content_width);
    record_line_fit(input, &fit, trace);
    trace_line_spacing(input.paragraph, input.style, input.context, trace);
    prepare_line_adjustments_with_scratch(
        super::LineAdjustmentContext {
            paragraph: input.paragraph,
            style: input.style,
            recorder: LineRecorder {
                line: input.context.ordinal(),
                start: input.context.start,
                end: input.context.end,
                trace,
            },
        },
        LineAdjustment::new(fit.need, natural.pass.tabs.expansion),
        &mut composer.line_adjustments,
        &mut composer.line_scratch,
    )?;
    let adjustments = composer.line_adjustments.clone();
    let CheckedJointPass { pass: mut accepted } = settle(
        composer,
        input,
        &mut state,
        &PassInputs {
            adjustments: &adjustments,
            alignment: fit.alignment_offset,
            sentence_space: fit.sentence_space,
            trace,
        },
    )?;
    let witnesses = trace_witnesses(input, &accepted, fit.alignment_offset)?;
    accepted.ruby.record_actual_events(&RubyActualTraceInput {
        paragraph: input.paragraph,
        context: input.context,
        budget: &RubyTraceBudget {
            categories: if trace.wants(Categories::RUBY) {
                Categories::RUBY
            } else {
                Categories::NONE
            },
            max_events: trace.max_events(),
        },
        witnesses: &witnesses,
    })?;
    for event in accepted.events {
        trace.push(event.site, event.fact);
    }
    record_resolved_tabs(
        input.paragraph,
        &TabRecording {
            line: input.context,
            body: &accepted.body.placed,
        },
        &accepted.tabs,
        trace,
    )?;
    let final_width = occupied_width(input, &accepted.body, fit.alignment_offset);
    Ok(PlannedLineBody {
        rendered: report_clearances(input, &state, &accepted.tabs, accepted.body)?,
        ruby: accepted.ruby,
        alignment_offset: fit.alignment_offset,
        fitting_width: candidate_fitting_width(
            &fit,
            final_width,
            natural.pass.tabs.complete && accepted.tabs.complete,
        ),
        jidori: state.planned.runs,
    })
}

/// Adds the room after each cluster to the advance that the line reports for the cluster.
///
/// A mono base that stands alone between the tabs and the edges of its line reports its own advance instead.
/// The tab before such a base reports no advance once the reading has moved the base past the stop.
/// The end of a jidori that such a base starts doesn't report the room that the reading took from the tab.
fn report_clearances(
    input: &LinePreparation<'_>,
    state: &JointState,
    tabs: &ResolvedTabs,
    mut body: RenderedLineBody,
) -> Result<RenderedLineBody, ComposeError> {
    let line = input.context.start..input.context.end;
    let alone = |member| stands_alone(input.paragraph, &line, member);
    for placement in &mut body.placed.clusters {
        let PlacementOrigin::Cluster(member) = placement.origin else {
            continue;
        };
        let local = member.checked_sub(line.start).ok_or_else(invalid)?;
        let next = member.checked_add(1).ok_or_else(invalid)?;
        let charge = *state.pressure.get(local).ok_or_else(invalid)?;
        let gap = *tabs.gaps.get(local).ok_or_else(invalid)?;
        let mut runs = state.planned.runs.iter();
        let reported = if alone(member)
            || (alone(next) && charge > gap)
            || parallel_unit_containing(input.paragraph, member, &line)?.is_some()
        {
            WideExtent::zero()
        } else if alone(line.start) && runs.any(|run| run.range == (line.start..next)) {
            charge.min(gap)
        } else {
            charge
        };
        let own = WideExtent::from_extent(placement.advance);
        placement.advance = own.clamped_add(reported).narrow();
    }
    Ok(body)
}

fn stands_alone(paragraph: &crate::Paragraph, line: &Range<usize>, member: usize) -> bool {
    let edge = |other| !line.contains(&other) || is_line_tab_sign(paragraph, other);
    let mut mono = false;
    paragraph.visit_constructs_containing(member, |_, construct| {
        mono |= matches!(construct.structure(), ConstructKind::Ruby(ruby)
            if ruby.kind() == RubyKind::Mono);
    });
    mono && member.checked_sub(1).is_none_or(edge) && member.checked_add(1).is_none_or(edge)
}

fn initial_state(input: &LinePreparation<'_>) -> Result<JointState, ComposeError> {
    let line = input.context;
    let base: Vec<_> = (line.start..line.end)
        .map(|ordinal| {
            InlineExtent::from_units(if is_line_tab_sign(input.paragraph, ordinal) {
                0
            } else {
                effective_cluster_advance_on_line_without_ruby(
                    input.paragraph,
                    input.style,
                    ordinal,
                    &(line.start..line.end),
                )
            })
        })
        .collect();
    let planned = match prepare_line_from_inputs(
        input.paragraph,
        input.style,
        &NaturalLineSource {
            line,
            base_advances: &base,
        },
    )? {
        JidoriPreparation::Ready(planned) => planned,
        JidoriPreparation::Tabs(tabs) => plan_line_from_inputs(tabs, indent(input))?,
    };
    Ok(JointState {
        pressure: vec![WideExtent::zero(); base.len()],
        reservations: vec![WideExtent::zero(); base.len()],
        leading: WideExtent::zero(),
        overrides: RubyDistributionOverrides::new(),
        base,
        planned,
    })
}

fn render(
    input: &LinePreparation<'_>,
    state: &JointState,
    pass: &PassInputs<'_>,
) -> Result<JointPass, ComposeError> {
    let origin = indent(input).advanced_by(state.leading);
    let tabs = resolve_line_tabs_with_pressure(
        input.paragraph,
        input.context,
        &JointTabInputs {
            ordinary: &LineTabInputs {
                style: input.style,
                advances: &state.planned.advances,
                reservations: &state.planned.reservations,
                adjustments: pass.adjustments,
                origin,
            },
            charges: &state.pressure,
            reservations: &state.reservations,
        },
    )?;
    let advances: Vec<_> = super::advances_with_sentence_space(&tabs.advances, pass.sentence_space)
        .map(InlineExtent::units)
        .collect();
    let mut recording = Trace::with_categories(if pass.trace.wants(Categories::STRUCTURE) {
        Categories::STRUCTURE
    } else {
        Categories::NONE
    });
    recording.set_max_events(ruby_trace_event_limit(pass.trace.max_events()));
    recording.enter(Phase::Placement);
    let body = render_line_body_with_pressure(
        &LineBodyInput {
            style: input.style,
            paragraph: input.paragraph,
            context: input.context,
            advances: &advances,
            adjustments: pass.adjustments,
            initial_origin: origin.advanced_by(WideExtent::from_wide(pass.alignment)),
        },
        &state.pressure,
        &mut recording,
    )?;
    let ruby = ruby_plan(input, &body, &state.overrides, pass.trace)?;
    Ok(JointPass {
        tab_blanks: tab_blanks(&tabs, &state.planned.reservations),
        body,
        tabs,
        ruby,
        events: recording.take_events(),
        clearances: state.pressure.clone(),
    })
}

fn ruby_plan(
    input: &LinePreparation<'_>,
    body: &RenderedLineBody,
    overrides: &RubyDistributionOverrides,
    trace: &Trace,
) -> Result<PlannedRubyAttachments, ComposeError> {
    let clusters = input
        .paragraph
        .text
        .clusters()
        .get(input.context.start..input.context.end)
        .ok_or_else(invalid)?;
    let source_range = clusters
        .first()
        .zip(clusters.last())
        .map_or(0..0, |(first, last)| first.range().start..last.range().end);
    plan_ruby_attachments(
        &RubyAttachmentsInput {
            paragraph: input.paragraph,
            style: input.style,
            context: input.context,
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
        Some(overrides),
    )
}

fn freeze_distributions(
    input: &LinePreparation<'_>,
    saved: &PlannedRubyAttachments,
    state: &mut JointState,
) -> Result<(), ComposeError> {
    for span in saved.spans() {
        let construct = input
            .paragraph
            .constructs
            .get(span.id.construct().get())
            .ok_or_else(invalid)?;
        let ConstructKind::Ruby(ruby) = construct.structure() else {
            return Err(invalid());
        };
        let plan = match (span.distribution, span.base_body) {
            (Some(distribution), Some(body)) => base_distribution_plan_from_extent(
                input.paragraph,
                input.style,
                &BaseDistributionInput {
                    base_range: span.base_source,
                    annotation: ruby.annotation(),
                    annotation_range: span.annotation_range,
                    distribution,
                    body_extent: body.start.extent_to(body.end),
                },
            )?,
            (Some(_), None) | (None, Some(_) | None) => None,
        };
        if let Some(plan) = &plan {
            let owner = span_owner(input, span.base_source)?;
            add_pressure(
                state,
                &Repair {
                    site: before_owner(input, &owner)?,
                    amount: WideExtent::from_wide(i64::from(plan.leading)),
                },
            )?;
            for before in plan.base.clone() {
                let amount = plan.gap_after(before);
                if amount > 0_i32 {
                    add_pressure(
                        state,
                        &Repair {
                            site: after_member(input, before)?,
                            amount: WideExtent::from_wide(i64::from(amount)),
                        },
                    )?;
                }
            }
            let last = owner.end.checked_sub(1).ok_or_else(invalid)?;
            add_pressure(
                state,
                &Repair {
                    site: after_member(input, last)?,
                    amount: WideExtent::from_wide(i64::from(plan.trailing)),
                },
            )?;
        }
        state.overrides.insert(span.id, plan)?;
    }
    Ok(())
}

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

fn phonetic_repairs(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    state: &mut JointState,
    alignment: i64,
) -> Result<Vec<Repair>, ComposeError> {
    let mut repairs = Vec::new();
    if input.style.jukugo_ruby_layout() != crate::style::JukugoRubyLayout::Phonetic {
        return Ok(repairs);
    }
    for (ordinal, construct) in input.paragraph.constructs.iter().enumerate() {
        let ConstructKind::Ruby(ruby) = construct.structure() else {
            continue;
        };
        if !uses_actual_phonetic_placement(input.paragraph, input.style, ruby) {
            continue;
        }
        let spans: Vec<_> = pass
            .ruby
            .spans()
            .filter(|span| span.id.construct().get() == ordinal)
            .collect();
        let runs = actual_phonetic_runs(input, ruby, &spans)?;
        let limits = actual_phonetic_limits(input, pass, &spans, (&runs, alignment))?;
        match place_phonetic_readings(&PhoneticPlacementInput {
            runs: &runs,
            limits: &limits,
        })? {
            PhoneticPlacement::Ready(starts) => {
                if starts.len() != spans.len() {
                    return Err(invalid());
                }
                for (span, start) in spans.iter().zip(starts) {
                    state.overrides.set_anchor(span.id, start);
                }
            },
            PhoneticPlacement::NeedsSpace(space) => {
                let (site, distance) = phonetic_repair(input, &runs, &space)?;
                repairs.push(pass.repair(site, distance)?);
            },
        }
    }
    Ok(repairs)
}

fn materialized_phonetic_repairs(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    alignment: i64,
) -> Result<Vec<Repair>, ComposeError> {
    let mut repairs = Vec::new();
    for (ordinal, construct) in input.paragraph.constructs.iter().enumerate() {
        let ConstructKind::Ruby(ruby) = construct.structure() else {
            continue;
        };
        if !uses_actual_phonetic_placement(input.paragraph, input.style, ruby) {
            continue;
        }
        let spans: Vec<_> = pass
            .ruby
            .spans()
            .filter(|span| span.id.construct().get() == ordinal)
            .collect();
        let runs = actual_phonetic_runs(input, ruby, &spans)?;
        let limits = actual_phonetic_limits(input, pass, &spans, (&runs, alignment))?;
        let mut previous_end: Option<WideOffset<Inline>> = None;
        for (span, limit) in spans.iter().zip(limits) {
            let Some(reading) = span.reading_hull else {
                continue;
            };
            let owner = span_owner(input, span.base_source)?;
            let minimum = previous_end.map_or(limit.minimum, |end| end.max(limit.minimum));
            if let RubyEnclosure::Clearance { leading, trailing } = ruby_enclosure(
                reading,
                RubyBodyInterval {
                    start: minimum,
                    end: limit.maximum_end,
                },
            ) {
                if leading > WideExtent::zero() {
                    repairs.push(pass.repair(before_owner(input, &owner)?, leading)?);
                }
                if trailing > WideExtent::zero() {
                    let last = owner.end.checked_sub(1).ok_or_else(invalid)?;
                    repairs.push(pass.repair(after_member(input, last)?, trailing)?);
                }
            }
            previous_end = Some(reading.end);
        }
    }
    Ok(repairs)
}

fn actual_phonetic_runs(
    input: &LinePreparation<'_>,
    ruby: &crate::construct::Ruby,
    spans: &[RubySpanGeometry<'_>],
) -> Result<Vec<PhoneticActualRun>, ComposeError> {
    spans
        .iter()
        .map(|span| {
            let (_, annotation_units, _) =
                ruby_annotation_metrics(ruby.annotation(), span.annotation_range);
            Ok(PhoneticActualRun {
                source: cluster_index_at_or_after(input.paragraph, span.base_source.start)
                    ..cluster_index_at_or_after(input.paragraph, span.base_source.end),
                body: span.base_body.ok_or_else(invalid)?,
                reading_width: WideExtent::from_wide(annotation_units),
            })
        })
        .collect()
}

fn actual_phonetic_limits(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    spans: &[RubySpanGeometry<'_>],
    geometry: (&[PhoneticActualRun], i64),
) -> Result<Vec<PhoneticReadingLimits>, ComposeError> {
    let (runs, alignment) = geometry;
    let mut limits = Vec::with_capacity(runs.len());
    for (index, (span, run)) in spans.iter().zip(runs).enumerate() {
        let em = span.ruby_em;
        let owner = span_owner(input, span.base_source)?;
        let minimum = match index.checked_sub(1).and_then(|previous| runs.get(previous)) {
            Some(previous) => previous.body.end.retreated_by(WideExtent::from_extent(em)),
            None => {
                leading_bound(
                    input,
                    pass,
                    &SpanBoundary {
                        owner: &owner,
                        base: run.body,
                        em,
                        alignment,
                    },
                )?
                .limit
            },
        };
        let maximum_end = match index.checked_add(1).and_then(|next| runs.get(next)) {
            Some(next) => next.body.start.advanced_by(WideExtent::from_extent(em)),
            None => {
                trailing_bound(
                    input,
                    pass,
                    &SpanBoundary {
                        owner: &owner,
                        base: run.body,
                        em,
                        alignment,
                    },
                )?
                .limit
            },
        };
        limits.push(PhoneticReadingLimits {
            minimum,
            maximum_end,
        });
    }
    Ok(limits)
}

fn phonetic_repair(
    input: &LinePreparation<'_>,
    runs: &[PhoneticActualRun],
    space: &PhoneticSpace,
) -> Result<(PressureSite, WideExtent<Inline>), ComposeError> {
    let failed = runs.get(space.failed_run).ok_or_else(invalid)?;
    let first = runs.get(space.lower_run).ok_or_else(invalid)?;
    let last = runs.get(space.upper_run).ok_or_else(invalid)?;
    let cause_valid = match space.cause {
        PhoneticRefusalCause::RunMinimum => space.lower_run == space.failed_run,
        PhoneticRefusalCause::PreviousReadingEnd => space.lower_run < space.failed_run,
        PhoneticRefusalCause::ReadingEnd => {
            space.lower_run == space.failed_run
                && space.upper_run == space.failed_run
                && failed.source == first.source
        },
    };
    if !cause_valid
        || space.lower_run > space.failed_run
        || space.failed_run > space.upper_run
        || space.boundaries != (first.source.start..last.source.end)
        || space.lower <= space.upper
        || space.deficit != space.upper.extent_to(space.lower)
    {
        return Err(invalid());
    }
    let member = first.source.end.checked_sub(1).ok_or_else(invalid)?;
    Ok((after_member(input, member)?, space.deficit))
}

fn mono_with_neighbors(owner: &Range<usize>, start: usize, end: usize) -> Option<Range<usize>> {
    let before = owner.start.checked_sub(1)?;
    let past = owner.end.checked_add(1)?;
    (owner.len() == 1 && start <= before && past <= end).then_some(before..past)
}

fn mono_after_ideograph(
    input: &LinePreparation<'_>,
    span: &RubySpanGeometry<'_>,
    owner: &Range<usize>,
) -> bool {
    let paragraph = input.paragraph;
    let Some(neighbors) = mono_with_neighbors(owner, input.context.start, input.context.end) else {
        return false;
    };
    let before = neighbors.start;
    if is_line_tab_sign(paragraph, before)
        || is_line_tab_sign(paragraph, owner.end)
        || super::class_of_cluster_with_style(paragraph, input.style, before)
            != crate::spec::IDEOGRAPH
    {
        return false;
    }
    let mut mono = false;
    let mut shared = false;
    paragraph.visit_constructs_overlapping(before, neighbors.end, |ordinal, item| {
        shared |= ordinal != span.id.construct().get();
        mono |= item.range() == *span.base_source
            && matches!(item.structure(), ConstructKind::Ruby(ruby) if ruby.kind() == RubyKind::Mono);
    });
    mono && !shared
}

fn ruby_repairs(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    alignment: i64,
) -> Result<Vec<Repair>, ComposeError> {
    let mut repairs = Vec::new();
    for span in pass.ruby.spans() {
        if input
            .paragraph
            .constructs
            .get(span.id.construct().get())
            .is_some_and(|construct| {
                matches!(construct.structure(), ConstructKind::Ruby(ruby)
                    if uses_actual_phonetic_placement(input.paragraph, input.style, ruby))
            })
        {
            continue;
        }
        let (Some(base), Some(reading)) = (span.base_body, span.reading_hull) else {
            continue;
        };
        let owner = span_owner(input, span.base_source)?;
        let boundary = SpanBoundary {
            owner: &owner,
            base,
            em: span.ruby_em,
            alignment,
        };
        let mut lower = leading_bound(input, pass, &boundary)?;
        let upper = trailing_bound(input, pass, &boundary)?;
        let before = reading.start.extent_to(base.start);
        let after = base.end.extent_to(reading.end);
        let unit = WideExtent::from_wide(1);
        if input.style.remainder() == crate::style::Remainder::Leading
            && lower.allowance == InlineExtent::zero()
            && before >= WideExtent::zero()
            && after == before.clamped_add(unit)
            && after <= WideExtent::from_extent(upper.allowance)
            && mono_after_ideograph(input, &span, &owner)
        {
            lower.limit = lower.limit.advanced_by(unit);
        }
        if let RubyEnclosure::Clearance { leading, trailing } = ruby_enclosure(
            reading,
            RubyBodyInterval {
                start: lower.limit,
                end: upper.limit,
            },
        ) {
            if leading > WideExtent::zero() {
                repairs.push(pass.repair(before_owner(input, &owner)?, leading)?);
            }
            if trailing > WideExtent::zero() {
                let last = owner.end.checked_sub(1).ok_or_else(invalid)?;
                repairs.push(pass.repair(after_member(input, last)?, trailing)?);
            }
        }
    }
    Ok(repairs)
}

fn ruby_enclosure(reading: RubyBodyInterval, limits: RubyBodyInterval) -> RubyEnclosure {
    let leading = reading
        .start
        .extent_to(limits.start)
        .max(WideExtent::zero());
    let trailing = limits.end.extent_to(reading.end).max(WideExtent::zero());
    if leading == WideExtent::zero() && trailing == WideExtent::zero() {
        RubyEnclosure::Enclosed
    } else {
        RubyEnclosure::Clearance { leading, trailing }
    }
}

fn trace_witnesses(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    alignment: i64,
) -> Result<Vec<RubyTraceWitness>, ComposeError> {
    let spans: Vec<_> = pass.ruby.spans().collect();
    let mut witnesses = Vec::with_capacity(spans.len());
    for (index, span) in spans.iter().enumerate() {
        let Some(base) = span.base_body else {
            witnesses.push(RubyTraceWitness {
                id: span.id,
                before_allowance: InlineExtent::zero(),
                after_allowance: InlineExtent::zero(),
            });
            continue;
        };
        let owner = span_owner(input, span.base_source)?;
        let boundary = SpanBoundary {
            owner: &owner,
            base,
            em: span.ruby_em,
            alignment,
        };
        let mut before = leading_bound(input, pass, &boundary)?.allowance;
        let mut after = trailing_bound(input, pass, &boundary)?.allowance;
        let construct = input
            .paragraph
            .constructs
            .get(span.id.construct().get())
            .ok_or_else(invalid)?;
        let ConstructKind::Ruby(ruby) = construct.structure() else {
            return Err(invalid());
        };
        if uses_actual_phonetic_placement(input.paragraph, input.style, ruby) {
            if index
                .checked_sub(1)
                .and_then(|previous| spans.get(previous))
                .is_some_and(|previous| previous.id.construct() == span.id.construct())
            {
                before = span.ruby_em;
            }
            if index
                .checked_add(1)
                .and_then(|next| spans.get(next))
                .is_some_and(|next| next.id.construct() == span.id.construct())
            {
                after = span.ruby_em;
            }
        }
        witnesses.push(RubyTraceWitness {
            id: span.id,
            before_allowance: before,
            after_allowance: after,
        });
    }
    Ok(witnesses)
}

fn jidori_repairs(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    state: &JointState,
) -> Result<Vec<Repair>, ComposeError> {
    let mut repairs = Vec::new();
    for run in &state.planned.runs {
        let cells = input
            .paragraph
            .constructs
            .iter()
            .find_map(|construct| {
                let ConstructKind::Jidori { range, cells } = construct.structure() else {
                    return None;
                };
                let selected = cluster_index_at_or_after(input.paragraph, range.start)
                    ..cluster_index_at_or_after(input.paragraph, range.end);
                (selected == run.range).then_some(*cells)
            })
            .ok_or_else(invalid)?;
        let floor = input
            .paragraph
            .text
            .size()
            .inline()
            .repeated(cells)
            .max(WideExtent::from_wide(run.natural));
        let extent = actual_jidori_extent(input, pass, state, &run.range)?;
        if extent < floor {
            let last = run.range.end.checked_sub(1).ok_or_else(invalid)?;
            repairs.push(pass.repair(after_member(input, last)?, floor.clamped_sub(extent))?);
        }
    }
    Ok(repairs)
}

fn actual_jidori_extent(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    state: &JointState,
    range: &Range<usize>,
) -> Result<WideExtent<Inline>, ComposeError> {
    let start = pass
        .body
        .placed
        .source_inline(range.start)
        .ok_or_else(invalid)?;
    let last = range.end.checked_sub(1).ok_or_else(invalid)?;
    let owner = member_owner(input, last)?;
    let local = owner
        .start
        .checked_sub(input.context.start)
        .ok_or_else(invalid)?;
    let mut advance = pass.tabs.advances.get(local).copied().ok_or_else(invalid)?;
    if owner.start == last
        && owner.end.checked_sub(1) == Some(last)
        && !is_line_tab_sign(input.paragraph, last)
    {
        advance = terminal_member_advance(
            advance,
            state.base.get(local).copied().ok_or_else(invalid)?,
            source_member_body_advance(input.paragraph, last).ok_or_else(invalid)?,
        );
    }
    consumed_span_extent(&ConsumedSpanGeometry {
        source: range,
        line: &(input.context.start..input.context.end),
        owner: &owner,
        selected_start: start,
        owner_start: pass
            .body
            .placed
            .source_inline(owner.start)
            .ok_or_else(invalid)?,
        advance,
        pressure: *state.pressure.get(local).ok_or_else(invalid)?,
    })
}

fn span_owner(
    input: &LinePreparation<'_>,
    source: &Range<usize>,
) -> Result<Range<usize>, ComposeError> {
    let start = cluster_index_at_or_after(input.paragraph, source.start);
    let end = cluster_index_at_or_after(input.paragraph, source.end);
    if start >= end || start < input.context.start || end > input.context.end {
        return Err(invalid());
    }
    let first = member_owner(input, start)?;
    let last = member_owner(input, end.checked_sub(1).ok_or_else(invalid)?)?;
    Ok(first.start..last.end)
}

fn member_owner(input: &LinePreparation<'_>, member: usize) -> Result<Range<usize>, ComposeError> {
    match parallel_unit_containing(
        input.paragraph,
        member,
        &(input.context.start..input.context.end),
    )? {
        Some(unit) => Ok(unit.range().clone()),
        None => Ok(member..member.checked_add(1).ok_or_else(invalid)?),
    }
}

fn before_owner(
    input: &LinePreparation<'_>,
    owner: &Range<usize>,
) -> Result<PressureSite, ComposeError> {
    match owner
        .start
        .checked_sub(1)
        .filter(|before| *before >= input.context.start)
    {
        Some(before) => after_member(input, before),
        None => Ok(PressureSite::Leading),
    }
}

fn after_member(input: &LinePreparation<'_>, member: usize) -> Result<PressureSite, ComposeError> {
    let owner = member_owner(input, member)?;
    Ok(PressureSite::After {
        head: owner
            .start
            .checked_sub(input.context.start)
            .ok_or_else(invalid)?,
        tail: owner
            .end
            .checked_sub(1)
            .and_then(|last| last.checked_sub(input.context.start))
            .ok_or_else(invalid)?,
    })
}

fn add_pressure(state: &mut JointState, repair: &Repair) -> Result<(), ComposeError> {
    apply_pressure(
        &mut state.leading,
        &mut state.pressure,
        &mut state.reservations,
        repair,
    )
}

fn apply_pressure(
    leading: &mut WideExtent<Inline>,
    pressure: &mut [WideExtent<Inline>],
    reservations: &mut [WideExtent<Inline>],
    repair: &Repair,
) -> Result<(), ComposeError> {
    if repair.amount < WideExtent::zero() {
        return Err(invalid());
    }
    match repair.site {
        PressureSite::Leading => {
            *leading = checked_pressure(*leading, repair.amount)?;
        },
        PressureSite::After { head, tail } => {
            if head > tail {
                return Err(invalid());
            }
            let charge = pressure.get_mut(head).ok_or_else(invalid)?;
            let reservation = reservations.get_mut(tail).ok_or_else(invalid)?;
            let grown_charge = checked_pressure(*charge, repair.amount)?;
            let grown_reservation = checked_pressure(*reservation, repair.amount)?;
            *charge = grown_charge;
            *reservation = grown_reservation;
        },
    }
    Ok(())
}

fn checked_pressure(
    old: WideExtent<Inline>,
    amount: WideExtent<Inline>,
) -> Result<WideExtent<Inline>, ComposeError> {
    if old < WideExtent::zero() || amount < WideExtent::zero() {
        return Err(invalid());
    }
    old.checked_add(amount)
        .ok_or_else(|| ComposeError::invariant(InvariantId::InlineReservationOverflow))
}

fn unit_body(
    input: &LinePreparation<'_>,
    body: &RenderedLineBody,
    owner: &Range<usize>,
) -> Result<RubyBodyInterval, ComposeError> {
    let mut hull: Option<RubyBodyInterval> = None;
    for (placement, inline) in body.placed.clusters.iter().zip(&body.placed.exact_inline) {
        let PlacementOrigin::Cluster(member) = placement.origin else {
            continue;
        };
        if !owner.contains(&member) {
            continue;
        }
        let interval = RubyBodyInterval {
            start: *inline,
            end: inline.advanced_by(WideExtent::from_extent(
                source_member_body_advance(input.paragraph, member).ok_or_else(invalid)?,
            )),
        };
        hull = Some(hull.map_or(interval, |old| old.include(interval)));
    }
    hull.ok_or_else(invalid)
}

fn retained_space(nominal: i32, gap: WideExtent<Inline>) -> InlineExtent {
    InlineExtent::from_units(nominal.max(0)).min(gap.max(WideExtent::zero()).narrow())
}

fn leading_bound(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    boundary: &SpanBoundary<'_>,
) -> Result<RubyEdgeBound, ComposeError> {
    let SpanBoundary {
        owner,
        base,
        em,
        alignment,
    } = *boundary;
    let Some(before) = owner
        .start
        .checked_sub(1)
        .filter(|before| *before >= input.context.start)
    else {
        let cap = if input.context.index == 0
            && input.style.ruby_overhang_indent() == RubyOverhangIndent::Permitted
        {
            i64::from(line_head_indent(
                input.paragraph,
                input.style,
                input.context,
            ))
            .max(0)
            .min(i64::from(em.units().max(0_i32)))
        } else {
            0
        };
        return Ok(RubyEdgeBound {
            limit: indent(input)
                .advanced_by(WideExtent::from_wide(alignment))
                .retreated_by(WideExtent::from_wide(cap)),
            allowance: WideExtent::from_wide(cap).narrow(),
        });
    };
    let previous = unit_body(input, &pass.body, &member_owner(input, before)?)?;
    let space = retained_space(
        ordinary_boundary_space_after_with_style(input.paragraph, input.style, before),
        previous
            .end
            .extent_to(base.start)
            .clamped_sub(pass.clearance_after(input, before)?),
    );
    let allowance = ruby_neighbor_overhang_with_space(
        input.paragraph,
        input.style,
        &RubyNeighborRequest {
            ordinal: before,
            side: RubySide::Leading,
            em,
            space: Some(space),
        },
    );
    Ok(RubyEdgeBound {
        limit: previous
            .end
            .advanced_by(WideExtent::from_extent(space))
            .retreated_by(WideExtent::from_extent(allowance)),
        allowance,
    })
}

fn trailing_bound(
    input: &LinePreparation<'_>,
    pass: &JointPass,
    boundary: &SpanBoundary<'_>,
) -> Result<RubyEdgeBound, ComposeError> {
    let SpanBoundary {
        owner,
        base,
        em,
        alignment,
    } = *boundary;
    if owner.end == input.context.end {
        return Ok(RubyEdgeBound {
            limit: WideOffset::from_wide(alignment).advanced_by(WideExtent::from_wide(
                occupied_width(input, &pass.body, alignment),
            )),
            allowance: InlineExtent::zero(),
        });
    }
    let next = unit_body(input, &pass.body, &member_owner(input, owner.end)?)?;
    let before = owner.end.checked_sub(1).ok_or_else(invalid)?;
    let space = retained_space(
        ordinary_boundary_space_after_with_style(input.paragraph, input.style, before),
        base.end
            .extent_to(next.start)
            .clamped_sub(pass.clearance_after(input, before)?),
    );
    let allowance = ruby_neighbor_overhang_with_space(
        input.paragraph,
        input.style,
        &RubyNeighborRequest {
            ordinal: owner.end,
            side: RubySide::Trailing,
            em,
            space: Some(space),
        },
    );
    Ok(RubyEdgeBound {
        limit: next
            .start
            .retreated_by(WideExtent::from_extent(space))
            .advanced_by(WideExtent::from_extent(allowance)),
        allowance,
    })
}

fn occupied_width(input: &LinePreparation<'_>, body: &RenderedLineBody, alignment: i64) -> i64 {
    let occupied = WideOffset::from_wide(alignment)
        .extent_to(body.cursor)
        .units();
    line_width(
        occupied,
        hanging_amount(
            super::ParagraphInput {
                paragraph: input.paragraph,
                style: input.style,
            },
            input.context.end,
            occupied,
            i64::from(input.paragraph.line_extent_units()),
        ),
    )
}

fn indent(input: &LinePreparation<'_>) -> WideOffset<Inline> {
    WideOffset::from_wide(i64::from(line_head_indent(
        input.paragraph,
        input.style,
        input.context,
    )))
}

const fn invalid() -> ComposeError {
    ComposeError::invariant(InvariantId::ClusterSourceInvalid)
}

#[cfg(test)]
mod tests {
    use super::{
        ComposeError, InvariantId, PressureSite, Repair, Vec, WideExtent, join_repairs, vec,
    };

    #[test]
    fn mono_ruby_requires_both_neighbors_on_the_line() {
        use super::mono_with_neighbors;

        assert_eq!(mono_with_neighbors(&(2..3), 1, 4), Some(1..4));
        assert_eq!(mono_with_neighbors(&(2..3), 2, 4), None);
        assert_eq!(mono_with_neighbors(&(2..3), 1, 3), None);
        assert_eq!(mono_with_neighbors(&(2..4), 1, 5), None);
        assert_eq!(mono_with_neighbors(&(0..1), 0, 2), None);
        assert_eq!(
            mono_with_neighbors(&((usize::MAX - 1)..usize::MAX), 0, usize::MAX),
            None
        );
    }

    const fn request(site: PressureSite, amount: i64) -> Repair {
        Repair {
            site,
            amount: WideExtent::from_wide(amount),
        }
    }

    #[test]
    fn positive_repairs_share_the_input_buffer_in_site_order() {
        let head = PressureSite::After { head: 2, tail: 5 };
        let same_head = PressureSite::After { head: 2, tail: 7 };
        let same_tail = PressureSite::After { head: 3, tail: 5 };
        let input = vec![
            request(same_tail, 4),
            request(head, 2),
            request(PressureSite::Leading, 0),
            request(same_head, 1),
            request(head, i64::MAX),
            request(PressureSite::Leading, 3),
            request(same_head, 0),
            request(head, 9),
        ];
        let address = input.as_ptr();
        let capacity = input.capacity();
        let joined: Vec<Repair> = join_repairs(input).expect("nonnegative repairs");
        assert_eq!(joined.as_ptr(), address);
        assert_eq!(joined.capacity(), capacity);
        let actual = joined
            .iter()
            .map(|repair| (repair.site, repair.amount.units()));
        assert!(actual.eq([
            (PressureSite::Leading, 3),
            (head, i64::MAX),
            (same_head, 1),
            (same_tail, 4)
        ]));
    }

    #[test]
    fn ordered_maxima_match_independent_site_scans_for_every_triple() {
        let sites = [
            PressureSite::Leading,
            PressureSite::After { head: 2, tail: 5 },
            PressureSite::After { head: 2, tail: 7 },
            PressureSite::After { head: 3, tail: 5 },
        ];
        let requests = || {
            sites.into_iter().flat_map(|site| {
                [0, 1, 2, i64::MAX]
                    .into_iter()
                    .map(move |amount| (site, amount))
            })
        };
        for first in requests() {
            for second in requests() {
                for third in requests() {
                    let demands = [first, second, third];
                    let input = demands.map(|(site, amount)| request(site, amount));
                    let joined = join_repairs(Vec::from(input)).expect("nonnegative demands");
                    let expected = sites.into_iter().filter_map(|site| {
                        demands
                            .into_iter()
                            .filter(|&(key, amount)| key == site && amount > 0)
                            .max_by_key(|&(_, amount)| amount)
                    });
                    let actual = joined
                        .iter()
                        .map(|repair| (repair.site, repair.amount.units()));
                    assert!(actual.eq(expected));
                }
            }
        }
    }

    #[test]
    fn a_negative_repair_never_disappears_behind_a_positive_request() {
        let site = PressureSite::After { head: 0, tail: 1 };
        for index in 0..=3 {
            let mut requests = vec![
                request(site, 1),
                request(PressureSite::Leading, 2),
                request(site, 4),
            ];
            requests.insert(index, request(site, i64::MIN));
            assert!(matches!(
                join_repairs(requests),
                Err(ComposeError::Invariant(InvariantId::ClusterSourceInvalid))
            ));
        }
    }

    #[test]
    fn zero_requests_never_create_pressure_sites() {
        let empty = join_repairs(Vec::new()).expect("empty repairs");
        assert!(empty.is_empty());
        let zero = join_repairs(vec![
            request(PressureSite::Leading, 0),
            request(PressureSite::After { head: 1, tail: 2 }, 0),
        ])
        .expect("zero repairs");
        assert!(zero.is_empty());
    }
}
