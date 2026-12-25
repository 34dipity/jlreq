// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::vec::Vec;
use core::ops::Range;

use crate::arith::{
    clamped_metric_difference, clamped_metric_sum, clamped_wide_difference, clamped_wide_sum,
};
use crate::axis::{BlockExtent, Inline, InlineExtent, WideExtent, WideOffset};
use crate::construct::{ConstructKind, Ruby, RubyKind, is_math_symbol, is_math_token};
use crate::model::{ClusterRole, Frame, WritingMode};
use crate::paragraph::Paragraph;
use crate::style::{
    AmbiguousContext, GroupRubyDistribution, GroupedNumeralQualification, JukugoRubyLayout,
    Remainder, RubyAlignment, RubyOverhangIndent, RubyOverhangKana, SentenceMedialDividingMark,
    Style, UnlistedCodePoint,
};

use super::adjustment::{
    ParallelUnit, effective_cluster_advance_on_line_without_ruby, effective_cluster_body_advance,
    parallel_unit_containing, parallel_unit_range, source_member_body_advance,
};
use super::composition::{FuriwakeBodyInput, LineContext, LineInput, ParagraphInput};
use super::distribution::{RemainderRule, proportional_distribution};
use super::placement::{
    PlacedBody, annotation_cluster_count, clamp_i32, line_head_indent, proportional_shares,
};
use super::search::{
    cluster_index_at_or_after, formula_cluster_range, furiwake_cluster_range,
    tate_chu_yoko_cluster_range, warichu_cluster_range,
};
use super::special::{
    ConstructPlacement, furiwake_segment, half_inline_size, is_closing_bracket, is_comma,
    is_full_stop, is_middle_dot, is_opening_bracket, place_furiwake_segment,
    place_tate_chu_yoko_group, place_warichu_segment, quarter_inline_size,
    single_cluster_character, warichu_segment,
};

#[cfg(kani)]
mod kani_laws;

mod member;

pub(super) use member::MemberRefusal;

#[cfg(test)]
mod source_tests;

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

#[derive(Debug, Clone)]
pub(super) struct RubyOverhang {
    pub(super) base: Range<usize>,
    pub(super) leading: i32,
    pub(super) trailing: i32,
    pub(super) ruby_em: i32,
}

#[derive(Debug, Clone)]
pub(super) struct GroupRubyBasePlan {
    pub(super) base: Range<usize>,
    pub(super) leading: i32,
    pub(super) trailing: i32,
    gaps_after: Vec<(usize, i32)>,
}

