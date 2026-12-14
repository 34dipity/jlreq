// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Joint shortest paths for a paragraph on a page grid with changing line measures.

use super::{
    CandidateEdge, CandidateLine, Composer, LineContext, LinePreparation, ParagraphInput,
    SearchPass, add_widow_diagnostic, cost_sum, line_block_extent, paragraph_em,
    report_frame_contradictions, widow_penalty,
};
use crate::axis::{Block, BlockExtent, InlineExtent, WideOffset};
use crate::layout::{Diagnostic, DiagnosticCode, Layout, Severity};
use crate::limits::{ComposeError, InvariantId};
use crate::paragraph::{Paragraph, Widow};
use crate::region::{LineSpace, PageError, PageLayout, PagePlan, PageSlot, Reservation};
use crate::style::Style;
use crate::trace::{SearchCost, Trace};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::cmp::{Ordering, Reverse};

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, Clone, Default, Eq, PartialEq, Ord, PartialOrd)]
struct State {
    at: PageSlot,
    lines: usize,
    pending: Vec<usize>,
    active: Vec<Reservation>,
}

#[derive(Clone)]
struct Step {
    line: CandidateLine,
    at: PageSlot,
    measure: InlineExtent,
    inset: InlineExtent,
    released: Vec<Reservation>,
}

#[derive(Clone, Default)]
struct Path {
    cost: SearchCost,
    space: u128,
    steps: Vec<Step>,
}

type Layer = BTreeMap<State, Vec<Path>>;
type Graph = BTreeMap<usize, Layer>;

struct Work<'a> {
    paragraph: Paragraph,
    style: &'a Style,
    plan: &'a PagePlan,
    widow: Widow,
}

struct Advance {
    state: State,
    step: Step,
    cost: SearchCost,
    space: u128,
}

impl Step {
    const fn key(&self) -> (usize, Reverse<usize>) {
        (self.line.candidate.offset, Reverse(self.at.ordinal))
    }
}

#[derive(Clone, Copy, Default)]
struct Ceilings {
    overrun: bool,
    rest: bool,
}

impl Path {
    fn compare(&self, other: &Self, capped: Ceilings) -> Ordering {
        let key = |path: &Self| {
            (
                if capped.overrun { 0 } else { path.cost.overrun },
                if capped.rest { 0 } else { path.cost.rest },
                path.space,
            )
        };
        key(self).cmp(&key(other)).then_with(|| {
            self.steps
                .iter()
                .map(Step::key)
                .cmp(other.steps.iter().map(Step::key))
        })
    }

    fn extend(&self, edge: &Advance) -> Option<Self> {
        let mut steps = self.steps.clone();
        steps.push(edge.step.clone());
        Some(Self {
            cost: cost_sum(self.cost, edge.cost),
            space: self.space.checked_add(edge.space)?,
            steps,
        })
    }

    /// Each component of the line cost can reach its ceiling on a common suffix.
    /// Keep the winner for each subset of components still distinguishing paths.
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

    fn short_widow(&self, paragraph: &Paragraph) -> bool {
        self.steps.last().is_some_and(|step| {
            widow_penalty(
                paragraph.widow,
                paragraph,
                step.line.source_start,
                step.line.candidate.offset,
            ) > 0
        })
    }
}

impl State {
    fn advance(
        &self,
        plan: &PagePlan,
        strip: LineSpace,
        priced: (CandidateLine, SearchCost),
    ) -> Option<Advance> {
        let (line, cost) = priced;
        let step = Step {
            line,
            at: strip.at,
            measure: strip.measure,
            inset: strip.inset,
            released: strip.released,
        };
        let mut pending = self.pending.clone();
        let mut space = 0;
        if step.at.ordinal != self.at.ordinal {
            space = plan.break_cost(PagePlan::reserved(self.at, &self.active), self.lines)?;
            pending.push(self.lines.checked_add(usize::from(plan.widow()))?);
        }
        let lines = self.lines.checked_add(1)?;
        pending.retain(|n| *n > lines);
        if step.line.is_last {
            space = space.checked_add(PagePlan::widow_cost(pending.len())?)?;
        }
        Some(Advance {
            state: Self {
                at: strip.after,
                active: strip.active,
                lines,
                pending,
            },
            step,
            cost,
            space,
        })
    }
}