impl GroupRubyBasePlan {
    pub(super) fn gap_after(&self, ordinal: usize) -> i32 {
        self.gaps_after
            .iter()
            .find_map(|(boundary, gap)| (*boundary == ordinal).then_some(*gap))
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
pub(super) struct PhoneticJukugoRun {
    pub(super) base: Range<usize>,
    pub(super) base_source: Range<usize>,
    pub(super) annotation: Range<usize>,
    pub(super) base_start: i64,
    pub(super) base_end: i64,
    pub(super) annotation_start: i64,
    pub(super) annotation_width: i64,
    pub(super) ruby_em: i32,
    pub(super) annotation_count: usize,
}

#[derive(Debug, Clone)]
pub(super) struct PhoneticJukugoPlan {
    pub(super) runs: Vec<PhoneticJukugoRun>,
    pub(super) leading_gap: i32,
    gaps_after: Vec<(usize, i32)>,
}

/// How far the first or the last reading of a compound reaches out of it, and the part that may lie over the neighbor itself.
struct OuterReach {
    reach: i32,
    over_neighbor: i32,
}

impl PhoneticJukugoPlan {
    pub(super) fn gap_after(&self, ordinal: usize) -> i32 {
        self.gaps_after
            .iter()
            .find_map(|(boundary, gap)| (*boundary == ordinal).then_some(*gap))
            .unwrap_or(0)
    }

    /// The reach of a first reading after `before`, and the reach of a last reading before `next`.
    fn outer_reaches(
        &self,
        paragraph: &Paragraph,
        before: usize,
        next: usize,
    ) -> [Option<OuterReach>; 2] {
        let first = self.runs.first().filter(|run| run.base.start == next);
        let last = self.runs.last().filter(|run| run.base.end == next);
        [
            first.map(|run| OuterReach {
                reach: clamp_i32(clamped_wide_difference(0, run.annotation_start)),
                over_neighbor: ruby_overhang_over(
                    paragraph,
                    before,
                    RubySide::Leading,
                    run.ruby_em,
                ),
            }),
            last.map(|run| {
                let reading_end = clamped_wide_sum(run.annotation_start, run.annotation_width);
                let base_end = clamped_wide_sum(run.base_end, i64::from(self.gap_after(before)));
                let side = RubySide::Trailing;
                OuterReach {
                    reach: clamp_i32(clamped_wide_difference(reading_end, base_end)),
                    over_neighbor: ruby_overhang_over(paragraph, next, side, run.ruby_em),
                }
            }),
        ]
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PhoneticEdges {
    pub(super) line: LineContext,
    pub(super) leading_allowance: i32,
    pub(super) trailing_allowance: i32,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum RubySide {
    Leading,
    Trailing,
}

#[cfg(test)]
pub(super) fn visit_ruby_spans(
    paragraph: &Paragraph,
    style: &Style,
    mut visit: impl FnMut(&Ruby, Range<usize>, Range<usize>),
) {
    for construct in &paragraph.constructs {
        let ConstructKind::Ruby(ruby) = construct.structure() else {
            continue;
        };
        let observed: Result<(), core::convert::Infallible> =
            visit_ruby_spans_for(paragraph, style, ruby, |ruby, base, reading| {
                visit(ruby, base, reading);
                Ok(())
            });
        match observed {
            Ok(()) => {},
            Err(never) => match never {},
        }
    }
}

fn visit_ruby_spans_for<E>(
    paragraph: &Paragraph,
    style: &Style,
    ruby: &Ruby,
    mut visit: impl FnMut(&Ruby, Range<usize>, Range<usize>) -> Result<(), E>,
) -> Result<(), E> {
    match ruby.kind() {
        RubyKind::Group => visit(ruby, ruby.base(), 0..ruby.annotation().source().len())?,
        RubyKind::Mono => {
            for run in ruby.runs() {
                visit(ruby, run.base(), run.annotation())?;
            }
        },
        RubyKind::Jukugo => {
            if uses_actual_phonetic_placement(paragraph, style, ruby) {
                return Ok(());
            }
            let per_base = short_jukugo_readings(ruby);
            if per_base {
                for run in ruby.runs() {
                    visit(ruby, run.base(), run.annotation())?;
                }
            } else {
                visit(ruby, ruby.base(), 0..ruby.annotation().source().len())?;
            }
        },
    }
    Ok(())
}

pub(super) fn visit_ruby_spans_overlapping<E>(
    input: ParagraphInput<'_>,
    start: usize,
    end: usize,
    mut visit: impl FnMut(&Ruby, Range<usize>, Range<usize>) -> Result<(), E>,
) -> Result<(), E> {
    let ParagraphInput { paragraph, style } = input;

    let mut outcome = Ok(());
    paragraph.visit_constructs_overlapping(start, end, |_, construct| {
        if let ConstructKind::Ruby(ruby) = construct.structure() {
            if outcome.is_ok() {
                outcome = visit_ruby_spans_for(paragraph, style, ruby, &mut visit);
            }
        }
    });
    outcome
}

fn visit_rubies_overlapping(
    paragraph: &Paragraph,
    start: usize,
    end: usize,
    mut visit: impl FnMut(&Ruby),
) {
    paragraph.visit_constructs_overlapping(start, end, |_, construct| {
        if let ConstructKind::Ruby(ruby) = construct.structure() {
            visit(ruby);
        }
    });
}

pub(super) fn phonetic_jukugo_plan(
    input: LineInput<'_>,
    ruby: &Ruby,
) -> Option<PhoneticJukugoPlan> {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let LineContext {
        start: line_start,
        end: line_end,
        index: line_index,
    } = context;

    if !uses_actual_phonetic_placement(paragraph, style, ruby) {
        return None;
    }

    let mut runs = Vec::new();
    for run in ruby.runs() {
        let base = cluster_index_at_or_after(paragraph, run.base().start)
            ..cluster_index_at_or_after(paragraph, run.base().end);
        if base.start < line_start || base.end > line_end {
            continue;
        }
        let (annotation_count, annotation_width, ruby_em) =
            ruby_annotation_metrics(ruby.annotation(), &run.annotation());
        let base_width = ruby_base_width(paragraph, style, &base, &(line_start..line_end))?;
        runs.push(PhoneticJukugoRun {
            base,
            base_source: run.base(),
            annotation: run.annotation(),
            base_start: 0,
            base_end: base_width,
            annotation_start: 0,
            annotation_width,
            ruby_em,
            annotation_count,
        });
    }
    let (first, last) = (runs.first()?, runs.last()?);
    let leading_allowance = if first.base.start == line_start {
        if line_index == 0 && style.ruby_overhang_indent() == RubyOverhangIndent::Permitted {
            line_head_indent(paragraph, style, context).min(first.ruby_em)
        } else {
            0_i32
        }
    } else {
        ruby_neighbor_overhang_allowance(
            ParagraphInput { paragraph, style },
            first.base.start.checked_sub(1)?,
            RubySide::Leading,
            first.ruby_em,
        )
    };
    let trailing_allowance = if last.base.end == line_end {
        0_i32
    } else {
        ruby_neighbor_overhang_allowance(
            ParagraphInput { paragraph, style },
            last.base.end,
            RubySide::Trailing,
            last.ruby_em,
        )
    };
    let edges = PhoneticEdges {
        line: context,
        leading_allowance,
        trailing_allowance,
    };
    let maximum_expansion = runs.iter().fold(0_i64, |sum, run| {
        let base_width = clamped_wide_difference(run.base_end, run.base_start);
        clamped_wide_sum(
            sum,
            clamped_wide_difference(run.annotation_width, base_width).max(0),
        )
    });

    search_phonetic_expansion(maximum_expansion, |expansion| {
        build_phonetic_jukugo_plan(ParagraphInput { paragraph, style }, &runs, expansion, edges)
    })
}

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

pub(super) fn build_phonetic_jukugo_plan(
    settings: ParagraphInput<'_>,
    raw_runs: &[PhoneticJukugoRun],
    expansion: i64,
    edges: PhoneticEdges,
) -> Option<PhoneticJukugoPlan> {
    let ParagraphInput { paragraph, style } = settings;

    let input = PhoneticBuildInput {
        paragraph,
        style,
        raw_runs,
        expansion,
        edges,
    };
    let (before, after) = split_phonetic_expansion(&input)?;
    let (leading_gap, gaps_after) = collect_phonetic_gaps(&input, &before, &after)?;
    let mut runs = raw_phonetic_bases(&input, leading_gap, &gaps_after)?;
    let limits = legacy_phonetic_limits(&runs, &before, &after, edges)?;
    let actual: Vec<_> = runs.iter().map(PhoneticActualRun::from_legacy).collect();
    let Ok(PhoneticPlacement::Ready(starts)) = place_phonetic_readings(&PhoneticPlacementInput {
        runs: &actual,
        limits: &limits,
    }) else {
        return None;
    };
    for (run, start) in runs.iter_mut().zip(starts) {
        run.annotation_start = WideOffset::zero().extent_to(start).units();
    }
    Some(PhoneticJukugoPlan {
        runs,
        leading_gap: clamp_i32(leading_gap),
        gaps_after: gaps_after
            .into_iter()
            .map(|(ordinal, gap)| (ordinal, clamp_i32(gap)))
            .collect(),
    })
}

struct PhoneticBuildInput<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    raw_runs: &'a [PhoneticJukugoRun],
    expansion: i64,
    edges: PhoneticEdges,
}

const PHONETIC_HALF_DIVISOR: i64 = 2;

fn split_phonetic_expansion(input: &PhoneticBuildInput<'_>) -> Option<(Vec<i64>, Vec<i64>)> {
    let assigned =
        apportion_phonetic_expansion(input.raw_runs, input.expansion, input.style.remainder());
    let mut before = alloc::vec![0_i64; input.raw_runs.len()];
    let mut after = alloc::vec![0_i64; input.raw_runs.len()];
    for (index, (run, amount)) in input.raw_runs.iter().zip(assigned).enumerate() {
        if amount == 0 {
            continue;
        }
        let before = before.get_mut(index)?;
        let after = after.get_mut(index)?;
        if run.base.start == input.edges.line.start && run.base.end != input.edges.line.end {
            *after = amount;
        } else if run.base.end == input.edges.line.end && run.base.start != input.edges.line.start {
            *before = amount;
        } else {
            let half = amount.checked_div(PHONETIC_HALF_DIVISOR)?;
            let odd = amount.checked_rem(PHONETIC_HALF_DIVISOR)?;
            let rounded = half.checked_add(odd)?;
            match input.style.remainder() {
                Remainder::Leading => {
                    *before = rounded;
                    *after = half;
                },
                Remainder::Trailing => {
                    *before = half;
                    *after = rounded;
                },
            }
        }
    }
    Some((before, after))
}

fn collect_phonetic_gaps(
    input: &PhoneticBuildInput<'_>,
    before: &[i64],
    after: &[i64],
) -> Option<(i64, Vec<(usize, i64)>)> {
    let mut leading_gap = 0_i64;
    let mut gaps_after = Vec::<(usize, i64)>::new();
    for (index, run) in input.raw_runs.iter().enumerate() {
        let before = *before.get(index)?;
        let after = *after.get(index)?;
        if before != 0 {
            if run.base.start == input.edges.line.start {
                leading_gap = clamped_wide_sum(leading_gap, before);
            } else {
                add_phonetic_gap(&mut gaps_after, run.base.start.checked_sub(1)?, before);
            }
        }
        if after != 0 {
            add_phonetic_gap(&mut gaps_after, run.base.end.checked_sub(1)?, after);
        }
    }
    Some((leading_gap, gaps_after))
}

fn raw_phonetic_bases(
    input: &PhoneticBuildInput<'_>,
    leading_gap: i64,
    gaps_after: &[(usize, i64)],
) -> Option<Vec<PhoneticJukugoRun>> {
    let paragraph = input.paragraph;
    let first = input.raw_runs.first()?;
    let mut cursor = if first.base.start == input.edges.line.start {
        leading_gap
    } else {
        phonetic_gap_after(gaps_after, first.base.start.checked_sub(1)?)
    };
    let mut runs = Vec::with_capacity(input.raw_runs.len());
    let mut inter_run_boundary = None;
    for raw in input.raw_runs {
        let context = match ruby_body_context(
            paragraph,
            input.style,
            raw.base.clone(),
            input.edges.line.start..input.edges.line.end,
        ) {
            Ok(context) => context,
            Err(MemberRefusal::InvalidSource) => return None,
        };
        if let Some(boundary) = inter_run_boundary {
            cursor = clamped_wide_sum(
                clamped_wide_sum(cursor, i64::from(boundary_space_after(paragraph, boundary))),
                phonetic_gap_after(gaps_after, boundary),
            );
        }
        let base_start = cursor;
        let mut base_end = base_start;
        for ordinal in raw.base.clone() {
            let retained = match context.retained_member(ordinal) {
                Ok(retained) => retained,
                Err(MemberRefusal::InvalidSource) => return None,
            };
            cursor = member::append_measure(
                WideExtent::from_wide(cursor),
                retained.body,
                InlineExtent::zero(),
            )
            .units();
            base_end = cursor;
            if retained.keeps_boundary {
                cursor = clamped_wide_sum(
                    clamped_wide_sum(cursor, i64::from(boundary_space_after(paragraph, ordinal))),
                    phonetic_gap_after(gaps_after, ordinal),
                );
            }
        }
        inter_run_boundary = Some(raw.base.end.checked_sub(1)?);
        runs.push(PhoneticJukugoRun {
            base: raw.base.clone(),
            base_source: raw.base_source.clone(),
            annotation: raw.annotation.clone(),
            base_start,
            base_end,
            annotation_start: 0,
            annotation_width: raw.annotation_width,
            ruby_em: raw.ruby_em,
            annotation_count: raw.annotation_count,
        });
    }
    Some(runs)
}

fn legacy_phonetic_limits(
    runs: &[PhoneticJukugoRun],
    before: &[i64],
    after: &[i64],
    edges: PhoneticEdges,
) -> Option<Vec<PhoneticReadingLimits>> {
    let mut limits = Vec::with_capacity(runs.len());
    for (index, run) in runs.iter().enumerate() {
        let minimum = if index == 0 {
            clamped_wide_difference(
                clamped_wide_difference(run.base_start, *before.get(index)?),
                i64::from(edges.leading_allowance),
            )
        } else {
            clamped_wide_difference(
                runs.get(index.checked_sub(1)?)?.base_end,
                i64::from(run.ruby_em),
            )
        };
        let maximum_end = if index.checked_add(1)? == runs.len() {
            clamped_wide_sum(
                clamped_wide_sum(run.base_end, *after.get(index)?),
                i64::from(edges.trailing_allowance),
            )
        } else {
            clamped_wide_sum(
                runs.get(index.checked_add(1)?)?.base_start,
                i64::from(run.ruby_em),
            )
        };
        limits.push(PhoneticReadingLimits {
            minimum: WideOffset::from_wide(minimum),
            maximum_end: WideOffset::from_wide(maximum_end),
        });
    }
    Some(limits)
}

pub(super) struct PhoneticActualRun {
    pub(super) source: Range<usize>,
    pub(super) body: RubyBodyInterval,
    pub(super) reading_width: WideExtent<Inline>,
}

impl PhoneticActualRun {
    fn from_legacy(run: &PhoneticJukugoRun) -> Self {
        Self {
            source: run.base.clone(),
            body: RubyBodyInterval {
                start: WideOffset::from_wide(run.base_start),
                end: WideOffset::from_wide(run.base_end),
            },
            reading_width: WideExtent::from_wide(run.annotation_width),
        }
    }
}

pub(super) struct PhoneticReadingLimits {
    pub(super) minimum: WideOffset<Inline>,
    pub(super) maximum_end: WideOffset<Inline>,
}

pub(super) struct PhoneticPlacementInput<'a> {
    pub(super) runs: &'a [PhoneticActualRun],
    pub(super) limits: &'a [PhoneticReadingLimits],
}

pub(super) enum PhoneticPlacement {
    Ready(Vec<WideOffset<Inline>>),
    NeedsSpace(PhoneticSpace),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PhoneticRefusalCause {
    RunMinimum,
    PreviousReadingEnd,
    ReadingEnd,
}

pub(super) struct PhoneticSpace {
    pub(super) failed_run: usize,
    pub(super) lower_run: usize,
    pub(super) upper_run: usize,
    pub(super) boundaries: Range<usize>,
    pub(super) lower: WideOffset<Inline>,
    pub(super) upper: WideOffset<Inline>,
    pub(super) deficit: WideExtent<Inline>,
    pub(super) cause: PhoneticRefusalCause,
}

#[derive(Clone, Copy)]
struct PhoneticLatest {
    start: WideOffset<Inline>,
    upper_run: usize,
}

#[derive(Clone, Copy)]
struct PhoneticFailure {
    failed_run: usize,
    lower_run: usize,
    minimum: WideOffset<Inline>,
    cause: PhoneticRefusalCause,
}

fn validate_phonetic_placement(
    input: &PhoneticPlacementInput<'_>,
) -> Result<(), crate::ComposeError> {
    if input.runs.len() != input.limits.len() {
        return Err(phonetic_input_invalid());
    }
    let mut previous_end = None;
    for run in input.runs {
        if run.source.start >= run.source.end
            || previous_end.is_some_and(|end| end > run.source.start)
            || run.body.start > run.body.end
            || run.reading_width < WideExtent::zero()
        {
            return Err(phonetic_input_invalid());
        }
        previous_end = Some(run.source.end);
    }
    Ok(())
}

const fn phonetic_input_invalid() -> crate::ComposeError {
    crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
}

fn phonetic_latest(
    input: &PhoneticPlacementInput<'_>,
) -> Result<Vec<PhoneticLatest>, crate::ComposeError> {
    let mut latest: Vec<_> = input
        .runs
        .iter()
        .zip(input.limits)
        .enumerate()
        .map(|(index, (run, limit))| PhoneticLatest {
            start: limit.maximum_end.retreated_by(run.reading_width),
            upper_run: index,
        })
        .collect();
    for (index, next_index) in (1..latest.len()).enumerate().rev() {
        let next = *latest.get(next_index).ok_or_else(phonetic_input_invalid)?;
        let run = input.runs.get(index).ok_or_else(phonetic_input_invalid)?;
        let current = latest.get_mut(index).ok_or_else(phonetic_input_invalid)?;
        let from_next = next.start.retreated_by(run.reading_width);
        if from_next < current.start {
            current.start = from_next;
            current.upper_run = next.upper_run;
        }
    }
    Ok(latest)
}

fn phonetic_space(
    input: &PhoneticPlacementInput<'_>,
    failure: PhoneticFailure,
    upper: PhoneticLatest,
) -> Result<PhoneticSpace, crate::ComposeError> {
    let first = input
        .runs
        .get(failure.lower_run)
        .ok_or_else(phonetic_input_invalid)?;
    let last = input
        .runs
        .get(upper.upper_run)
        .ok_or_else(phonetic_input_invalid)?;
    let deficit = upper
        .start
        .extent_to(failure.minimum)
        .max(WideExtent::zero());
    if deficit == WideExtent::zero() {
        return Err(phonetic_input_invalid());
    }
    Ok(PhoneticSpace {
        failed_run: failure.failed_run,
        lower_run: failure.lower_run,
        upper_run: upper.upper_run,
        boundaries: first.source.start..last.source.end,
        lower: failure.minimum,
        upper: upper.start,
        deficit,
        cause: failure.cause,
    })
}

pub(super) fn place_phonetic_readings(
    input: &PhoneticPlacementInput<'_>,
) -> Result<PhoneticPlacement, crate::ComposeError> {
    validate_phonetic_placement(input)?;
    let latest = phonetic_latest(input)?;
    for (index, (bound, limit)) in latest.iter().zip(input.limits).enumerate() {
        if bound.start < limit.minimum {
            return Ok(PhoneticPlacement::NeedsSpace(phonetic_space(
                input,
                PhoneticFailure {
                    failed_run: index,
                    lower_run: index,
                    minimum: limit.minimum,
                    cause: PhoneticRefusalCause::RunMinimum,
                },
                *bound,
            )?));
        }
    }
    phonetic_preferred(input, &latest)
}

fn phonetic_preferred(
    input: &PhoneticPlacementInput<'_>,
    latest: &[PhoneticLatest],
) -> Result<PhoneticPlacement, crate::ComposeError> {
    let mut starts = Vec::with_capacity(input.runs.len());
    let mut previous_end: Option<(usize, WideOffset<Inline>)> = None;
    for (index, (run, limit)) in input.runs.iter().zip(input.limits).enumerate() {
        let bound = *latest.get(index).ok_or_else(phonetic_input_invalid)?;
        let (minimum, lower_run, cause) = match previous_end {
            Some((previous, end)) if end > limit.minimum => {
                (end, previous, PhoneticRefusalCause::PreviousReadingEnd)
            },
            Some(_) | None => (limit.minimum, index, PhoneticRefusalCause::RunMinimum),
        };
        let start = run.body.start.max(minimum).min(bound.start);
        if start < minimum {
            return Ok(PhoneticPlacement::NeedsSpace(phonetic_space(
                input,
                PhoneticFailure {
                    failed_run: index,
                    lower_run,
                    minimum,
                    cause,
                },
                bound,
            )?));
        }
        let end = start.advanced_by(run.reading_width);
        if end > limit.maximum_end {
            return Ok(PhoneticPlacement::NeedsSpace(phonetic_space(
                input,
                PhoneticFailure {
                    failed_run: index,
                    lower_run: index,
                    minimum: end,
                    cause: PhoneticRefusalCause::ReadingEnd,
                },
                PhoneticLatest {
                    start: limit.maximum_end,
                    upper_run: index,
                },
            )?));
        }
        starts.push(start);
        previous_end = Some((index, end));
    }
    Ok(PhoneticPlacement::Ready(starts))
}

#[cfg(test)]
#[test]
fn supplied_phonetic_geometry_keeps_each_absolute_run_anchor() -> Result<(), crate::ComposeError> {
    const FIRST_END: i64 = 2;
    const SECOND_START: i64 = 7;
    const SECOND_END: i64 = 8;
    const RUN_COUNT: usize = 2;
    let runs = [
        PhoneticActualRun {
            source: 0..1,
            body: RubyBodyInterval {
                start: WideOffset::from_wide(1),
                end: WideOffset::from_wide(FIRST_END),
            },
            reading_width: WideExtent::from_wide(1),
        },
        PhoneticActualRun {
            source: 1..RUN_COUNT,
            body: RubyBodyInterval {
                start: WideOffset::from_wide(SECOND_START),
                end: WideOffset::from_wide(SECOND_END),
            },
            reading_width: WideExtent::from_wide(1),
        },
    ];
    let [first, second] = &runs;
    let limits = [
        PhoneticReadingLimits {
            minimum: first.body.start,
            maximum_end: first.body.end,
        },
        PhoneticReadingLimits {
            minimum: second.body.start,
            maximum_end: second.body.end,
        },
    ];
    let PhoneticPlacement::Ready(starts) = place_phonetic_readings(&PhoneticPlacementInput {
        runs: &runs,
        limits: &limits,
    })?
    else {
        return Err(phonetic_input_invalid());
    };
    if starts != [first.body.start, second.body.start] {
        return Err(phonetic_input_invalid());
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn supplied_phonetic_geometry_refuses_saturated_end_escape() -> Result<(), crate::ComposeError> {
    let boundary = WideOffset::from_wide(i64::MIN);
    let runs = [PhoneticActualRun {
        source: 0..1,
        body: RubyBodyInterval {
            start: boundary,
            end: boundary,
        },
        reading_width: WideExtent::from_wide(1),
    }];
    let limits = [PhoneticReadingLimits {
        minimum: boundary,
        maximum_end: boundary,
    }];
    let PhoneticPlacement::NeedsSpace(space) = place_phonetic_readings(&PhoneticPlacementInput {
        runs: &runs,
        limits: &limits,
    })?
    else {
        return Err(phonetic_input_invalid());
    };
    if space.cause != PhoneticRefusalCause::ReadingEnd
        || space.deficit != WideExtent::from_wide(1)
        || space.boundaries != (0..1)
    {
        return Err(phonetic_input_invalid());
    }
    Ok(())
}

pub(super) fn apportion_phonetic_expansion(
    runs: &[PhoneticJukugoRun],
    total: i64,
    remainder: Remainder,
) -> Vec<i64> {
    let weights: Vec<i64> = runs.iter().map(phonetic_expansion_weight).collect();
    proportional_distribution(total, &weights, remainder, RemainderRule::PositiveWeights)
}

fn phonetic_expansion_weight(run: &PhoneticJukugoRun) -> i64 {
    if run.annotation_count <= MAXIMUM_INDEPENDENT_JUKUGO_READING {
        0_i64
    } else {
        run.annotation_width.max(1_i64)
    }
}

fn add_phonetic_gap(gaps: &mut Vec<(usize, i64)>, ordinal: usize, amount: i64) {
    if let Some((_, gap)) = gaps.iter_mut().find(|(boundary, _)| *boundary == ordinal) {
        *gap = clamped_wide_sum(*gap, amount);
    } else {
        gaps.push((ordinal, amount));
    }
}

fn phonetic_gap_after(gaps: &[(usize, i64)], ordinal: usize) -> i64 {
    gaps.iter()
        .find_map(|(boundary, gap)| (*boundary == ordinal).then_some(*gap))
        .unwrap_or(0)
}

pub(super) fn ruby_annotation_metrics(
    annotation: &crate::ShapedText,
    range: &Range<usize>,
) -> (usize, i64, i32) {
    annotation
        .clusters()
        .iter()
        .filter(|cluster| {
            let cluster = cluster.range();
            range.start <= cluster.start && cluster.end <= range.end
        })
        .zip(1..=annotation.clusters().len())
        .fold(
            (0_usize, 0_i64, 0_i32),
            |(_, extent, em), (cluster, count)| {
                (
                    count,
                    clamped_wide_sum(extent, i64::from(cluster.advance_units())),
                    em.max(crate::axis::segment_units(
                        cluster
                            .size_override()
                            .unwrap_or_else(|| annotation.size())
                            .inline(),
                    )),
                )
            },
        )
}

#[derive(Clone, Copy)]
pub(super) struct RubyReading<'a> {
    pub(super) text: &'a crate::ShapedText,
    pub(super) range: &'a Range<usize>,
    pub(super) distribution: Option<GroupRubyDistribution>,
}

pub(super) struct RubyReadingPlan {
    pub(super) leading: WideExtent<Inline>,
    pub(super) gaps: Vec<i32>,
    extent: WideExtent<Inline>,
}

enum RubyReadingOffset {
    Centered,
    Leading,
    Distributed(InlineExtent),
}

impl RubyReadingOffset {
    fn apply(self, difference: WideExtent<Inline>) -> WideExtent<Inline> {
        match self {
            Self::Centered => difference.half_trunc(),
            Self::Leading => WideExtent::zero(),
            Self::Distributed(leading) => WideExtent::from_extent(leading),
        }
    }
}

pub(super) fn ruby_reading_plan(
    style: &Style,
    mode: WritingMode,
    reading: RubyReading<'_>,
    base_width: WideExtent<Inline>,
) -> Result<RubyReadingPlan, crate::ComposeError> {
    let (count, measured, _) = ruby_annotation_metrics(reading.text, reading.range);
    let reading_extent = WideExtent::from_wide(measured);
    let surplus = base_width
        .clamped_sub(reading_extent)
        .max(WideExtent::zero());
    let mut gaps = Vec::new();
    let leading = if reading_extent > base_width {
        RubyReadingOffset::Centered.apply(base_width.clamped_sub(reading_extent))
    } else if let Some(distribution) = reading.distribution {
        let ordinary = match distribution {
            GroupRubyDistribution::Jis => RUBY_JIS_INTERNAL_WEIGHT,
            GroupRubyDistribution::Flush => RUBY_FLUSH_INTERNAL_WEIGHT,
        };
        match ruby_spacing_slots(
            reading.text,
            reading.range,
            RubySpacingContext {
                style,
                mode,
                ordinary,
            },
        )? {
            RubySpacingSlots::Solid => RubyReadingOffset::Centered.apply(surplus),
            RubySpacingSlots::Distributable(interior_weights) => {
                let weights = match distribution {
                    GroupRubyDistribution::Jis => {
                        let capacity = count.checked_add(1).ok_or_else(|| {
                            crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
                        })?;
                        let mut weights = Vec::with_capacity(capacity);
                        weights.push(RUBY_EDGE_WEIGHT);
                        weights.extend(interior_weights);
                        weights.push(RUBY_EDGE_WEIGHT);
                        weights
                    },
                    GroupRubyDistribution::Flush => interior_weights,
                };
                let shares = proportional_shares(surplus.units(), &weights, style.remainder());
                match distribution {
                    GroupRubyDistribution::Jis => {
                        let interior = count.checked_sub(1).ok_or_else(|| {
                            crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
                        })?;
                        gaps.extend(shares.iter().skip(1).take(interior));
                        RubyReadingOffset::Distributed(InlineExtent::from_units(
                            shares.first().copied().unwrap_or(0_i32),
                        ))
                        .apply(surplus)
                    },
                    GroupRubyDistribution::Flush => {
                        gaps.extend(shares);
                        RubyReadingOffset::Leading.apply(surplus)
                    },
                }
            },
        }
    } else if mode == WritingMode::VerticalRl && style.ruby_alignment() == RubyAlignment::Katatsuki
    {
        RubyReadingOffset::Leading.apply(surplus)
    } else {
        RubyReadingOffset::Centered.apply(surplus)
    };
    let extent = gaps.iter().fold(reading_extent, |held, gap| {
        held.clamped_add(WideExtent::from_extent(InlineExtent::from_units(*gap)))
    });
    Ok(RubyReadingPlan {
        leading,
        gaps,
        extent,
    })
}

pub(super) fn ruby_base_width(
    paragraph: &Paragraph,
    style: &Style,
    base: &Range<usize>,
    line: &Range<usize>,
) -> Option<i64> {
    Some(
        ruby_base_geometry(paragraph, style, base, line)?
            .body
            .inline_extent()
            .units(),
    )
}

#[derive(Clone, Copy)]
pub(super) struct RubyBodyInterval {
    pub(super) start: WideOffset<Inline>,
    pub(super) end: WideOffset<Inline>,
}

#[derive(Clone, Copy)]
enum SerialOwnerBoundary {
    Interior,
    LineEnd,
    SuppressedHead,
}

impl RubyBodyInterval {
    pub(super) fn include(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    const fn inline_extent(self) -> WideExtent<Inline> {
        self.start.extent_to(self.end)
    }

    const fn clearance_outside(self, owner: Self) -> RubyClearance {
        RubyClearance {
            leading: self.start.extent_to(owner.start).max(WideExtent::zero()),
            trailing: owner.end.extent_to(self.end).max(WideExtent::zero()),
        }
    }

    fn single_serial_owner(self, charge: InlineExtent, boundary: SerialOwnerBoundary) -> Self {
        match boundary {
            SerialOwnerBoundary::Interior => self,
            SerialOwnerBoundary::LineEnd | SerialOwnerBoundary::SuppressedHead => Self {
                start: self.start,
                end: self.start.advanced_by(WideExtent::from_extent(charge)),
            },
        }
    }
}

struct RubyClearance {
    leading: WideExtent<Inline>,
    trailing: WideExtent<Inline>,
}

impl RubyClearance {
    fn preserve_serial_remainder(
        self,
        body: WideExtent<Inline>,
        annotation: WideExtent<Inline>,
        remainder: Remainder,
    ) -> Self {
        let surplus = annotation.clamped_sub(body).max(WideExtent::zero());
        let half = surplus.half_trunc();
        let odd = surplus.clamped_sub(half.clamped_add(half));
        let (leading, trailing) = match remainder {
            Remainder::Leading => (half.clamped_add(odd), half),
            Remainder::Trailing => (half, half.clamped_add(odd)),
        };
        Self {
            leading: self.leading.max(leading),
            trailing: self.trailing.max(trailing),
        }
    }
}

struct RubyBaseGeometry {
    body: RubyBodyInterval,
    owner: RubyBodyInterval,
    charge: Range<usize>,
    topology: RubyBaseTopology,
}

impl RubyBaseGeometry {
    fn serial_projection(
        &self,
        style: &Style,
        mode: WritingMode,
        reading: RubyReading<'_>,
    ) -> Result<RubyClearance, crate::ComposeError> {
        if self.owner.start == self.body.start && self.owner.end == self.body.end {
            return Ok(RubyClearance {
                leading: WideExtent::zero(),
                trailing: WideExtent::zero(),
            });
        }
        let plan = ruby_reading_plan(style, mode, reading, self.body.inline_extent())?;
        let start = self.body.start.advanced_by(plan.leading);
        Ok(RubyBodyInterval {
            start,
            end: start.advanced_by(plan.extent),
        }
        .clearance_outside(self.owner))
    }
}

#[derive(Clone, Copy)]
enum RubyBaseTopology {
    Serial,
    FixedParallel,
}

pub(super) struct RubyBodyContext<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    base: Range<usize>,
    line: Range<usize>,
    topology: RubyBaseTopology,
}

pub(super) fn ruby_body_context<'a>(
    paragraph: &'a Paragraph,
    style: &'a Style,
    base: Range<usize>,
    line: Range<usize>,
) -> Result<RubyBodyContext<'a>, MemberRefusal> {
    if line.end > paragraph.text.clusters().len()
        || !member::source_is_valid(&member::MemberSource {
            base: &base,
            line: &line,
            member: base.start,
        })
    {
        return Err(MemberRefusal::InvalidSource);
    }
    let topology = base_topology(paragraph, &base);
    Ok(RubyBodyContext {
        paragraph,
        style,
        base,
        line,
        topology,
    })
}

impl RubyBodyContext<'_> {
    fn retained_member(&self, ordinal: usize) -> Result<member::RetainedMember, MemberRefusal> {
        let body = source_member_body_advance(self.paragraph, ordinal)
            .ok_or(MemberRefusal::InvalidSource)?;
        member::retain_member(&member::MemberInput {
            source: member::MemberSource {
                base: &self.base,
                line: &self.line,
                member: ordinal,
            },
            body,
            topology: self.topology,
            head_suppressed: sets_nothing_at_a_line_head(self.paragraph, self.style, ordinal),
            terminal_word_space: is_western_word_space(self.paragraph, ordinal),
        })
    }

    pub(super) fn body(&self, ordinal: usize) -> Result<InlineExtent, MemberRefusal> {
        Ok(self.retained_member(ordinal)?.body)
    }

    fn extent(&self) -> Result<WideExtent<Inline>, MemberRefusal> {
        self.base
            .clone()
            .try_fold(WideExtent::zero(), |held, ordinal| {
                let retained = self.retained_member(ordinal)?;
                let boundary = if retained.keeps_boundary {
                    InlineExtent::from_units(boundary_space_after_with_style(
                        self.paragraph,
                        self.style,
                        ordinal,
                    ))
                } else {
                    InlineExtent::zero()
                };
                Ok(member::append_measure(held, retained.body, boundary))
            })
    }
}

impl RubyBaseTopology {
    const fn uses_phonetic_solver(self, kind: RubyKind, policy: JukugoRubyLayout) -> bool {
        matches!(
            (self, kind, policy),
            (Self::Serial, RubyKind::Jukugo, JukugoRubyLayout::Phonetic)
        )
    }

    const fn permits_distribution(self, members: usize) -> bool {
        const MINIMUM_DISTRIBUTABLE_MEMBERS: usize = 2;
        matches!(self, Self::Serial) && members >= MINIMUM_DISTRIBUTABLE_MEMBERS
    }
}

fn ruby_topology(paragraph: &Paragraph, ruby: &Ruby) -> RubyBaseTopology {
    let base = ruby.base();
    let members = cluster_index_at_or_after(paragraph, base.start)
        ..cluster_index_at_or_after(paragraph, base.end);
    base_topology(paragraph, &members)
}

fn base_topology(paragraph: &Paragraph, base: &Range<usize>) -> RubyBaseTopology {
    if base.clone().any(|member| {
        furiwake_cluster_range(paragraph, member).is_some()
            || warichu_cluster_range(paragraph, member).is_some()
            || tate_chu_yoko_cluster_range(paragraph, member).is_some()
    }) {
        RubyBaseTopology::FixedParallel
    } else {
        RubyBaseTopology::Serial
    }
}

/// Section 3.3.7 applies the mono rule to each single base with at most two reading clusters.
pub(super) fn short_jukugo_readings(ruby: &Ruby) -> bool {
    ruby.runs().iter().all(|run| {
        annotation_cluster_count(ruby.annotation(), &run.annotation())
            <= MAXIMUM_INDEPENDENT_JUKUGO_READING
    })
}

pub(super) fn uses_actual_phonetic_placement(
    paragraph: &Paragraph,
    style: &Style,
    ruby: &Ruby,
) -> bool {
    ruby_topology(paragraph, ruby).uses_phonetic_solver(ruby.kind(), style.jukugo_ruby_layout())
        && (!short_jukugo_readings(ruby)
            || ruby.runs().iter().any(|run| {
                let base = run.base();
                cluster_index_at_or_after(paragraph, base.start).checked_add(1)
                    != Some(cluster_index_at_or_after(paragraph, base.end))
            }))
}

struct ParallelRubyBody {
    members: Range<usize>,
    placed: PlacedBody,
    advance: WideExtent<Inline>,
}

impl ParallelRubyBody {
    fn selected_body(
        &self,
        paragraph: &Paragraph,
        base: &Range<usize>,
        origin: WideOffset<Inline>,
    ) -> Option<RubyBodyInterval> {
        if self.placed.clusters.len() != self.members.len()
            || self.placed.exact_inline.len() != self.members.len()
        {
            return None;
        }
        let mut body: Option<RubyBodyInterval> = None;
        for (index, (placement, offset)) in self
            .placed
            .clusters
            .iter()
            .zip(&self.placed.exact_inline)
            .enumerate()
        {
            let crate::PlacementOrigin::Cluster(member) = placement.origin else {
                return None;
            };
            if self.members.start.checked_add(index) != Some(member) {
                return None;
            }
            let start = origin.advanced_by(WideOffset::zero().extent_to(*offset));
            let interval = RubyBodyInterval {
                start,
                end: start.advanced_by(WideExtent::from_extent(source_member_body_advance(
                    paragraph, member,
                )?)),
            };
            if base.contains(&member) {
                body = Some(body.map_or(interval, |held| held.include(interval)));
            }
        }
        body
    }
}

fn parallel_ruby_body(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
    line: &Range<usize>,
) -> Result<Option<ParallelRubyBody>, crate::ComposeError> {
    let mut placed = PlacedBody::default();
    let Some(unit) = parallel_unit_containing(paragraph, ordinal, line)? else {
        return Ok(None);
    };
    let (members, advance) = if let ParallelUnit::Furiwake {
        source: members,
        columns,
        gap,
        ..
    } = unit
    {
        let segment = furiwake_segment(
            paragraph,
            FuriwakeBodyInput {
                source: members,
                columns,
                line_gap: gap,
            },
            line.end,
        );
        place_furiwake_segment(
            ConstructPlacement {
                paragraph,
                inline: WideOffset::zero(),
                line_extent: BlockExtent::zero(),
            },
            &segment,
            &mut placed,
        )?;
        (segment.range, WideExtent::from_extent(segment.advance))
    } else if let ParallelUnit::Warichu {
        source: members, ..
    } = unit
    {
        let segment = warichu_segment(paragraph, style, members, line.clone());
        place_warichu_segment(
            ConstructPlacement {
                paragraph,
                inline: WideOffset::zero(),
                line_extent: BlockExtent::zero(),
            },
            &segment,
            &mut placed,
        )?;
        (segment.range, WideExtent::from_extent(segment.advance))
    } else if let ParallelUnit::TateChuYoko(members) = unit {
        place_tate_chu_yoko_group(
            ConstructPlacement {
                paragraph,
                inline: WideOffset::zero(),
                line_extent: BlockExtent::zero(),
            },
            members.clone(),
            BlockExtent::zero(),
            &mut placed,
        )?;
        let advance =
            InlineExtent::from_units(effective_cluster_body_advance(paragraph, members.start))
                .clamped_add(InlineExtent::from_units(boundary_space_after(
                    paragraph,
                    members.start,
                )));
        (members, WideExtent::from_extent(advance))
    } else {
        return Ok(None);
    };
    Ok(Some(ParallelRubyBody {
        members,
        placed,
        advance,
    }))
}

fn ruby_base_geometry(
    paragraph: &Paragraph,
    style: &Style,
    base: &Range<usize>,
    line: &Range<usize>,
) -> Option<RubyBaseGeometry> {
    if base.is_empty()
        || base.start < line.start
        || base.end > line.end
        || line.end > paragraph.text.clusters().len()
    {
        return None;
    }
    if matches!(base_topology(paragraph, base), RubyBaseTopology::Serial) {
        return serial_ruby_base_geometry(paragraph, style, base, line);
    }
    let mut body: Option<RubyBodyInterval> = None;
    let mut owner: Option<RubyBodyInterval> = None;
    let mut charge = base.clone();
    let mut cursor = WideOffset::zero();
    let mut ordinal = base.start;
    while ordinal < base.end {
        let selected = match parallel_ruby_body(paragraph, style, ordinal, line) {
            Ok(selected) => selected,
            Err(_) => return None,
        };
        if let Some(group) = selected {
            if !group.members.contains(&ordinal) {
                return None;
            }
            charge.start = charge.start.min(group.members.start);
            charge.end = charge.end.max(group.members.end);
            let interval = RubyBodyInterval {
                start: cursor,
                end: cursor.advanced_by(group.advance),
            };
            owner = Some(owner.map_or(interval, |held| held.include(interval)));
            let member_body = group.selected_body(paragraph, base, cursor)?;
            body = Some(body.map_or(member_body, |held| held.include(member_body)));
            cursor = cursor.advanced_by(group.advance);
            ordinal = group.members.end;
        } else {
            let interval = RubyBodyInterval {
                start: cursor,
                end: cursor.advanced_by(WideExtent::from_extent(source_member_body_advance(
                    paragraph, ordinal,
                )?)),
            };
            owner = Some(owner.map_or(interval, |held| held.include(interval)));
            body = Some(body.map_or(interval, |held| held.include(interval)));
            cursor = interval
                .end
                .advanced_by(WideExtent::from_extent(InlineExtent::from_units(
                    boundary_space_after_with_style(paragraph, style, ordinal),
                )));
            ordinal = ordinal.checked_add(1)?;
        }
    }
    Some(RubyBaseGeometry {
        body: body?,
        owner: owner?,
        charge,
        topology: RubyBaseTopology::FixedParallel,
    })
}

fn serial_ruby_base_geometry(
    paragraph: &Paragraph,
    style: &Style,
    base: &Range<usize>,
    line: &Range<usize>,
) -> Option<RubyBaseGeometry> {
    let body_extent = match serial_ruby_base_width(paragraph, style, base, line) {
        Ok(extent) => extent,
        Err(MemberRefusal::InvalidSource) => return None,
    };
    let body = RubyBodyInterval {
        start: WideOffset::zero(),
        end: WideOffset::zero().advanced_by(body_extent),
    };
    let owner = if base.end.checked_sub(base.start) == Some(1) {
        let boundary = if base.end == line.end {
            SerialOwnerBoundary::LineEnd
        } else if base.start == line.start
            && sets_nothing_at_a_line_head(paragraph, style, base.start)
        {
            SerialOwnerBoundary::SuppressedHead
        } else {
            SerialOwnerBoundary::Interior
        };
        body.single_serial_owner(
            InlineExtent::from_units(effective_cluster_advance_on_line_without_ruby(
                paragraph, style, base.start, line,
            )),
            boundary,
        )
    } else {
        body
    };
    Some(RubyBaseGeometry {
        body,
        owner,
        charge: base.clone(),
        topology: RubyBaseTopology::Serial,
    })
}

fn serial_ruby_base_width(
    paragraph: &Paragraph,
    style: &Style,
    base: &Range<usize>,
    line: &Range<usize>,
) -> Result<WideExtent<Inline>, MemberRefusal> {
    ruby_body_context(paragraph, style, base.clone(), line.clone())?.extent()
}

const GROUPED_NUMERAL_CLASS: u8 = 24;
const MAXIMUM_INDEPENDENT_JUKUGO_READING: usize = 2;
pub(super) const RUBY_EDGE_WEIGHT: i32 = 1;
pub(super) const RUBY_JIS_INTERNAL_WEIGHT: i32 = 2;
pub(super) const RUBY_FLUSH_INTERNAL_WEIGHT: i32 = 1;

pub(super) enum RubySpacingSlots {
    Solid,
    Distributable(Vec<i32>),
}

#[derive(Clone, Copy)]
pub(super) struct RubySpacingContext<'a> {
    pub(super) style: &'a Style,
    pub(super) mode: WritingMode,
    pub(super) ordinary: i32,
}

#[derive(Clone, Copy)]
struct SourceBoundaries {
    start: bool,
    end: bool,
}

const fn ruby_source_range_is_valid(
    range: &Range<usize>,
    source_bytes: usize,
    boundaries: SourceBoundaries,
) -> bool {
    if range.start >= range.end {
        return false;
    }
    if range.end > source_bytes {
        return false;
    }
    boundaries.start && boundaries.end
}

fn ruby_cluster_source(
    text: &crate::ShapedText,
    range: Range<usize>,
) -> Result<&str, crate::ComposeError> {
    let source = text.source();
    let refuse = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    if !ruby_source_range_is_valid(
        &range,
        source.len(),
        SourceBoundaries {
            start: source.is_char_boundary(range.start),
            end: source.is_char_boundary(range.end),
        },
    ) {
        return Err(refuse());
    }
    source.get(range).ok_or_else(refuse)
}

pub(super) fn validate_ruby_sources(paragraph: &Paragraph) -> Result<(), crate::ComposeError> {
    for cluster in paragraph.text.clusters() {
        ruby_cluster_source(&paragraph.text, cluster.range())?;
    }
    for construct in &paragraph.constructs {
        if let ConstructKind::Ruby(ruby) = construct.structure() {
            for cluster in ruby.annotation().clusters() {
                ruby_cluster_source(ruby.annotation(), cluster.range())?;
            }
        }
    }
    Ok(())
}

const fn solid_ruby_member(class: u8) -> bool {
    class == crate::spec::WESTERN_CHARACTER || class == GROUPED_NUMERAL_CLASS
}

pub(super) fn ruby_internal_weight(before: u8, after: u8, ordinary: i32) -> i32 {
    if before == after && solid_ruby_member(before) {
        0
    } else {
        ordinary.max(0)
    }
}

pub(super) fn ruby_spacing_slots(
    text: &crate::ShapedText,
    range: &Range<usize>,
    context: RubySpacingContext<'_>,
) -> Result<RubySpacingSlots, crate::ComposeError> {
    ruby_spacing_slots_by(text, range, context, crate::spec::class_of)
}

fn ruby_spacing_slots_by(
    text: &crate::ShapedText,
    range: &Range<usize>,
    context: RubySpacingContext<'_>,
    mut classify: impl FnMut(&str, crate::spec::Classification) -> u8,
) -> Result<RubySpacingSlots, crate::ComposeError> {
    let RubySpacingContext {
        style,
        mode,
        ordinary,
    } = context;
    let mut previous = None;
    let mut solid = true;
    let mut weights = Vec::new();
    for cluster in text.clusters().iter().filter(|cluster| {
        let cluster = cluster.range();
        range.start <= cluster.start && cluster.end <= range.end
    }) {
        let class = classify(
            ruby_cluster_source(text, cluster.range())?,
            crate::spec::Classification {
                frame: cluster.frame_override().unwrap_or_else(|| text.frame()),
                role: None,
                writing_mode: mode,
                unlisted: style.unlisted_code_point(),
                ambiguous: style.ambiguous_context(),
                grouped: style.grouped_numeral_qualification(),
            },
        );
        solid &= solid_ruby_member(class);
        if let Some(before) = previous {
            weights.push(ruby_internal_weight(before, class, ordinary));
        }
        previous = Some(class);
    }
    if previous.is_some() && solid && weights.iter().all(|weight| *weight == 0_i32) {
        Ok(RubySpacingSlots::Solid)
    } else {
        Ok(RubySpacingSlots::Distributable(weights))
    }
}

pub(super) struct BaseDistributionInput<'a> {
    pub(super) base_range: &'a Range<usize>,
    pub(super) annotation: &'a crate::ShapedText,
    pub(super) annotation_range: &'a Range<usize>,
    pub(super) distribution: GroupRubyDistribution,
    pub(super) body_extent: WideExtent<Inline>,
}

pub(super) struct BaseDistributionOnLine<'a> {
    pub(super) base_range: &'a Range<usize>,
    pub(super) annotation: &'a crate::ShapedText,
    pub(super) annotation_range: &'a Range<usize>,
    pub(super) distribution: GroupRubyDistribution,
    pub(super) line: &'a Range<usize>,
}

pub(super) struct GroupRubyOnLine<'a> {
    pub(super) ruby: &'a Ruby,
    pub(super) base: &'a Range<usize>,
    pub(super) annotation: &'a Range<usize>,
    pub(super) line: &'a Range<usize>,
}

fn base_members(
    text: &crate::ShapedText,
    range: &Range<usize>,
) -> Result<Range<usize>, crate::ComposeError> {
    let ordinal = |byte| {
        text.cluster_ordinal(byte)
            .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))
    };
    Ok(ordinal(range.start)?..ordinal(range.end)?)
}

pub(super) fn base_distribution_plan_on_line(
    paragraph: &Paragraph,
    style: &Style,
    input: &BaseDistributionOnLine<'_>,
) -> Result<Option<GroupRubyBasePlan>, crate::ComposeError> {
    let base = base_members(&paragraph.text, input.base_range)?;
    if base.start < input.line.start || base.end > input.line.end {
        return Ok(None);
    }
    let context = ruby_body_context(paragraph, style, base, input.line.clone())?;
    if !context.topology.permits_distribution(context.base.len()) {
        return Ok(None);
    }
    base_distribution_plan_from_extent(
        paragraph,
        style,
        &BaseDistributionInput {
            base_range: input.base_range,
            annotation: input.annotation,
            annotation_range: input.annotation_range,
            distribution: input.distribution,
            body_extent: context.extent()?,
        },
    )
}