impl Work<'_> {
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
    /// Choose both line and column boundaries using the measures in the page plan.
    ///
    /// A mandatory break ends a line even if the following text would fit.
    /// Only placements that fit the column depth enter the search.
    ///
    /// # Errors
    ///
    /// Returns the underlying composition error or [`PageError::NoPlacement`] without a partial result.
    pub fn compose_pages(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        plan: &PagePlan,
    ) -> Result<PageLayout, PageError> {
        self.reset_for_call();
        if !plan.valid_anchors(&paragraph.text) {
            return Err(PageError::InvalidIllustrationAnchor);
        }
        if !paragraph.text.clusters().is_empty() {
            self.check_static_limits(paragraph)?;
        }
        super::super::ruby::validate_ruby_sources(paragraph)?;
        let mut work = Work {
            paragraph: paragraph.clone(),
            style,
            plan,
            widow: Widow::Allow,
        };
        if paragraph.text.clusters().is_empty() {
            return self.place_page(&mut work, Path::default());
        }
        self.prepare_candidates(paragraph);
        self.prepare_indexes(paragraph, style);
        let mut path = self.page_search(&mut work)?;
        if path.short_widow(paragraph) {
            work.widow = paragraph.widow;
            let bought = self.page_search(&mut work)?;
            if bought.steps.len() == path.steps.len() && !bought.short_widow(paragraph) {
                path = bought;
            }
        }
        self.place_page(&mut work, path)
    }

    fn page_search(&mut self, work: &mut Work<'_>) -> Result<Path, PageError> {
        let mut graph = Graph::new();
        let mut queue =
            BTreeSet::from([(SearchCost::default(), 0_u128, 0_usize, State::default())]);
        graph
            .entry(0)
            .or_default()
            .entry(State::default())
            .or_default()
            .push(Path::default());
        let last = self.candidates.len().checked_sub(1).ok_or_else(invalid)?;
        while let Some((cost, space, start, state)) = queue.pop_first() {
            let layer = graph.get(&start).ok_or_else(invalid)?;
            if start == last {
                return layer
                    .values()
                    .flatten()
                    .min_by(|l, r| l.compare(r, Ceilings::default()))
                    .cloned()
                    .ok_or(PageError::NoPlacement);
            }
            let Some(path) = layer
                .get(&state)
                .and_then(|paths| paths.iter().find(|p| p.cost == cost && p.space == space))
                .cloned()
            else {
                continue;
            };
            for end in start.checked_add(1).ok_or_else(invalid)?..=last {
                self.charge_transitions(1)?;
                let line = self.page_candidate(CandidateEdge { start, end }, state.lines)?;
                if self
                    .prepared
                    .legal_candidates
                    .get(end)
                    .copied()
                    .ok_or_else(invalid)?
                {
                    let targets = graph.entry(end).or_default();
                    for edge in self.page_placements(work, &state, line)? {
                        let dest = targets.entry(edge.state.clone()).or_default();
                        let candidate = path.extend(&edge).ok_or(PageError::NoPlacement)?;
                        let score = (candidate.cost, candidate.space);
                        Path::keep(dest, candidate);
                        if dest.iter().any(|item| (item.cost, item.space) == score) {
                            queue.extend([(score.0, score.1, end, edge.state)]);
                        }
                    }
                }
                if line.candidate.mandatory {
                    break;
                }
            }
        }
        Err(PageError::NoPlacement)
    }

    fn page_candidate(
        &self,
        edge: CandidateEdge,
        index: usize,
    ) -> Result<CandidateLine, ComposeError> {
        let ordinals = &self.prepared.candidate_ordinals;
        let context = LineContext {
            start: *ordinals.get(edge.start).ok_or_else(invalid)?,
            end: *ordinals.get(edge.end).ok_or_else(invalid)?,
            index,
        };
        Ok(CandidateLine {
            edge,
            context,
            source_start: self.candidates.get(edge.start).ok_or_else(invalid)?.offset,
            candidate: *self.candidates.get(edge.end).ok_or_else(invalid)?,
            is_last: edge.end.checked_add(1) == Some(self.candidates.len()),
        })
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
        let (placed, _, _) = self.place_line(
            &work.preparation(line),
            WideOffset::zero(),
            &mut Trace::off(),
        )?;
        Ok(placed.block_extent())
    }

    fn page_placements(
        &mut self,
        work: &mut Work<'_>,
        state: &State,
        line: CandidateLine,
    ) -> Result<Vec<Advance>, PageError> {
        let mut out = Vec::new();
        let at = state.at;
        let next = if at.used == 0_i32 { None } else { at.next() };
        for start in [Some(at), next].into_iter().flatten() {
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
            let range = line.source_start..line.candidate.offset;
            let Some(strip) = work.plan.line_space(start, (range, depth), active) else {
                continue;
            };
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
            out.push(
                state
                    .advance(work.plan, strip, (line, cost))
                    .ok_or(PageError::NoPlacement)?,
            );
        }
        Ok(out)
    }

    fn place_page(&mut self, work: &mut Work<'_>, path: Path) -> Result<PageLayout, PageError> {
        let mut result = PageLayout {
            layout: Layout::empty(),
            positions: Vec::new(),
            measures: Vec::new(),
            illustrations: Vec::new(),
        };
        let mut cursor = WideOffset::<Block>::zero();
        let mode = work.paragraph.writing_mode;
        for step in path.steps {
            work.paragraph.line_extent = step.measure;
            let position = work
                .plan
                .position(step.at, mode, step.inset)
                .ok_or(PageError::NoPlacement)?;
            for band in step.released {
                let picture = work
                    .plan
                    .picture(step.at, mode, band)
                    .ok_or(PageError::NoPlacement)?;
                result.illustrations.push(picture);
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
            cursor = cursor.advanced_by(depth);
            result.layout.lines.push(line);
            result.measures.push(step.measure);
            result.positions.push(position);
        }
        add_widow_diagnostic(&work.paragraph, &mut result.layout);
        Ok(result)
    }
}