pub(super) fn base_distribution_plan_from_extent(
    paragraph: &Paragraph,
    style: &Style,
    input: &BaseDistributionInput<'_>,
) -> Result<Option<GroupRubyBasePlan>, crate::ComposeError> {
    let &BaseDistributionInput {
        base_range,
        annotation,
        annotation_range,
        distribution,
        body_extent,
    } = input;
    let base = base_members(&paragraph.text, base_range)?;
    let count = base.len();
    if !base_topology(paragraph, &base).permits_distribution(count) {
        return Ok(None);
    }
    let (_, annotation_width, _) = ruby_annotation_metrics(annotation, annotation_range);
    let surplus = clamped_wide_difference(annotation_width, body_extent.units());
    if surplus <= 0 {
        return Ok(None);
    }

    let ordinary = match distribution {
        GroupRubyDistribution::Jis => RUBY_JIS_INTERNAL_WEIGHT,
        GroupRubyDistribution::Flush => RUBY_FLUSH_INTERNAL_WEIGHT,
    };
    let RubySpacingSlots::Distributable(mut interior_weights) = ruby_spacing_slots(
        &paragraph.text,
        base_range,
        RubySpacingContext {
            style,
            mode: paragraph.writing_mode,
            ordinary,
        },
    )?
    else {
        return Ok(None);
    };
    let boundaries = base.clone().zip(base.clone().skip(1));
    if interior_weights.len() != boundaries.len() {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    for ((before, after), weight) in boundaries.zip(&mut interior_weights) {
        if super::placement::is_line_tab_sign(paragraph, before)
            || super::placement::is_line_tab_sign(paragraph, after)
        {
            *weight = 0_i32;
        }
    }
    let weights = match distribution {
        GroupRubyDistribution::Jis => {
            let mut weights = Vec::with_capacity(count.checked_add(1).ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?);
            weights.push(RUBY_EDGE_WEIGHT);
            weights.extend(interior_weights);
            weights.push(RUBY_EDGE_WEIGHT);
            weights
        },
        GroupRubyDistribution::Flush => interior_weights,
    };
    let shares = proportional_shares(surplus, &weights, style.remainder());
    let (leading, trailing, interior) = match distribution {
        GroupRubyDistribution::Jis => (
            shares.first().copied().unwrap_or(0_i32),
            shares.last().copied().unwrap_or(0_i32),
            shares
                .iter()
                .skip(1)
                .take(base.clone().skip(1).len())
                .copied()
                .collect::<Vec<_>>(),
        ),
        GroupRubyDistribution::Flush => (0_i32, 0_i32, shares),
    };
    let gaps_after = base.clone().zip(interior).collect();
    Ok(Some(GroupRubyBasePlan {
        base,
        leading,
        trailing,
        gaps_after,
    }))
}

#[cfg(test)]
pub(super) fn group_ruby_base_plan(
    input: ParagraphInput<'_>,
    ruby: &Ruby,
    base: &Range<usize>,
    annotation: &Range<usize>,
) -> Result<Option<GroupRubyBasePlan>, crate::ComposeError> {
    let ParagraphInput { paragraph, style } = input;

    group_ruby_base_plan_on_line(
        paragraph,
        style,
        &GroupRubyOnLine {
            ruby,
            base,
            annotation,
            line: &(0..paragraph.text.clusters().len()),
        },
    )
}

fn group_base_distribution(
    style: &Style,
    ruby: &Ruby,
    base: &Range<usize>,
) -> Option<GroupRubyDistribution> {
    match ruby.kind() {
        RubyKind::Group => Some(style.group_ruby_distribution()),
        RubyKind::Jukugo
            if style.jukugo_ruby_layout() != JukugoRubyLayout::Phonetic && *base == ruby.base() =>
        {
            Some(GroupRubyDistribution::Jis)
        },
        RubyKind::Mono | RubyKind::Jukugo => None,
    }
}

fn group_ruby_base_plan_on_line(
    paragraph: &Paragraph,
    style: &Style,
    input: &GroupRubyOnLine<'_>,
) -> Result<Option<GroupRubyBasePlan>, crate::ComposeError> {
    let Some(distribution) = group_base_distribution(style, input.ruby, input.base) else {
        return Ok(None);
    };
    base_distribution_plan_on_line(
        paragraph,
        style,
        &BaseDistributionOnLine {
            base_range: input.base,
            annotation: input.ruby.annotation(),
            annotation_range: input.annotation,
            distribution,
            line: input.line,
        },
    )
}

pub(super) fn ruby_span_overhang(
    input: ParagraphInput<'_>,
    span: &GroupRubyOnLine<'_>,
) -> Result<Option<RubyOverhang>, crate::ComposeError> {
    let ParagraphInput { paragraph, style } = input;
    let ruby = span.ruby;
    let base = span.base.clone();
    let annotation = span.annotation.clone();
    let line_start = span.line.start;
    let line_end = span.line.end;

    if group_ruby_base_plan_on_line(
        paragraph,
        style,
        &GroupRubyOnLine {
            ruby,
            base: &base,
            annotation: &annotation,
            line: &(line_start..line_end),
        },
    )?
    .is_some()
    {
        return Ok(None);
    }
    let base = cluster_index_at_or_after(paragraph, base.start)
        ..cluster_index_at_or_after(paragraph, base.end);
    if base.start < line_start || base.end > line_end {
        return Ok(None);
    }
    let geometry = ruby_base_geometry(paragraph, style, &base, &(line_start..line_end))
        .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))?;
    let base_width = geometry.body.inline_extent();
    let (_, annotation_width, ruby_em) = ruby_annotation_metrics(ruby.annotation(), &annotation);
    if matches!(geometry.topology, RubyBaseTopology::FixedParallel) {
        let distribution = ruby_span_distribution(style, ruby);
        let plan = ruby_reading_plan(
            style,
            paragraph.writing_mode,
            RubyReading {
                text: ruby.annotation(),
                range: &annotation,
                distribution,
            },
            base_width,
        )?;
        let start = geometry.body.start.advanced_by(plan.leading);
        let occupied = RubyBodyInterval {
            start,
            end: start.advanced_by(plan.extent),
        };
        let clearance = occupied.clearance_outside(geometry.owner);
        return Ok(Some(RubyOverhang {
            base: geometry.charge,
            leading: clearance.leading.narrow().units(),
            trailing: clearance.trailing.narrow().units(),
            ruby_em,
        }));
    }
    let distribution = ruby_span_distribution(style, ruby);
    let projected = geometry.serial_projection(
        style,
        paragraph.writing_mode,
        RubyReading {
            text: ruby.annotation(),
            range: &annotation,
            distribution,
        },
    )?;
    let clearance = projected.preserve_serial_remainder(
        base_width,
        WideExtent::from_wide(annotation_width),
        style.remainder(),
    );
    if clearance.leading == WideExtent::zero() && clearance.trailing == WideExtent::zero() {
        return Ok(None);
    }
    Ok(Some(RubyOverhang {
        base: geometry.charge,
        leading: clearance.leading.narrow().units(),
        trailing: clearance.trailing.narrow().units(),
        ruby_em,
    }))
}

fn ruby_span_distribution(style: &Style, ruby: &Ruby) -> Option<GroupRubyDistribution> {
    match ruby.kind() {
        RubyKind::Group => Some(style.group_ruby_distribution()),
        RubyKind::Mono => None,
        RubyKind::Jukugo => (!short_jukugo_readings(ruby)).then_some(GroupRubyDistribution::Jis),
    }
}

fn boundary_window(before: usize, length: usize) -> Result<(usize, usize), crate::ComposeError> {
    let invalid = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    let next = before
        .checked_add(1)
        .filter(|position| *position <= length)
        .ok_or_else(invalid)?;
    let end = if next == length {
        length
    } else {
        next.checked_add(1).ok_or_else(invalid)?
    };
    Ok((next, end))
}

/// What the readings at one boundary ask of it.
#[derive(Default)]
pub(super) struct RubyBoundary {
    pub(super) separation: i32,
    /// The part of the mark's own space that an overhang needs.
    pub(super) room: i32,
}

impl RubyBoundary {
    /// Of the `allowance`, `over_neighbor` lies over the neighbor itself, and the rest needs the space between them.
    fn hang(&mut self, reach: i32, allowance: i32, over_neighbor: i32) {
        let rest = clamped_metric_difference(reach, allowance);
        let room = clamped_metric_difference(reach.min(allowance), over_neighbor);
        self.separation = self.separation.max(rest);
        self.room = self.room.max(room);
    }
}

pub(super) fn ruby_boundary_separation_after(
    input: LineInput<'_>,
    before: usize,
) -> Result<i32, crate::ComposeError> {
    Ok(ruby_boundary_after(input, before)?.separation)
}

pub(super) fn ruby_boundary_after(
    input: LineInput<'_>,
    before: usize,
) -> Result<RubyBoundary, crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let (line_start, line_end) = (context.start, context.end);

    let mut boundary = RubyBoundary::default();
    let mut distributed = 0_i32;
    let (next, boundary_end) = boundary_window(before, paragraph.text.clusters().len())?;
    let boundary_start = parallel_unit_range(paragraph, before, &(line_start..line_end))?
        .map_or(before, |range| range.start);
    let boundary_end = parallel_unit_range(paragraph, next, &(line_start..line_end))?
        .map_or(boundary_end, |range| boundary_end.max(range.end));
    visit_ruby_spans_overlapping(
        ParagraphInput { paragraph, style },
        boundary_start,
        boundary_end,
        |ruby, base, annotation| -> Result<(), crate::ComposeError> {
            let span = GroupRubyOnLine {
                ruby,
                base: &base,
                annotation: &annotation,
                line: &(line_start..line_end),
            };
            if let Some(plan) = group_ruby_base_plan_on_line(paragraph, style, &span)? {
                if plan.base.start < line_start || plan.base.end > line_end {
                    return Ok(());
                }
                if plan.base.start == next && before >= line_start {
                    distributed = clamped_metric_sum(distributed, plan.leading);
                }
                distributed = clamped_metric_sum(distributed, plan.gap_after(before));
                if plan.base.end == next {
                    distributed = clamped_metric_sum(distributed, plan.trailing);
                }
                return Ok(());
            }
            let Some(overhang) = ruby_span_overhang(ParagraphInput { paragraph, style }, &span)?
            else {
                return Ok(());
            };
            if overhang.base.start == next && before >= line_start {
                let allowance = ruby_neighbor_overhang_allowance(
                    ParagraphInput { paragraph, style },
                    before,
                    RubySide::Leading,
                    overhang.ruby_em,
                );
                let over =
                    ruby_overhang_over(paragraph, before, RubySide::Leading, overhang.ruby_em);
                boundary.hang(overhang.leading, allowance, over);
            }
            if overhang.base.end == next {
                let allowance = if overhang.base.end < line_end {
                    ruby_neighbor_overhang_allowance(
                        ParagraphInput { paragraph, style },
                        overhang.base.end,
                        RubySide::Trailing,
                        overhang.ruby_em,
                    )
                } else {
                    0_i32
                };
                let over =
                    ruby_overhang_over(paragraph, next, RubySide::Trailing, overhang.ruby_em);
                boundary.hang(overhang.trailing, allowance, over);
            }
            Ok(())
        },
    )?;
    visit_rubies_overlapping(paragraph, before, boundary_end, |ruby| {
        if let Some(plan) = phonetic_jukugo_plan(input, ruby) {
            boundary.separation = boundary.separation.max(plan.gap_after(before));
            for outer in plan.outer_reaches(paragraph, before, next).iter().flatten() {
                boundary.hang(outer.reach, outer.reach, outer.over_neighbor);
            }
        }
    });
    boundary.separation = clamped_metric_sum(boundary.separation, distributed);
    Ok(boundary)
}

pub(super) fn ruby_line_leading_separation(
    input: LineInput<'_>,
) -> Result<i32, crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let LineContext {
        start: line_start,
        end: line_end,
        index: line_index,
    } = context;

    let mut required = 0_i32;
    let mut distributed = 0_i32;
    visit_ruby_spans_overlapping(
        ParagraphInput { paragraph, style },
        line_start,
        line_end,
        |ruby, base, annotation| -> Result<(), crate::ComposeError> {
            if let Some(plan) = group_ruby_base_plan_on_line(
                paragraph,
                style,
                &GroupRubyOnLine {
                    ruby,
                    base: &base,
                    annotation: &annotation,
                    line: &(line_start..line_end),
                },
            )? {
                if plan.base.start == line_start && plan.base.end <= line_end {
                    distributed = clamped_metric_sum(distributed, plan.leading);
                }
                return Ok(());
            }
            let Some(overhang) = ruby_span_overhang(
                ParagraphInput { paragraph, style },
                &GroupRubyOnLine {
                    ruby,
                    base: &(base),
                    annotation: &(annotation),
                    line: &(line_start..line_end),
                },
            )?
            else {
                return Ok(());
            };
            if overhang.base.start != line_start {
                return Ok(());
            }
            let allowance = if line_index == 0
                && style.ruby_overhang_indent() == RubyOverhangIndent::Permitted
            {
                line_head_indent(paragraph, style, context).min(overhang.ruby_em)
            } else {
                0_i32
            };
            required = required.max(clamped_metric_difference(overhang.leading, allowance));
            Ok(())
        },
    )?;
    visit_rubies_overlapping(paragraph, line_start, line_end, |ruby| {
        if let Some(plan) = phonetic_jukugo_plan(input, ruby) {
            required = required.max(plan.leading_gap);
        }
    });
    Ok(clamped_metric_sum(required, distributed))
}

pub(super) fn ruby_neighbor_overhang_allowance(
    input: ParagraphInput<'_>,
    ordinal: usize,
    side: RubySide,
    ruby_em: i32,
) -> i32 {
    let ParagraphInput { paragraph, style } = input;

    ruby_neighbor_overhang_with_space(
        paragraph,
        style,
        &RubyNeighborRequest {
            ordinal,
            side,
            em: InlineExtent::from_units(ruby_em),
            space: None,
        },
    )
    .units()
}

pub(super) struct RubyNeighborRequest {
    pub(super) ordinal: usize,
    pub(super) side: RubySide,
    pub(super) em: InlineExtent,
    pub(super) space: Option<InlineExtent>,
}

#[derive(Clone, Copy)]
enum RubyNeighborShape {
    Opening,
    Closing,
    MiddleDot,
    Other,
}

impl RubyNeighborShape {
    fn of(character: char) -> Self {
        if is_opening_bracket(character) {
            Self::Opening
        } else if is_closing_bracket(character) || is_full_stop(character) || is_comma(character) {
            Self::Closing
        } else if is_middle_dot(character) {
            Self::MiddleDot
        } else {
            Self::Other
        }
    }
}

/// How far a reading may lie over its neighbor itself, rather than over the space between them (JLReq §3.3.8, rules 2 and 4).
fn ruby_overhang_over(paragraph: &Paragraph, neighbor: usize, side: RubySide, ruby_em: i32) -> i32 {
    let cluster = paragraph.text.clusters().get(neighbor);
    let character = cluster.and_then(|cluster| single_cluster_character(paragraph, cluster));
    match (side, character.map(RubyNeighborShape::of)) {
        (RubySide::Leading, Some(RubyNeighborShape::Closing))
        | (RubySide::Trailing, Some(RubyNeighborShape::Opening)) => 0_i32,
        (_, Some(RubyNeighborShape::MiddleDot)) => half_rounded_up(ruby_em),
        _ => ruby_em,
    }
}

struct RubyNeighborMetrics {
    body: InlineExtent,
    space: InlineExtent,
    em: InlineExtent,
    shape: RubyNeighborShape,
    body_allowed: bool,
}

pub(super) fn ruby_neighbor_overhang_with_space(
    paragraph: &Paragraph,
    style: &Style,
    input: &RubyNeighborRequest,
) -> InlineExtent {
    let ordinal = input.ordinal;
    let Some(cluster) = paragraph.text.clusters().get(ordinal) else {
        return InlineExtent::zero();
    };
    let Some(character) = single_cluster_character(paragraph, cluster) else {
        return InlineExtent::zero();
    };
    let nominal_space = match input.side {
        RubySide::Leading => boundary_space_after_with_style(paragraph, style, ordinal),
        RubySide::Trailing => ordinal.checked_sub(1).map_or(0_i32, |before| {
            boundary_space_after_with_style(paragraph, style, before)
        }),
    };

    let Some(body) = source_member_body_advance(paragraph, ordinal) else {
        return InlineExtent::zero();
    };
    let kana = match style.ruby_overhang_kana() {
        RubyOverhangKana::Kana => is_hiragana(character) || is_katakana(character),
        RubyOverhangKana::Jis => is_hiragana(character),
        RubyOverhangKana::Any => true,
        RubyOverhangKana::None => false,
    };
    ruby_neighbor_allowance_from_metrics(
        input.side,
        &RubyNeighborMetrics {
            body,
            space: input
                .space
                .unwrap_or_else(|| InlineExtent::from_units(nominal_space)),
            em: input.em,
            shape: RubyNeighborShape::of(character),
            body_allowed: character == '\u{3000}' || is_inseparable_character(character) || kana,
        },
    )
}

fn ruby_neighbor_allowance_from_metrics(
    side: RubySide,
    metrics: &RubyNeighborMetrics,
) -> InlineExtent {
    let punctuation_allowance = match (side, metrics.shape) {
        (RubySide::Leading, RubyNeighborShape::Opening)
        | (RubySide::Trailing, RubyNeighborShape::Closing) => metrics.em.min(metrics.body),
        (RubySide::Leading, RubyNeighborShape::Closing)
        | (RubySide::Trailing, RubyNeighborShape::Opening) => metrics.em.min(metrics.space),
        (
            RubySide::Leading | RubySide::Trailing,
            RubyNeighborShape::MiddleDot | RubyNeighborShape::Other,
        ) => InlineExtent::zero(),
    };
    if punctuation_allowance != InlineExtent::zero() {
        punctuation_allowance
    } else if matches!(metrics.shape, RubyNeighborShape::MiddleDot) {
        metrics
            .em
            .min(metrics.space.clamped_add(metrics.em.half_rounded_up()))
    } else if metrics.body_allowed {
        metrics.em.min(metrics.body)
    } else {
        InlineExtent::zero()
    }
}

pub(super) const fn half_rounded_up(value: i32) -> i32 {
    const HALVES_PER_WHOLE: i32 = 2;
    let half = match value.checked_div(HALVES_PER_WHOLE) {
        Some(half) => half,
        None => 0_i32,
    };
    let remainder = match value.checked_rem(HALVES_PER_WHOLE) {
        Some(remainder) => remainder,
        None => 0_i32,
    };
    clamped_metric_sum(half, remainder)
}

fn is_hiragana(character: char) -> bool {
    crate::spec::is_hiragana(character)
}

fn is_katakana(character: char) -> bool {
    crate::spec::is_katakana(character)
}

pub(super) fn is_inseparable_character(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::INSEPARABLE)
}

fn cluster_source(
    text: &crate::ShapedText,
    ordinal: usize,
) -> Option<(&crate::model::Cluster, &str)> {
    let cluster = text.clusters().get(ordinal)?;
    let piece = text.source().get(cluster.range())?;
    (!piece.is_empty()).then_some((cluster, piece))
}

pub(super) fn is_western_word_space(paragraph: &Paragraph, ordinal: usize) -> bool {
    let Some((cluster, piece)) = cluster_source(&paragraph.text, ordinal) else {
        return false;
    };
    piece == " "
        && cluster
            .frame_override()
            .unwrap_or_else(|| paragraph.text.frame())
            == Frame::Proportional
        && matches!(cluster.role(), None | Some(ClusterRole::Text))
}

/// Whether the cluster at `ordinal` is §3.6's tab sign of the line.
///
/// A tab sign supplies the distance between the visible characters on either side of it and is not itself one of those characters.
/// Table 1 therefore contributes no separate space at either boundary touching it (`docs/decisions/tate-chu-yoko-spacing-sources.md`).
fn is_line_tab(paragraph: &Paragraph, ordinal: usize) -> bool {
    paragraph.line_tabs.get(ordinal).copied().unwrap_or(false)
}

/// Whether the logical boundary after `ordinal` touches a tab sign that occupies a position on this line.
pub(super) fn boundary_touches_tab(paragraph: &Paragraph, ordinal: usize) -> bool {
    is_line_tab(paragraph, ordinal)
        || ordinal
            .checked_add(1)
            .is_some_and(|after| is_line_tab(paragraph, after))
}

/// Whether two adjacent clusters are set in the same inline layout context.
///
/// A role stated on text inside a stacked construct describes that construct's own subline or run.
/// It does not describe the outer line beside the construct.
fn shares_inline_layout_context(paragraph: &Paragraph, left: usize, right: usize) -> bool {
    let clusters = paragraph.text.clusters();
    let (Some(left), Some(right)) = (clusters.get(left), clusters.get(right)) else {
        return false;
    };
    let left = left.range();
    let right = right.range();
    paragraph.constructs.iter().all(|construct| {
        if !crate::paragraph::stacks_text_off_the_line(construct, paragraph.writing_mode) {
            return true;
        }
        let range = construct.range();
        let contains =
            |cluster: &Range<usize>| range.start <= cluster.start && cluster.end <= range.end;
        contains(&left) == contains(&right)
    })
}

pub(super) fn boundary_space_after(paragraph: &Paragraph, ordinal: usize) -> i32 {
    if boundary_touches_tab(paragraph, ordinal) {
        return 0;
    }
    tate_chu_yoko_boundary_space_after(paragraph, ordinal)
        .or_else(|| formula_boundary_space_after(paragraph, ordinal))
        .unwrap_or_else(|| ordinary_boundary_space_after(paragraph, ordinal))
}

pub(super) fn boundary_space_after_with_style(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> i32 {
    if boundary_touches_tab(paragraph, ordinal) {
        return 0;
    }
    tate_chu_yoko_boundary_space_after(paragraph, ordinal)
        .or_else(|| formula_boundary_space_after(paragraph, ordinal))
        .unwrap_or_else(|| ordinary_boundary_space_after_with_style(paragraph, style, ordinal))
}

fn tate_chu_yoko_boundary_space_after(paragraph: &Paragraph, ordinal: usize) -> Option<i32> {
    if paragraph.writing_mode != WritingMode::VerticalRl {
        return None;
    }
    let clusters = paragraph.text.clusters();
    let current_group = tate_chu_yoko_cluster_range(paragraph, ordinal);
    if let Some(group) = current_group {
        if group.start != ordinal || group.end >= clusters.len() {
            return Some(0);
        }
        let following = clusters.get(group.end)?;
        let character = single_cluster_character(paragraph, following);
        if character.is_some_and(is_opening_bracket) {
            return Some(half_inline_size(paragraph, following));
        }
        return Some(0);
    }

    let following_ordinal = ordinal.checked_add(1)?;
    if following_ordinal >= clusters.len()
        || tate_chu_yoko_cluster_range(paragraph, following_ordinal)
            .is_none_or(|group| group.start != following_ordinal)
    {
        return None;
    }
    let current = clusters.get(ordinal)?;
    let character = single_cluster_character(paragraph, current);
    if character.is_some_and(|character| {
        is_closing_bracket(character) || is_full_stop(character) || is_comma(character)
    }) {
        Some(half_inline_size(paragraph, current))
    } else {
        Some(0)
    }
}

/// The natural space the placement pass actually carries at the logical boundary after `ordinal`.
///
/// A tate-chu-yoko run is placed as one item and carries its trailing outer space on its first cluster, although adjustment names the same boundary after the run's last cluster.
pub(super) fn placed_boundary_space_after_with_style(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> i32 {
    if let Some(group) = tate_chu_yoko_cluster_range(paragraph, ordinal) {
        if ordinal.checked_add(1) == Some(group.end) {
            return boundary_space_after_with_style(paragraph, style, group.start);
        }
        return 0;
    }
    boundary_space_after_with_style(paragraph, style, ordinal)
}

fn ordinary_boundary_space_after(paragraph: &Paragraph, ordinal: usize) -> i32 {
    let clusters = paragraph.text.clusters();
    let Some(current) = clusters.get(ordinal) else {
        return 0;
    };
    let Some(following_ordinal) = ordinal.checked_add(1) else {
        return 0;
    };
    let Some(following) = clusters.get(following_ordinal) else {
        return 0;
    };
    let current_character = single_cluster_character(paragraph, current);
    let following_character = single_cluster_character(paragraph, following);
    let current_solid = current_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, current, character));
    let following_solid = following_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, following, character));
    let current_size = current
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let following_size = following
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    crate::spec::table_one_space(crate::spec::TableOneBoundary {
        order: Style::jlreq_2020().reduction_table(),
        classes: crate::spec::ClassPair {
            before: class_of_cluster(paragraph, ordinal),
            after: class_of_cluster(paragraph, following_ordinal),
        },
        before_size: current_size,
        after_size: following_size,
        solid: crate::spec::SolidSides {
            before: current_solid,
            after: following_solid,
        },
    })
}

/// Appendix C.2 note 9 applies to the space before the sign.
pub(super) const fn percent_class(
    style: &Style,
    before: u8,
    after: u8,
    character: Option<char>,
) -> u8 {
    use crate::style::KinsokuLevel;

    if before == 24
        && after == 13
        && matches!(character, Some('%' | '％'))
        && matches!(
            style.kinsoku_level(),
            KinsokuLevel::Loose | KinsokuLevel::VeryLoose
        )
    {
        19
    } else {
        after
    }
}

pub(super) fn ordinary_boundary_space_after_with_style(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> i32 {
    let clusters = paragraph.text.clusters();
    let Some(following_ordinal) = ordinal.checked_add(1) else {
        return 0;
    };
    let Some(current) = clusters.get(ordinal) else {
        return 0;
    };
    let Some(following) = clusters.get(following_ordinal) else {
        return 0;
    };
    let current_character = single_cluster_character(paragraph, current);
    let following_character = single_cluster_character(paragraph, following);
    let current_solid = current_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, current, character));
    let following_solid = following_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, following, character));
    let current_size = current
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let following_size = following
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let before = class_of_cluster_with_style(paragraph, style, ordinal);
    let after = class_of_cluster_with_style(paragraph, style, following_ordinal);
    let after = percent_class(style, before, after, following_character);
    if before == 4
        && current.role() == Some(ClusterRole::SentenceTerminator)
        && shares_inline_layout_context(paragraph, ordinal, following_ordinal)
    {
        return if after == crate::spec::CLOSING_BRACKET || after == crate::spec::IDEOGRAPHIC_SPACE {
            0
        } else {
            crate::axis::segment_units(current_size.inline())
        };
    }
    let table = crate::spec::table_one_space(crate::spec::TableOneBoundary {
        order: style.reduction_table(),
        classes: crate::spec::ClassPair { before, after },
        before_size: current_size,
        after_size: following_size,
        solid: crate::spec::SolidSides {
            before: current_solid,
            after: following_solid,
        },
    });
    let table_is_blank = table_one_cell_is_blank(before, after);
    if !table_is_blank
        || style.sentence_medial_dividing_mark() != SentenceMedialDividingMark::QuarterEm
    {
        return table;
    }
    let before_quarter = if before == 4 && current.role() == Some(ClusterRole::SentenceMedial) {
        quarter_inline_size(paragraph, current)
    } else {
        0_i32
    };
    let after_quarter = if after == 4 && following.role() == Some(ClusterRole::SentenceMedial) {
        quarter_inline_size(paragraph, following)
    } else {
        0_i32
    };
    clamped_metric_sum(clamped_metric_sum(table, before_quarter), after_quarter)
}

/// Whether the cluster at `ordinal` is the character §3.1.6's own first Note names.
///
/// > Many implementations use full-width ideographic space (cl-14) for the one em spacing
/// > to be appended after dividing punctuation marks (cl-04).
///
/// The Note says the character is used **for** the one em, so where it stands immediately after a sentence-final dividing punctuation mark it *is* that em rather than a second one beside it, and the one fact has one carrier ([ADR 0019](https://github.com/34dipity/jlreq/blob/main/docs/adr/0019-one-fact-one-carrier.md)).
/// `ordinary_boundary_space_after_with_style` consequently adds nothing at that boundary,
/// and `effective_cluster_advance_on_line_without_ruby` withdraws the character itself at a line head, which is what §3.1.6's own line-end rule states about the em it carries (`docs/decisions/sentence-final-one-em-realization.md`).
pub(super) fn is_sentence_final_one_em(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> bool {
    let Some(mark) = ordinal.checked_sub(1) else {
        return false;
    };
    if class_of_cluster_with_style(paragraph, style, ordinal) != crate::spec::IDEOGRAPHIC_SPACE {
        return false;
    }
    paragraph
        .text
        .clusters()
        .get(mark)
        .is_some_and(|cluster| cluster.role() == Some(ClusterRole::SentenceTerminator))
        && class_of_cluster_with_style(paragraph, style, mark) == crate::spec::DIVIDING_PUNCTUATION
        && shares_inline_layout_context(paragraph, mark, ordinal)
}

/// Section 3.1.6, Figure 75 reserves a whole em after a sentence ends at a wrap if it fits.
/// The decision uses the mark's local em and the space left before justification.
pub(super) fn width_with_sentence_space(
    input: LineInput<'_>,
    occupied: i64,
) -> (i64, InlineExtent) {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let clusters = paragraph.text.clusters();
    let Some(last) = context
        .end
        .checked_sub(1)
        .filter(|&last| context.start <= last && context.end < clusters.len())
    else {
        return (occupied, InlineExtent::zero());
    };
    let Some(mark) = clusters.get(last) else {
        return (occupied, InlineExtent::zero());
    };
    if mark.role() != Some(ClusterRole::SentenceTerminator)
        || class_of_cluster_with_style(paragraph, style, last) != crate::spec::DIVIDING_PUNCTUATION
        || class_of_cluster_with_style(paragraph, style, context.end)
            == crate::spec::CLOSING_BRACKET
        || !shares_inline_layout_context(paragraph, last, context.end)
    {
        return (occupied, InlineExtent::zero());
    }
    let size = mark
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    fit_sentence_space(occupied, paragraph.line_extent(), size)
}

fn fit_sentence_space(
    occupied: i64,
    measure: InlineExtent,
    size: crate::model::Size,
) -> (i64, InlineExtent) {
    match WideExtent::<Inline>::from_wide(occupied)
        .checked_add(WideExtent::from_extent(size.inline()))
    {
        Some(total) if total <= WideExtent::from_extent(measure) => (total.units(), size.inline()),
        _ => (occupied, InlineExtent::zero()),
    }
}

/// Whether the cluster at `ordinal`, where it opens a line, is set with no width and takes the boundary after it with it.
///
/// Two clusters are: a Western word space, which §3.2.2 sets solid at the line head (`docs/decisions/line-edge-word-space.md`), and the ideographic space that is a sentence-final dividing mark's one em, which §3.1.6 does not carry to the next line's head (`docs/decisions/sentence-final-one-em-realization.md`).
/// Neither the cluster nor the Table 1 space after it is set, so the next character stands at the line head, and neither ladder offers anything at the boundary between them: the reduction of Appendix D would give back space the line never set, and the expansion of Appendix E would open space at the line head (`docs/decisions/nothing-before-the-line-head.md`).
pub(super) fn sets_nothing_at_a_line_head(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> bool {
    is_western_word_space(paragraph, ordinal) || is_sentence_final_one_em(paragraph, style, ordinal)
}

pub(super) fn table_one_cell_is_blank(before: u8, after: u8) -> bool {
    crate::generated::table1::cell(before, after).is_none_or(|cell| cell.terms.is_empty())
}

pub(super) fn class_of_cluster(paragraph: &Paragraph, ordinal: usize) -> u8 {
    class_of_cluster_impl(paragraph, None, ordinal)
}

pub(super) fn class_of_cluster_with_style(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> u8 {
    class_of_cluster_impl(paragraph, Some(style), ordinal)
}

fn class_of_cluster_impl(paragraph: &Paragraph, style: Option<&Style>, ordinal: usize) -> u8 {
    if tate_chu_yoko_cluster_range(paragraph, ordinal).is_some() {
        return 30;
    }
    if let Some((_, construct)) = paragraph.find_construct_containing(ordinal, |construct| {
        matches!(
            construct.structure(),
            ConstructKind::Ruby(_)
                | ConstructKind::Emphasis { .. }
                | ConstructKind::Script { .. }
                | ConstructKind::ReferenceMark { .. }
        )
    }) {
        return match construct.structure() {
            ConstructKind::Ruby(ruby) if ruby.kind() == RubyKind::Jukugo => 23,
            ConstructKind::Ruby(_) => 22,
            ConstructKind::Emphasis { .. } | ConstructKind::Script { .. } => 21,
            ConstructKind::ReferenceMark { .. } => 20,
            ConstructKind::TateChuYoko(_)
            | ConstructKind::Warichu(_)
            | ConstructKind::Furiwake { .. }
            | ConstructKind::Jidori { .. }
            | ConstructKind::Formula(_) => 19,
        };
    }
    listed_class_of_cluster(paragraph, style, ordinal).unwrap_or(crate::spec::IDEOGRAPH)
}

/// The class this cluster's own code point carries, before any construct overrides it.
///
/// The same lookup `class_of_cluster_impl` ends in, reachable on its own so the trace can say what a reclassification replaced without a second copy of the argument list.
pub(super) fn listed_class_of_cluster(
    paragraph: &Paragraph,
    style: Option<&Style>,
    ordinal: usize,
) -> Option<u8> {
    let (cluster, piece) = cluster_source(&paragraph.text, ordinal)?;
    let frame = cluster
        .frame_override()
        .unwrap_or_else(|| paragraph.text.frame());
    Some(crate::spec::class_of(
        piece,
        crate::spec::Classification {
            frame,
            role: cluster.role(),
            writing_mode: paragraph.writing_mode,
            unlisted: style.map_or(UnlistedCodePoint::ByFrame, |style| {
                style.unlisted_code_point()
            }),
            ambiguous: style.map_or(AmbiguousContext::LowestClass, |style| {
                style.ambiguous_context()
            }),
            grouped: style.map_or(GroupedNumeralQualification::ByWidth, |style| {
                style.grouped_numeral_qualification()
            }),
        },
    ))
}

pub(super) fn contextual_punctuation_is_solid(
    paragraph: &Paragraph,
    cluster: &crate::Cluster,
    character: char,
) -> bool {
    match cluster.role() {
        Some(ClusterRole::WarichuBracket) => {
            is_opening_bracket(character) || is_closing_bracket(character)
        },
        Some(ClusterRole::DecimalPoint) => {
            character == '・' && paragraph.writing_mode == WritingMode::VerticalRl
        },
        Some(ClusterRole::DigitGroupSeparator) => {
            character == '、' && paragraph.writing_mode == WritingMode::VerticalRl
        },
        Some(ClusterRole::GroupedNumeral | ClusterRole::UnitSymbol | ClusterRole::Formula) => {
            character == '・'
        },
        _ => false,
    }
}

pub(super) fn formula_boundary_space_after(paragraph: &Paragraph, ordinal: usize) -> Option<i32> {
    let clusters = paragraph.text.clusters();
    let following_ordinal = ordinal.checked_add(1)?;
    let current_formula = formula_cluster_range(paragraph, ordinal);
    let following_formula = formula_cluster_range(paragraph, following_ordinal);
    if current_formula.is_none() && following_formula.is_none() {
        return None;
    }
    let current = clusters.get(ordinal)?;
    let following = clusters.get(following_ordinal)?;

    match (current_formula, following_formula) {
        (Some(current_range), Some(_)) => {
            if current_range.start == 0 && current_range.end == clusters.len() {
                let current_character = single_cluster_character(paragraph, current);
                let following_character = single_cluster_character(paragraph, following);
                let current_symbol = current_character.is_some_and(is_math_symbol);
                let following_symbol = following_character.is_some_and(is_math_symbol);
                let symbol_boundary = (current_symbol
                    && is_formula_operand(paragraph, following_ordinal, following))
                    || (following_symbol && is_formula_operand(paragraph, ordinal, current));
                if symbol_boundary {
                    let symbol = if current_symbol { current } else { following };
                    return Some(quarter_inline_size(paragraph, symbol));
                }
            }
            Some(0)
        },
        (None, Some(_)) => Some(formula_outer_boundary_space(paragraph, current, following)),
        (Some(_), None) => Some(formula_outer_boundary_space(paragraph, following, current)),
        _ => Some(0),
    }
}

/// Whether a cluster is one of the three operand classes §3.7.4 places beside a math token.
///
/// A math symbol or operator is never an operand at the same boundary, even where a caller-shaped cluster contains more than one scalar.
fn is_formula_operand(paragraph: &Paragraph, ordinal: usize, cluster: &crate::Cluster) -> bool {
    !single_cluster_character(paragraph, cluster).is_some_and(is_math_token)
        && matches!(
            class_of_cluster(paragraph, ordinal),
            crate::spec::ORNAMENTED_COMPLEX
                | crate::spec::GROUPED_NUMERAL
                | crate::spec::WESTERN_CHARACTER
        )
}

pub(super) fn formula_outer_boundary_space(
    paragraph: &Paragraph,
    outside: &crate::Cluster,
    endpoint: &crate::Cluster,
) -> i32 {
    if is_japanese_formula_neighbor(paragraph, outside)
        && formula_endpoint_needs_quarter(paragraph, endpoint)
    {
        quarter_inline_size(paragraph, endpoint)
    } else {
        0
    }
}

pub(super) fn formula_endpoint_needs_quarter(
    paragraph: &Paragraph,
    cluster: &crate::Cluster,
) -> bool {
    let character = single_cluster_character(paragraph, cluster);
    !character.is_some_and(is_math_token)
        && (cluster
            .frame_override()
            .unwrap_or_else(|| paragraph.text.frame())
            == Frame::Proportional
            || cluster.role() == Some(ClusterRole::GroupedNumeral))
}

pub(super) fn is_japanese_formula_neighbor(
    paragraph: &Paragraph,
    cluster: &crate::Cluster,
) -> bool {
    if cluster
        .frame_override()
        .unwrap_or_else(|| paragraph.text.frame())
        == Frame::Proportional
    {
        return false;
    }
    single_cluster_character(paragraph, cluster).is_some_and(|character| {
        !character.is_whitespace()
            && !is_opening_bracket(character)
            && !is_closing_bracket(character)
            && !is_full_stop(character)
            && !is_comma(character)
            && !is_middle_dot(character)
            && !is_math_token(character)
    })
}
