// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Line search: the indexed measurements against naive sums, the pruning bounds, and the search against an exhaustive oracle.

use alloc::{vec, vec::Vec};

use crate::axis::{BlockExtent, InlineExtent};
use crate::construct::Construct;
use crate::model::{Cluster, ClusterRole, Frame, ShapedText, Size, WritingMode};
use crate::paragraph::{Break, Paragraph, Widow};
use crate::pipeline::adjustment::{
    LineMeasure, append_line_end_reduction_site, append_table_reduction_sites, cluster_own_advance,
    effective_cluster_body_advance, push_reduction_site, width_after_available_reduction,
};
use crate::pipeline::composition::{
    Candidate, Composer, ExpansionSite, LineContext, Node, ParagraphInput, PreparedParagraph,
};
use crate::pipeline::cost::{
    COST_CEILING, DISCRETIONARY_CHARGE, NOTHING, UNREACHED, component_sum, cost_sum, line_badness,
    line_overrun, line_shortfall, paragraph_em,
};
use crate::pipeline::placement::{break_is_legal, line_head_indent, measure_line, widow_penalty};
use crate::pipeline::ruby::{
    class_of_cluster_with_style, is_western_word_space, sets_nothing_at_a_line_head,
};
use crate::pipeline::search::{
    WidthStep, check_limit, cluster_index_at_or_after, fast_measure_line, fast_minimum_width,
    fast_width_after_available_reduction, furiwake_cluster_range, is_internal_furiwake_offset,
    is_internal_jidori_boundary, jidori_cluster_range, line_adjustment_need, line_should_justify,
    range_sum, search_candidate_precedes, search_lower_bound_exceeds,
};
use crate::pipeline::special::{
    formula_break_penalty, half_inline_size, quarter_inline_size, warichu_break_penalty,
};
use crate::style::{
    AdjustmentPreference, HangingPunctuation, LineHeadOpeningBracket, ReductionTable, Style,
};
use crate::trace::SearchCost;

use super::{FixtureError, break_everywhere, equal, mapped_text, text};

/// A deliberately naive minimum width: the same sum `minimum_prefix` encodes, added one cluster at a time with no index at all.
///
/// `fast_minimum_width` is the only one of the three indexed measurements with no slow counterpart in shipped code — it exists solely to bound the search — so its oracle has to be written here.
/// That is the point of the idiom: a second implementation that is obviously correct and obviously too slow to ship.
fn oracle_minimum_width(paragraph: &Paragraph, style: &Style, start: usize, end: usize) -> i64 {
    let Some(last) = end.checked_sub(1) else {
        return 0;
    };
    let mut sum = 0_i64;
    for ordinal in start..last {
        if sets_nothing_at_a_line_head(paragraph, style, ordinal) {
            continue;
        }

        sum = sum
            .checked_add(i64::from(cluster_own_advance(paragraph, ordinal)))
            .expect("fixture width");
    }
    sum
}

/// A deliberately naive reduction capacity: what the whole ladder would find at every internal boundary, summed, plus whatever the line end can give up.
///
/// This is what `reduction_prefix` and `line_end_reduction` encode between them.
/// Summing them one boundary at a time is the same statement without the index.
fn oracle_reduction_capacity(
    paragraph: &Paragraph,
    style: &Style,
    start: usize,
    end: usize,
) -> i64 {
    let Some(last) = end.checked_sub(1) else {
        return 0;
    };
    let mut sites = Vec::new();
    let mut capacity = 0_i64;
    for ordinal in start..last {
        sites.clear();
        if ordinal
            .checked_add(1)
            .is_some_and(|next| next < paragraph.text.clusters().len())
        {
            if is_western_word_space(paragraph, ordinal) {
                let cluster = &paragraph.text.clusters()[ordinal];
                let room = effective_cluster_body_advance(paragraph, ordinal)
                    .checked_sub(quarter_inline_size(paragraph, cluster))
                    .expect("fixture compression")
                    .max(0_i32);
                push_reduction_site(
                    &mut sites,
                    crate::pipeline::composition::ReductionSite {
                        boundary: 0,
                        weight: crate::axis::segment_units(
                            cluster
                                .size_override()
                                .unwrap_or_else(|| paragraph.text.size())
                                .inline(),
                        ),
                        capacity: room,
                        stage: 1,
                        discrete: false,
                    },
                );
            }
            append_table_reduction_sites(
                ParagraphInput { paragraph, style },
                ordinal,
                0,
                &mut sites,
            );
        }
        for site in &sites {
            capacity = capacity
                .checked_add(i64::from(site.capacity))
                .expect("fixture capacity");
        }
    }
    sites.clear();
    append_line_end_reduction_site(ParagraphInput { paragraph, style }, last, 0, &mut sites);
    for site in &sites {
        capacity = capacity
            .checked_add(i64::from(site.capacity))
            .expect("fixture capacity");
    }
    capacity
}

/// Paragraphs whose lines can open at a cluster that sets nothing at a line head, before an opening bracket and before a middle dot: a Western word space, and a sentence-final mark's one em.
#[cfg(test)]
fn line_head_cases() -> Result<[(&'static str, Paragraph); 2], crate::InputError> {
    Ok([
        (
            "spaced-brackets",
            Paragraph::builder(
                mapped_text("a 「b ・c", Frame::Proportional, |ordinal, cluster| {
                    if matches!(ordinal, 2 | 5) {
                        cluster.with_frame(Frame::FullEm)
                    } else {
                        cluster
                    }
                })?,
                InlineExtent::from_units(4_000),
            )
            .build()?,
        ),
        (
            "sentence-final-one-em",
            Paragraph::builder(
                mapped_text(
                    "日？　・日？　「日",
                    Frame::FullEm,
                    |ordinal, cluster| {
                        if matches!(ordinal, 1 | 5) {
                            cluster.with_role(ClusterRole::SentenceTerminator)
                        } else {
                            cluster
                        }
                    },
                )?,
                InlineExtent::from_units(4_000),
            )
            .build()?,
        ),
    ])
}

#[cfg(test)]
fn indexed_paragraph(text: ShapedText) -> Result<Paragraph, crate::InputError> {
    Paragraph::builder(text, InlineExtent::from_units(4_000)).build()
}

/// Paragraphs that reach the indexed measurement path, chosen so the index has something different to encode in each.
fn indexed_cases() -> Result<Vec<(&'static str, Paragraph)>, crate::InputError> {
    let mut cases = vec![
        ("ideographic", indexed_paragraph(text("日本語組版処理")?)?),
        ("punctuation", indexed_paragraph(text("日、本。語（版）")?)?),
        (
            "western-spaces",
            indexed_paragraph(mapped_text(
                "a bc d ",
                Frame::Proportional,
                |_, cluster| cluster,
            )?)?,
        ),
        (
            "mixed-script",
            indexed_paragraph(mapped_text(
                "和文Latin和",
                Frame::Proportional,
                |_, cluster| cluster,
            )?)?,
        ),
        (
            "indented",
            Paragraph::builder(text("日本語組版処理")?, InlineExtent::from_units(4_000))
                .first_line_indent(InlineExtent::from_units(1_000))
                .build()?,
        ),
        (
            "vertical",
            Paragraph::builder(text("日本語組版処理")?, InlineExtent::from_units(4_000))
                .writing_mode(WritingMode::VerticalRl)
                .build()?,
        ),
        (
            "emphasis",
            Paragraph::builder(text("日本語組版")?, InlineExtent::from_units(4_000))
                .constructs([Construct::emphasis_dots(3..6, '・')])
                .build()?,
        ),
        (
            "tate-chu-yoko",
            Paragraph::builder(text("第12章です")?, InlineExtent::from_units(4_000))
                .constructs([Construct::tate_chu_yoko(3..5)])
                .writing_mode(WritingMode::VerticalRl)
                .build()?,
        ),
    ];
    cases.extend(line_head_cases()?);
    Ok(cases)
}

const INDEXED_PROFILES: [Style; 5] = [
    Style::jlreq_2020(),
    Style::book_2020(),
    Style::magazine_2020(),
    Style::newspaper_2020(),
    Style::jis_reading_2020(),
];

/// The indexed fast path and the naive one agree on **every** span, not only on whole paragraphs.
///
/// The search oracle below, `oracle_chosen`, established this idiom for line breaking: run a deliberately quadratic, obviously-correct implementation beside the indexed one and require identical answers.
/// The three prefix-sum measurements had only whole-paragraph spot checks, and a prefix index is exactly the kind of code whose off-by-one lives at an interior boundary — the first cluster of a line, the last, a line of one cluster — which a whole-paragraph check never visits.
///
/// This walks every `(start, end)` pair of every case under every published profile, at two line numbers so the first-line indent is exercised on both sides.
#[test]
fn indexed_measurement_matches_the_naive_sum_for_every_span() {
    let mut spans = 0_usize;
    for (name, paragraph) in indexed_cases().expect("valid indexed fixtures") {
        for style in &INDEXED_PROFILES {
            let mut composer = Composer::new();
            composer.prepare_candidates(&paragraph);
            composer.prepare_indexes(&paragraph, style);
            assert!(
                composer.prepared.fast_measure,
                "{name}: the case must reach the indexed path"
            );
            let clusters = paragraph.text.clusters();
            let source = paragraph.text.source().len();
            let offset = |ordinal: usize| -> usize {
                clusters
                    .get(ordinal)
                    .map_or(source, |cluster| cluster.range().start)
            };
            for end in 0..=clusters.len() {
                for start in 0..=end {
                    for line_number in [0_usize, 1] {
                        let input = LineContext {
                            start,
                            end,
                            index: line_number,
                        }
                        .with_style(&paragraph, style);
                        let indexed = fast_measure_line(&composer.prepared, input);
                        let naive = measure_line(
                            ParagraphInput {
                                paragraph: &paragraph,
                                style,
                            },
                            offset(start),
                            offset(end),
                            line_number,
                        )
                        .expect("valid measurement slice");
                        assert_eq!(
                            indexed, naive,
                            "{name}: measurement of clusters {start}..{end} on line \
                             {line_number} differs between the index and the naive sum"
                        );

                        for available in [0_i64, 1_000, 2_000, 4_000, 40_000] {
                            assert_eq!(
                                fast_width_after_available_reduction(
                                    &composer.prepared,
                                    input,
                                    LineMeasure {
                                        natural: indexed,
                                        available
                                    },
                                ),
                                width_after_available_reduction(
                                    ParagraphInput {
                                        paragraph: &paragraph,
                                        style
                                    },
                                    &(offset(start)..offset(end)),
                                    LineMeasure {
                                        natural: naive,
                                        available
                                    },
                                ),
                                "{name}: reduction of clusters {start}..{end} against \
                                 {available} differs between the index and the ladder"
                            );
                        }
                        spans = spans.checked_add(1).expect("fixture span count");
                    }
                }
            }
        }
    }

    assert!(spans > 2_000, "the sweep must be wide: {spans} spans");
}

/// The two indexes the search bounds itself with agree with recomputation.
///
/// `fast_minimum_width` and the reduction capacity never reach the caller — they only decide when the search may stop extending a line.
/// A wrong bound does not produce a wrong number anywhere a user can see; it silently drops the arrangement that would have won.
/// Nothing else in the workspace would notice.
#[test]
fn the_search_bounds_match_recomputation_for_every_span() {
    let style = Style::jlreq_2020();
    for (name, paragraph) in indexed_cases().expect("valid indexed fixtures") {
        let mut composer = Composer::new();
        composer.prepare_candidates(&paragraph);
        composer.prepare_indexes(&paragraph, &style);
        let clusters = paragraph.text.clusters().len();
        for end in 0..=clusters {
            for start in 0..=end {
                if composer.prepared.regular {
                    assert_eq!(
                        fast_minimum_width(&composer.prepared, start, end),
                        oracle_minimum_width(&paragraph, &style, start, end),
                        "{name}: the minimum-width bound for {start}..{end} was recomputed \
                         differently"
                    );
                }

                let Some(last) = end.checked_sub(1).filter(|_| start < end) else {
                    continue;
                };
                let indexed = range_sum(&composer.prepared.reduction_prefix, start, last)
                    .checked_add(
                        composer
                            .prepared
                            .line_end_reduction
                            .get(last)
                            .copied()
                            .unwrap_or(0),
                    )
                    .expect("fixture capacity");
                assert_eq!(
                    indexed,
                    oracle_reduction_capacity(&paragraph, &style, start, end),
                    "{name}: the reserved reduction capacity for {start}..{end} was \
                     recomputed differently"
                );
            }
        }
    }
}

struct Oracle<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    candidates: &'a [Candidate],
}

impl Oracle<'_> {
    fn edge(
        &self,
        start: usize,
        end: usize,
        line_number: usize,
    ) -> Result<SearchCost, crate::ComposeError> {
        let candidate = self.candidates[end];
        let measured = measure_line(
            ParagraphInput {
                paragraph: self.paragraph,
                style: self.style,
            },
            self.candidates[start].offset,
            candidate.offset,
            line_number,
        )?;
        let available = i64::from(self.paragraph.line_extent_units());
        let reduced_extent = width_after_available_reduction(
            ParagraphInput {
                paragraph: self.paragraph,
                style: self.style,
            },
            &(self.candidates[start].offset..candidate.offset),
            LineMeasure {
                natural: measured,
                available,
            },
        );
        let is_last = end.checked_add(1) == Some(self.candidates.len());
        let delta = available
            .checked_sub(reduced_extent)
            .expect("fixture slack");
        let mut rest = line_badness(
            line_shortfall(delta, paragraph_em(self.paragraph)),
            is_last,
            self.style.adjustment_preference(),
        );
        if candidate.discretionary {
            rest = component_sum(rest, DISCRETIONARY_CHARGE);
        }
        rest = component_sum(
            rest,
            warichu_break_penalty(self.paragraph, candidate.offset),
        );
        rest = component_sum(
            rest,
            formula_break_penalty(self.paragraph, candidate.offset),
        );
        if is_last {
            rest = component_sum(
                rest,
                widow_penalty(
                    self.paragraph.widow(),
                    self.paragraph,
                    self.candidates[start].offset,
                    candidate.offset,
                ),
            );
        }
        Ok(SearchCost {
            overrun: line_overrun(delta),
            rest,
        })
    }
}

fn oracle_chosen(
    paragraph: &Paragraph,
    style: &Style,
    candidates: &[Candidate],
) -> Result<Vec<usize>, crate::ComposeError> {
    let oracle = Oracle {
        paragraph,
        style,
        candidates,
    };
    let mut nodes = vec![
        Node {
            cost: UNREACHED,
            edge: NOTHING,
            previous: 0,
            line_count: 0,
        };
        candidates.len()
    ];
    nodes[0] = Node {
        cost: NOTHING,
        edge: NOTHING,
        previous: 0,
        line_count: 0,
    };
    for end in 1..candidates.len() {
        let candidate = candidates[end];
        if !candidate.mandatory && !break_is_legal(paragraph, style, candidate.offset) {
            continue;
        }
        for start in 0..end {
            if nodes[start].cost == UNREACHED
                || candidates[start..end]
                    .iter()
                    .skip(1)
                    .any(|inner| inner.mandatory)
            {
                continue;
            }
            let line_number = nodes[start].line_count;
            let edge = oracle.edge(start, end, line_number)?;
            let cost = cost_sum(nodes[start].cost, edge);
            if cost < nodes[end].cost {
                nodes[end] = Node {
                    cost,
                    edge,
                    previous: start,
                    line_count: line_number
                        .checked_add(1)
                        .expect("at most one line per cluster"),
                };
            }
        }
    }
    let mut chosen = Vec::new();
    let mut cursor = nodes.len().checked_sub(1).expect("initial node");
    chosen.push(cursor);
    while cursor != 0 {
        cursor = nodes[cursor].previous;
        chosen.push(cursor);
    }
    chosen.reverse();
    Ok(chosen)
}

#[test]
fn prepared_and_composer_reset_clear_every_cached_field() {
    let mut prepared = PreparedParagraph::new();
    prepared.candidate_ordinals.push(1);
    prepared.legal_candidates.push(true);
    prepared.natural_prefix.push(2);
    prepared.minimum_prefix.push(3);
    prepared.reduction_prefix.push(4);
    prepared.line_end_reduction.push(5);
    prepared.regular = true;
    prepared.clear();
    assert_eq!(prepared.candidate_ordinals, []);
    assert_eq!(prepared.legal_candidates, []);
    assert_eq!(prepared.natural_prefix, []);
    assert_eq!(prepared.minimum_prefix, []);
    assert_eq!(prepared.reduction_prefix, []);
    assert_eq!(prepared.line_end_reduction, []);
    assert!(!prepared.regular);
}

#[test]
fn composer_reset_clears_every_cached_field() {
    let mut composer = Composer::new();
    composer.transitions = 9;
    composer.candidates.push(Candidate {
        offset: 1,
        mandatory: false,
        discretionary: true,
    });
    composer.nodes.push(Node {
        cost: SearchCost {
            overrun: 0,
            rest: 1,
        },
        edge: NOTHING,
        previous: 2,
        line_count: 3,
    });
    composer.natural_nodes.push(Node {
        cost: NOTHING,
        edge: NOTHING,
        previous: 0,
        line_count: 0,
    });
    composer.chosen.push(1);
    composer.line_advances.push(2_i32);
    composer.line_adjustments.push(3_i32);
    composer
        .line_scratch
        .expansion_sites
        .push(ExpansionSite::None);
    composer.line_scratch.construct_ordinals.push(4);
    composer.line_scratch.distribution.assigned.push(5);
    composer.prepared.regular = true;
    composer.reset_for_call();
    assert_eq!(composer.transitions, 0);
    assert!(composer.candidates.is_empty());
    assert!(composer.nodes.is_empty());
    assert!(composer.natural_nodes.is_empty());
    assert_eq!(composer.chosen, []);
    assert_eq!(composer.line_advances, []);
    assert_eq!(composer.line_adjustments, []);
    assert_eq!(composer.line_scratch.expansion_sites, []);
    assert_eq!(composer.line_scratch.construct_ordinals, []);
    assert_eq!(composer.line_scratch.distribution.assigned, []);
    assert!(!composer.prepared.regular);
    assert!(!composer.prepared.fast_measure);
}

#[test]
fn numeric_prefix_and_limit_helpers_have_inclusive_edges() {
    assert!(
        check_limit(crate::CompositionResource::Clusters, 3, 3).is_ok(),
        "the declared limit is inclusive"
    );
    let error =
        check_limit(crate::CompositionResource::Clusters, 3, 4).expect_err("one past the limit");
    assert_eq!(
        error.resource_limit(),
        Some((crate::CompositionResource::Clusters, 3, 4))
    );
}

#[test]
fn the_index_rejects_overdrawn_and_overflowing_steps() {
    let step = |capacity| WidthStep {
        own: 50,
        natural: 70,
        capacity,
    };
    let margin = i64::from(i32::MAX).checked_mul(3).expect("three metrics");
    let limit = i64::MAX.checked_sub(margin).expect("room for the line end");
    let past = limit.checked_add(1).expect("one unit of the margin");
    assert_eq!(step(30).minimum(limit), Some(40));
    for (through, capacity) in [(past, 30), (i64::MAX, 0), (70, 71), (70, -1)] {
        assert_eq!(step(capacity).minimum(through), None);
    }
    assert_eq!(fast_minimum_width(&PreparedParagraph::new(), 0, 3), 0);
}

#[test]
fn a_stop_at_the_metric_limit_also_prices_every_earlier_start() {
    for advance in [
        i32::MAX - 251_i32,
        i32::MAX - 250_i32,
        i32::MAX - 100_i32,
        i32::MAX,
    ] {
        let text = glyph_text(&[
            Glyph::new('月', full_frame(1)),
            Glyph::new(' ', proportional(500)),
            Glyph::new('日', full_frame(advance)),
            Glyph::new('A', proportional(0)),
            Glyph::new('。', full_frame(1_000)),
        ])
        .expect("valid clusters");
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(1_000))
            .build()
            .expect("valid paragraph");
        for table in [
            ReductionTable::Table3,
            ReductionTable::Table4,
            ReductionTable::Table5,
        ] {
            for hanging in [HangingPunctuation::None, HangingPunctuation::Hanging] {
                let style = Style::builder()
                    .reduction_table(table)
                    .hanging_punctuation(hanging)
                    .build()
                    .expect("supported line end");
                let mut composer = Composer::new();
                composer.prepare_candidates(&paragraph);
                composer.prepare_indexes(&paragraph, &style);
                let index = &composer.prepared;
                assert!(index.regular);
                assert!(fast_minimum_width(index, 2, 4) > 0);
                for end in 1..=5 {
                    for start in 0..end {
                        let line = LineContext {
                            start,
                            end,
                            index: 0,
                        }
                        .with_style(&paragraph, &style);
                        let natural = fast_measure_line(index, line);
                        let reduced = fast_width_after_available_reduction(
                            index,
                            line,
                            LineMeasure {
                                natural,
                                available: 0,
                            },
                        );
                        for cut in start..end {
                            assert!(fast_minimum_width(index, cut, end) <= reduced);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn numeric_prefix_helpers_keep_range_edges() {
    let prefix = [0, 2, 5, 9];
    assert_eq!(range_sum(&prefix, 1, 3), 7);
    assert_eq!(range_sum(&prefix, 2, 2), 0);
    assert_eq!(range_sum(&prefix, 0, 9), i64::MAX);
    let prepared = PreparedParagraph {
        minimum_prefix: prefix.to_vec(),
        ..PreparedParagraph::new()
    };
    assert_eq!(fast_minimum_width(&prepared, 1, 3), 3);
    assert_eq!(fast_minimum_width(&prepared, 1, 0), 0);

    let paragraph =
        break_everywhere("abc", 3_000, WritingMode::HorizontalTb).expect("valid indexed paragraph");
    assert_eq!(cluster_index_at_or_after(&paragraph, 0), 0);
    assert_eq!(cluster_index_at_or_after(&paragraph, 1), 1);
    assert_eq!(cluster_index_at_or_after(&paragraph, 2), 2);
    assert_eq!(cluster_index_at_or_after(&paragraph, 3), 3);
    assert_eq!(cluster_index_at_or_after(&paragraph, 4), 3);
}

#[test]
fn candidate_order_compares_cost_then_previous_start() {
    let cost = |overrun: u64, rest: u64| SearchCost { overrun, rest };
    let current = Node {
        cost: cost(0, 10),
        edge: NOTHING,
        previous: 3,
        line_count: 9,
    };
    assert!(search_candidate_precedes(cost(0, 9), 99, current));
    assert!(search_candidate_precedes(cost(0, 10), 2, current));
    assert!(!search_candidate_precedes(cost(0, 10), 3, current));
    assert!(!search_candidate_precedes(cost(0, 10), 4, current));
    assert!(!search_candidate_precedes(cost(0, 11), 0, current));
    assert!(
        !search_candidate_precedes(cost(1, 0), 0, current),
        "any overrun loses to none, whatever the rest"
    );
    let unreached = Node {
        cost: UNREACHED,
        edge: NOTHING,
        previous: 0,
        line_count: 0,
    };
    assert!(search_candidate_precedes(
        cost(COST_CEILING, COST_CEILING),
        usize::MAX,
        unreached
    ));
}

#[test]
fn search_bounds_only_prune_strictly_worse_overruns() {
    let cost = |overrun: u64, rest: u64| SearchCost { overrun, rest };
    assert!(!search_lower_bound_exceeds(10, 10, cost(0, 0)));
    assert!(!search_lower_bound_exceeds(9, 10, cost(0, 0)));
    assert!(search_lower_bound_exceeds(11, 10, cost(0, u64::MAX)));
    assert!(
        !search_lower_bound_exceeds(11, 10, cost(1, 0)),
        "an equal overrun can still win on the rest"
    );
    assert!(search_lower_bound_exceeds(12, 10, cost(1, 0)));
    assert!(!search_lower_bound_exceeds(i64::MAX, 10, UNREACHED));
}

#[test]
fn justification_requires_surplus_and_more_than_one_cluster() {
    assert!(line_should_justify(crate::Alignment::Justify, false, 1, 2));
    assert!(!line_should_justify(crate::Alignment::Justify, true, 1, 2));
    assert!(!line_should_justify(crate::Alignment::Justify, false, 0, 2));
    assert!(!line_should_justify(crate::Alignment::Justify, false, 1, 1));
    assert!(!line_should_justify(crate::Alignment::Start, false, 1, 2));
    assert_eq!(line_adjustment_need(-1, false), -1);
    assert_eq!(line_adjustment_need(0, true), 0);
    assert_eq!(line_adjustment_need(1, true), 1);
    assert_eq!(line_adjustment_need(1, false), 0);
}

#[test]
fn indexed_and_special_search_charge_exact_transition_work() {
    let regular = Paragraph::builder(
        text("AB").expect("valid regular text"),
        InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid regular paragraph");
    let mut composer = Composer::new();
    composer
        .compose(&regular, &Style::default())
        .expect("regular search succeeds");
    assert_eq!(composer.search_transitions(), 1);

    let formula = Paragraph::builder(
        text("AB").expect("valid formula text"),
        InlineExtent::from_units(4_000),
    )
    .constructs([Construct::formula(0..2)])
    .build()
    .expect("valid non-regular paragraph");
    composer
        .compose(&formula, &Style::default())
        .expect("special search succeeds");
    assert_eq!(composer.search_transitions(), 4);
}

#[test]
fn fast_measure_trims_leading_space_only_when_it_is_not_also_trailing() {
    fn assert_fast_matches_full(source: &str, expected: i64) -> Result<(), FixtureError> {
        let paragraph = Paragraph::builder(
            mapped_text(source, Frame::Proportional, |_, cluster| cluster)?,
            InlineExtent::from_units(4_000),
        )
        .build()?;
        let style = Style::default();
        let mut composer = Composer::new();
        composer.prepare_candidates(&paragraph);
        composer.prepare_indexes(&paragraph, &style);
        equal(
            &composer.prepared.regular,
            &true,
            "proportional fixture reaches regular search",
        )?;
        let cluster_end = paragraph.text.clusters().len();
        equal(
            &measure_line(
                ParagraphInput {
                    paragraph: &paragraph,
                    style: &style,
                },
                0,
                source.len(),
                0,
            )?,
            &expected,
            "full proportional measurement",
        )?;
        equal(
            &fast_measure_line(
                &composer.prepared,
                super::styled_line(&paragraph, &style, &(0..cluster_end)),
            ),
            &expected,
            "fast proportional measurement",
        )
    }

    assert_fast_matches_full(" ", 0).expect("single space measurements agree");
    assert_fast_matches_full(" A", 1_000).expect("leading space measurements agree");
}

fn static_construct_cases() -> Result<[Paragraph; 5], crate::InputError> {
    const MEASURE: i32 = 4_000;
    const ATTACHMENT_BASE: core::ops::Range<usize> = 1..2;
    const FORMULA_BASE: core::ops::Range<usize> = 0..3;
    const SIDEWAYS_BASE: core::ops::Range<usize> = 1..3;
    Ok([
        Paragraph::builder(text("ABC")?, InlineExtent::from_units(MEASURE))
            .constructs([Construct::emphasis_dots(ATTACHMENT_BASE, '・')])
            .build()?,
        Paragraph::builder(text("ABC")?, InlineExtent::from_units(MEASURE))
            .constructs([Construct::reference_mark(ATTACHMENT_BASE, text("*")?)])
            .build()?,
        Paragraph::builder(text("ABC")?, InlineExtent::from_units(MEASURE))
            .constructs([Construct::script(ATTACHMENT_BASE, text("x")?)])
            .build()?,
        Paragraph::builder(text("A=B")?, InlineExtent::from_units(MEASURE))
            .constructs([Construct::formula(FORMULA_BASE)])
            .build()?,
        Paragraph::builder(text("ABC")?, InlineExtent::from_units(MEASURE))
            .constructs([Construct::tate_chu_yoko(SIDEWAYS_BASE)])
            .writing_mode(WritingMode::VerticalRl)
            .build()?,
    ])
}

#[test]
fn static_construct_prefixes_match_full_measurement_and_keep_legacy_charges() {
    let style = Style::default();
    for paragraph in static_construct_cases().expect("valid static construct fixtures") {
        let mut composer = Composer::new();
        composer.prepare_candidates(&paragraph);
        composer.prepare_indexes(&paragraph, &style);
        assert!(composer.prepared.fast_measure);
        assert!(!composer.prepared.regular);
        let cluster_end = paragraph.text.clusters().len();
        let measured = measure_line(
            ParagraphInput {
                paragraph: &paragraph,
                style: &style,
            },
            0,
            paragraph.text.source().len(),
            0,
        )
        .expect("valid static construct measurement");
        let fast = fast_measure_line(
            &composer.prepared,
            super::styled_line(&paragraph, &style, &(0..cluster_end)),
        );
        assert_eq!(fast, measured);
        for available in [1_000_i64, 4_000] {
            assert_eq!(
                fast_width_after_available_reduction(
                    &composer.prepared,
                    super::styled_line(&paragraph, &style, &(0..cluster_end)),
                    LineMeasure {
                        natural: fast,
                        available
                    },
                ),
                width_after_available_reduction(
                    ParagraphInput {
                        paragraph: &paragraph,
                        style: &style
                    },
                    &(0..paragraph.text.source().len()),
                    LineMeasure {
                        natural: measured,
                        available
                    },
                )
            );
        }
    }
}

#[test]
fn construct_cluster_ranges_and_internal_boundaries_are_exact() {
    let furiwake = Paragraph::builder(
        text("abc").expect("valid furiwake text"),
        InlineExtent::from_units(3_000),
    )
    .breaks([Break::allowed(1)])
    .constructs([Construct::furiwake(0..2, 2, BlockExtent::from_units(17))])
    .build()
    .expect("valid furiwake");
    assert_eq!(
        furiwake_cluster_range(&furiwake, 0),
        Some((0..2, 2, BlockExtent::from_units(17)))
    );
    assert_eq!(
        furiwake_cluster_range(&furiwake, 1),
        Some((0..2, 2, BlockExtent::from_units(17)))
    );
    assert_eq!(furiwake_cluster_range(&furiwake, 2), None);
    assert!(!is_internal_furiwake_offset(&furiwake, 0));
    assert!(is_internal_furiwake_offset(&furiwake, 1));
    assert!(!is_internal_furiwake_offset(&furiwake, 2));

    let jidori = Paragraph::builder(
        text("abc").expect("valid jidori text"),
        InlineExtent::from_units(3_000),
    )
    .constructs([Construct::jidori(0..2, 3)])
    .build()
    .expect("valid jidori");
    assert_eq!(jidori_cluster_range(&jidori, 0), Some((0..2, 3)));
    assert_eq!(jidori_cluster_range(&jidori, 1), Some((0..2, 3)));
    assert_eq!(jidori_cluster_range(&jidori, 2), None);
    assert!(is_internal_jidori_boundary(&jidori, 0));
    assert!(!is_internal_jidori_boundary(&jidori, 1));
    assert!(!is_internal_jidori_boundary(&jidori, 3));
}

#[test]
fn optimal_search_uses_the_whole_paragraph() {
    let source = "日本語組版";
    let paragraph = Paragraph::builder(
        text(source).expect("valid search text"),
        InlineExtent::from_units(4_000),
    )
    .breaks(
        source
            .char_indices()
            .skip(1)
            .map(|(offset, _)| Break::allowed(offset)),
    )
    .widow(Widow::MinimumClusters(2))
    .build()
    .expect("valid paragraph");
    let layout = crate::compose(&paragraph, &Style::default()).expect("composition succeeds");
    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.lines()[0].clusters().len(), 3);
}

#[test]
fn a_saturated_step_keeps_the_earlier_break() {
    let text = glyph_text(&[
        Glyph::new('月', full_frame(1)),
        Glyph::new('日', full_frame(i32::MAX)),
        Glyph::new('A', proportional(1)),
    ])
    .expect("valid clusters");
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(i32::MAX - 100))
        .breaks([Break::allowed("月".len())])
        .build()
        .expect("one optional break");
    let style = Style::builder()
        .reduction_table(ReductionTable::Table3)
        .build()
        .expect("Table 3");
    let mut pruned = Composer::new();
    let mut full = Composer::new();
    full.exhaustive = true;
    pruned.compose(&paragraph, &style).expect("regular search");
    full.compose(&paragraph, &style).expect("exhaustive search");
    let oracle = oracle_chosen(&paragraph, &style, &full.candidates).expect("valid spans");
    assert_eq!(oracle, [0, 2]);
    assert_eq!(full.chosen, oracle);
    assert_eq!(pruned.chosen, oracle);
}

#[test]
fn indexed_search_matches_the_quadratic_oracle_across_profiles_and_directions() {
    let styles = [
        Style::jlreq_2020(),
        Style::book_2020(),
        Style::magazine_2020(),
        Style::newspaper_2020(),
        Style::jis_reading_2020(),
    ];
    for mode in WritingMode::ALL {
        for style in styles {
            for extent in [1_000_i32, 2_000_i32, 3_000_i32, 4_000_i32] {
                let paragraph =
                    break_everywhere("日（A）本、語", extent, mode).expect("valid oracle fixture");
                let mut composer = Composer::new();
                composer
                    .compose(&paragraph, &style)
                    .expect("small oracle fixture is within limits");
                let oracle = oracle_chosen(&paragraph, &style, &composer.candidates)
                    .expect("valid oracle fixture edges");
                assert_eq!(composer.chosen, oracle, "mode={mode:?}, extent={extent}");
            }
        }
    }
}

#[test]
fn the_search_oracle_propagates_the_actual_measurement_refusal() {
    let source = "日本";
    let first_end = "日".len();
    let reading = text("にほんごく").expect("valid oracle reading");
    let reading_end = reading.source().len();
    let ruby = crate::Ruby::new(
        crate::RubyKind::Group,
        0..source.len(),
        reading,
        [crate::RubyRun::new(0..source.len(), 0..reading_end)],
    )
    .expect("valid group Ruby fixture");
    let mut paragraph = Paragraph::builder(
        text(source).expect("valid oracle text"),
        InlineExtent::from_units(4_000),
    )
    .constructs([Construct::ruby(ruby)])
    .build()
    .expect("valid oracle paragraph fixture");
    let advance = paragraph.text.size().inline();
    paragraph.text.clusters = vec![
        Cluster::new(0..first_end, advance),
        Cluster::new(first_end..first_end, advance),
    ];
    let style = Style::jlreq_2020();
    let candidates = [
        Candidate {
            offset: 0,
            mandatory: false,
            discretionary: false,
        },
        Candidate {
            offset: source.len(),
            mandatory: true,
            discretionary: false,
        },
    ];
    let oracle = Oracle {
        paragraph: &paragraph,
        style: &style,
        candidates: &candidates,
    };
    assert_eq!(
        oracle.edge(0, 1, 0),
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        )),
        "an invalid source must be refused before an edge cost is constructed"
    );
    assert_eq!(
        oracle_chosen(&paragraph, &style, &candidates),
        Err(crate::ComposeError::Invariant(
            crate::InvariantId::ClusterSourceInvalid
        )),
        "the exhaustive oracle must preserve its edge's typed refusal"
    );
}

/// The index's line-head entry is everything the boundary after a cluster that sets nothing at a line head offers, and zero for every other cluster.
///
/// Under Table 3 the boundary after a Western word space before an opening bracket offers the bracket's half em, and the boundary after the one em a sentence-final mark carries offers a middle dot's quarter em before it.
/// A line that opens at either cluster set neither amount, so the index takes the whole boundary away there, as `collect_reduction_sites` does by not pushing it (`docs/decisions/nothing-before-the-line-head.md`).
/// Both clusters count zero toward the own-advance floor, because at a line head they are set with no width.
#[test]
fn the_line_head_reduction_is_the_whole_boundary_after_a_cluster_that_sets_nothing() {
    let spaced = Paragraph::builder(
        glyph_text(&[
            Glyph::new('A', proportional(500)),
            Glyph::new(' ', proportional(250)),
            Glyph::new('「', Cluster::new(0..0, InlineExtent::from_units(1_000))),
            Glyph::new('亜', Cluster::new(0..0, InlineExtent::from_units(1_000))),
        ])
        .expect("valid spaced glyphs"),
        InlineExtent::from_units(2_000),
    )
    .breaks([Break::allowed(1), Break::allowed(2)])
    .build()
    .expect("valid spaced paragraph");
    let mut spaced_composer = Composer::new();
    spaced_composer.prepare_candidates(&spaced);
    spaced_composer.prepare_indexes(&spaced, &Style::default());
    assert_eq!(
        spaced_composer.prepared.minimum_prefix,
        [0, 500, 500, 1_000, 2_000]
    );
    assert_eq!(
        spaced_composer.prepared.reduction_prefix,
        [0, 0, 500, 500, 500],
        "Table 3 offers the half em before the bracket where the space stands inside a line"
    );
    assert_eq!(
        spaced_composer.prepared.line_head_reduction,
        [0, 500, 0, 0],
        "a line that opens at the space set no half em before the bracket, so it offers none"
    );

    let em = Paragraph::builder(
        glyph_text(&[
            Glyph::new('日', Cluster::new(0..0, InlineExtent::from_units(1_000))),
            Glyph::new(
                '？',
                Cluster::new(0..0, InlineExtent::from_units(1_000))
                    .with_role(ClusterRole::SentenceTerminator),
            ),
            Glyph::new('　', Cluster::new(0..0, InlineExtent::from_units(1_000))),
            Glyph::new('・', Cluster::new(0..0, InlineExtent::from_units(1_000))),
            Glyph::new('日', Cluster::new(0..0, InlineExtent::from_units(1_000))),
        ])
        .expect("valid sentence-final glyphs"),
        InlineExtent::from_units(4_000),
    )
    .breaks([Break::allowed(6)])
    .build()
    .expect("valid one-em paragraph");
    let mut em_composer = Composer::new();
    em_composer.prepare_candidates(&em);
    em_composer.prepare_indexes(&em, &Style::default());
    assert_eq!(
        em_composer.prepared.minimum_prefix,
        [0, 1_000, 2_000, 2_000, 2_500, 3_500],
        "the one em counts zero, and the middle dot counts the half em of its body"
    );
    assert_eq!(
        em_composer.prepared.line_head_reduction,
        [0, 0, 250, 0, 0],
        "a line that opens at the one em set no quarter em before the middle dot, so it offers none"
    );
}

/// No line is narrower than the own-advance floor the search prunes on, whatever it gives back.
///
/// `fast_minimum_width` is a floor only because no line-head indent is below zero, a cluster that sets nothing at a line head takes the boundary after it with it, and every other reduction site gives back no more than the line set.
/// This asks it of every span of the paragraphs that once broke each of those, at every measure that makes the line give back what it can, on the first line and on a later one, under every reduction table and every bracket pattern.
#[test]
fn no_line_is_narrower_than_the_floor_the_search_prunes_on() {
    let mut paragraphs = vec![
        narrow_head_bracket(false).expect("valid proportional narrow bracket"),
        narrow_head_bracket(true).expect("valid full-em narrow bracket"),
    ];
    paragraphs.extend(
        line_head_cases()
            .expect("valid line-head cases")
            .map(|(_, paragraph)| paragraph),
    );
    let mut spans = 0_usize;
    for paragraph in &paragraphs {
        for table in [
            ReductionTable::Table3,
            ReductionTable::Table4,
            ReductionTable::Table5,
        ] {
            match table {
                ReductionTable::Table3 | ReductionTable::Table4 | ReductionTable::Table5 => {},
            }
            for pattern in [
                LineHeadOpeningBracket::Pattern1,
                LineHeadOpeningBracket::Pattern2,
                LineHeadOpeningBracket::Pattern3,
            ] {
                match pattern {
                    LineHeadOpeningBracket::Pattern1
                    | LineHeadOpeningBracket::Pattern2
                    | LineHeadOpeningBracket::Pattern3 => {},
                }
                let style = Style::builder()
                    .reduction_table(table)
                    .line_head_opening_bracket(pattern)
                    .build()
                    .expect("consistent floor style");
                let mut composer = Composer::new();
                composer.prepare_candidates(paragraph);
                composer.prepare_indexes(paragraph, &style);
                let clusters = paragraph.text.clusters().len();
                for end in 1..=clusters {
                    for start in 0..end {
                        for line_number in [0_usize, 1] {
                            let natural = fast_measure_line(
                                &composer.prepared,
                                LineContext {
                                    start,
                                    end,
                                    index: line_number,
                                }
                                .with_style(paragraph, &style),
                            );
                            let reduced = fast_width_after_available_reduction(
                                &composer.prepared,
                                LineContext {
                                    start,
                                    end,
                                    index: line_number,
                                }
                                .with_style(paragraph, &style),
                                LineMeasure {
                                    natural,
                                    available: 0,
                                },
                            );
                            assert!(
                                reduced >= fast_minimum_width(&composer.prepared, start, end),
                                "{:?} {table:?} {pattern:?}: clusters {start}..{end} on line {line_number} give back to {reduced}, below the floor",
                                paragraph.text.source()
                            );
                            spans = spans
                                .checked_add(1)
                                .expect("a count of a few hundred spans");
                        }
                    }
                }
            }
        }
    }
    assert!(spans > 500, "the sweep must be wide: {spans} spans");
}

/// One cluster of a generated paragraph: its character, and a cluster stating the advance, frame, size and role it is shaped with, whose range [`glyph_text`] replaces.
#[derive(Debug, Clone)]
struct Glyph {
    character: char,
    cluster: Cluster,
}

impl Glyph {
    const fn new(character: char, cluster: Cluster) -> Self {
        Self { character, cluster }
    }
}

/// A cluster shaped on the proportional frame, before [`glyph_text`] gives it a range.
fn proportional(units: i32) -> Cluster {
    Cluster::new(0..0, InlineExtent::from_units(units)).with_frame(Frame::Proportional)
}

fn full_frame(units: i32) -> Cluster {
    Cluster::new(0..0, InlineExtent::from_units(units))
}

/// A text of one cluster per glyph, at an em of 1,000 on the full-em frame, each cluster shaped and given a role as its glyph states.
fn glyph_text(glyphs: &[Glyph]) -> Result<ShapedText, crate::InputError> {
    let mut source = alloc::string::String::new();
    let mut clusters = Vec::new();
    for glyph in glyphs {
        let start = source.len();
        source.push(glyph.character);
        let mut cluster = Cluster::new(
            start..source.len(),
            InlineExtent::from_units(glyph.cluster.advance_units()),
        );
        if let Some(frame) = glyph.cluster.frame_override() {
            cluster = cluster.with_frame(frame);
        }
        if let Some(size) = glyph.cluster.size_override() {
            cluster = cluster.with_size(size);
        }
        if let Some(role) = glyph.cluster.role() {
            cluster = cluster.with_role(role);
        }
        clusters.push(cluster);
    }
    ShapedText::new(
        source,
        Size::square(super::FIXTURE_EM)?,
        Frame::FullEm,
        clusters,
    )
}

/// The paragraph that found two defects: an opening bracket of 100 at the head of the first line, clusters of 100, 1,100 and 100 after it, a measure of 1,000, and a break after the second and the third cluster.
///
/// Under pattern 3 with no first-line indent the first line's head indent was the indent of zero less half the bracket's em, −500, which set the bracket before the line's origin and the whole paragraph 900 wide on one line.
/// Weighing the start after the second cluster for the end of the text, the search once took the floor of that line, 1,100, as the floor of every line from an earlier start, and never weighed the one-line arrangement.
/// Pattern 3 now takes no more than the first-line indent holds, so the head indent is zero, no line is narrower than its clusters, and the paragraph is three lines, the second past the measure by the 100 that `以` alone is.
/// On the proportional frame the bracket is `「`, which Appendix A lists in cl-01 alone; `（` is not listed, and its Wide decomposition `(` is set as a Western character on that frame.
/// On the full-em frame it is `（`, whose advance of 100 the frame contradicts, which the search reads as it stands.
#[cfg(test)]
fn narrow_head_bracket(on_full_em: bool) -> Result<Paragraph, crate::InputError> {
    let bracket = if on_full_em {
        Glyph::new('（', Cluster::new(0..0, InlineExtent::from_units(100)))
    } else {
        Glyph::new('「', proportional(100))
    };
    Paragraph::builder(
        glyph_text(&[
            bracket,
            Glyph::new('亜', Cluster::new(0..0, InlineExtent::from_units(100))),
            Glyph::new('以', Cluster::new(0..0, InlineExtent::from_units(1_100))),
            Glyph::new('宇', Cluster::new(0..0, InlineExtent::from_units(100))),
        ])?,
        InlineExtent::from_units(1_000),
    )
    .breaks([Break::allowed(6), Break::allowed(9)])
    .build()
}

fn pattern_three() -> Result<Style, crate::style::StyleError> {
    Style::builder()
        .line_head_opening_bracket(LineHeadOpeningBracket::Pattern3)
        .build()
}

fn head_indent(paragraph: &Paragraph, style: &Style, span: (usize, usize), index: usize) -> i32 {
    line_head_indent(
        paragraph,
        style,
        LineContext {
            start: span.0,
            end: span.1,
            index,
        },
    )
}

#[test]
fn a_collapsed_word_space_does_not_hide_the_line_head_bracket() {
    let paragraph = Paragraph::builder(
        glyph_text(&[
            Glyph::new(' ', proportional(250)),
            Glyph::new('「', Cluster::new(0..0, InlineExtent::from_units(1_000))),
        ])
        .expect("valid spaced-bracket glyphs"),
        InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid spaced-bracket paragraph");
    let style = Style::builder()
        .line_head_opening_bracket(LineHeadOpeningBracket::Pattern2)
        .build()
        .expect("consistent pattern-2 style");

    assert_eq!(head_indent(&paragraph, &style, (0, 2), 1), 500_i32);
    assert_eq!(head_indent(&paragraph, &style, (0, 1), 1), 0_i32);
}

#[test]
fn pattern_three_takes_no_more_than_the_first_line_indent_holds() {
    let style = pattern_three().expect("consistent pattern-3 style");
    for (indent, head) in [
        (0_i32, 0_i32),
        (200_i32, 0_i32),
        (500_i32, 0_i32),
        (700_i32, 200_i32),
        (1_000_i32, 500_i32),
    ] {
        let paragraph = Paragraph::builder(
            glyph_text(&[
                Glyph::new('「', proportional(100)),
                Glyph::new('亜', Cluster::new(0..0, InlineExtent::from_units(1_000))),
            ])
            .expect("valid indented glyphs"),
            InlineExtent::from_units(4_000),
        )
        .first_line_indent(InlineExtent::from_units(indent))
        .build()
        .expect("valid indented paragraph");
        assert_eq!(
            head_indent(&paragraph, &style, (0, 2), 0),
            head,
            "a first-line indent of {indent} under pattern 3"
        );
        assert_eq!(
            head_indent(&paragraph, &style, (0, 2), 1),
            0_i32,
            "pattern 3 sets a wrapped line's bracket tentsuki"
        );
    }

    for on_full_em in [false, true] {
        let paragraph = narrow_head_bracket(on_full_em).expect("valid narrow-head bracket fixture");
        let mut pruned = Composer::new();
        let layout = pruned
            .compose(&paragraph, &style)
            .expect("the narrow-bracket paragraph composes");
        assert_eq!(
            pruned.chosen,
            [0, 1, 2, 3],
            "full-em={on_full_em}: 「亜 | 以 | 宇, the least that runs past the measure"
        );
        assert_eq!(layout.lines()[0].clusters()[0].inline().units(), 0_i32);
        assert_eq!(layout.lines()[0].inline_extent().units(), 200_i32);
        assert_eq!(
            pruned.nodes[3].cost,
            SearchCost {
                overrun: 100,
                rest: 33_597_504,
            },
            "以 alone runs 100 past; the first line is 576 parts short and the last 648"
        );
        assert_eq!(
            layout
                .diagnostics()
                .iter()
                .filter(|diagnostic| diagnostic.code() == "layout.overfull")
                .map(crate::layout::Diagnostic::range)
                .collect::<Vec<_>>(),
            [Some(6..9)],
            "full-em={on_full_em}: the line of 以 alone is reported past the measure"
        );

        let mut exhaustive = Composer::new();
        exhaustive.exhaustive = true;
        exhaustive
            .compose(&paragraph, &style)
            .expect("the narrow-bracket paragraph composes exhaustively");
        assert_eq!(pruned.chosen, exhaustive.chosen);
    }
}

/// A deterministic stream of choices, the Lehmer generator with multiplier 48,271 modulo 2^31 − 1.
///
/// A state is always from 1 to 2^31 − 2, so the product of a state and the multiplier stays below 2^47.
struct Choices(u64);

impl Choices {
    fn below(&mut self, count: usize) -> Result<usize, FixtureError> {
        const MULTIPLIER: u64 = 48_271;
        const MODULUS: u64 = 2_147_483_647;
        self.0 = self.0.checked_mul(MULTIPLIER).ok_or(FixtureError::Missing(
            "a state below 2^31 times the multiplier is below 2^47",
        ))? % MODULUS;
        let count = u64::try_from(count)
            .map_err(|error| FixtureError::Difference(alloc::format!("choice count: {error}")))?;
        usize::try_from(self.0.checked_rem(count).unwrap_or(0))
            .map_err(|error| FixtureError::Difference(alloc::format!("choice index: {error}")))
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> Result<T, FixtureError> {
        items
            .get(self.below(items.len())?)
            .cloned()
            .ok_or(FixtureError::Missing("a nonempty choice list"))
    }
}

/// The clusters a generated paragraph is made of, the first six the ones it may open with.
///
/// Opening brackets narrower than half their em, on a proportional frame or at a larger size than the paragraph's, are what once took a first line's head indent below zero under pattern 3, and a Western word space or a sentence-final mark's one em before an opening bracket or a middle dot is what once took a later line below its own advances.
/// The rest cover what else moves a line's width between its natural sum and its floor — Table 1 spaces around punctuation, hanging punctuation, a line-end bracket, clusters narrower and wider than the measures.
fn glyphs() -> Result<Vec<Glyph>, crate::InputError> {
    const ENLARGED_EM: i32 = 2_000;
    let enlarged = Size::square(ENLARGED_EM)?;
    Ok(vec![
        Glyph::new('（', full_frame(1_000)),
        Glyph::new('（', full_frame(100)),
        Glyph::new('「', proportional(100)),
        Glyph::new('「', proportional(450)),
        Glyph::new('「', proportional(600).with_size(enlarged)),
        Glyph::new('（', proportional(300)),
        Glyph::new('亜', full_frame(1_000)),
        Glyph::new('以', full_frame(1)),
        Glyph::new('宇', full_frame(100)),
        Glyph::new('江', full_frame(1_100)),
        Glyph::new('於', full_frame(1_600)),
        Glyph::new('。', full_frame(1_000)),
        Glyph::new('、', full_frame(1_000)),
        Glyph::new('」', full_frame(1_000)),
        Glyph::new('・', full_frame(1_000)),
        Glyph::new('・', proportional(300)),
        Glyph::new('「', full_frame(1_000)),
        Glyph::new(' ', proportional(250)),
        Glyph::new(' ', proportional(250)),
        Glyph::new('a', proportional(500)),
        Glyph::new('ー', full_frame(1_000)),
        Glyph::new('ぁ', full_frame(1_000)),
        Glyph::new(
            '？',
            full_frame(1_000).with_role(ClusterRole::SentenceTerminator),
        ),
        Glyph::new(
            '？',
            full_frame(1_000).with_role(ClusterRole::SentenceTerminator),
        ),
        Glyph::new('　', full_frame(1_000)),
        Glyph::new('　', full_frame(1_000)),
    ])
}

/// The measures a generated paragraph is set to, narrower and wider than its widest clusters.
const MEASURES: [i32; 6] = [600, 1_000, 1_500, 2_000, 2_500, 3_500];

/// The first-line indents a generated paragraph states, zero the likeliest, so that pattern 3 meets a first-line indent below half a head bracket's em as often as not.
const FIRST_LINE_INDENTS: [i32; 6] = [0, 0, 0, 200, 500, 1_000];

/// A generated paragraph, horizontal, of two to nine clusters with a break of each kind or none between them.
fn generated_paragraph(choices: &mut Choices, glyphs: &[Glyph]) -> Result<Paragraph, FixtureError> {
    const COUNT_CHOICES: usize = 8;
    const MIN_CLUSTERS: usize = 2;
    const HEAD_GLYPHS: usize = 6;
    const BREAK_CHOICES: usize = 20;
    const WIDOW_CHOICES: usize = 4;
    let count = choices
        .below(COUNT_CHOICES)?
        .checked_add(MIN_CLUSTERS)
        .ok_or(FixtureError::Missing("a small cluster count"))?;
    let mut picked = Vec::with_capacity(count);
    for ordinal in 0..count {
        let glyph = if ordinal == 0 && choices.below(MIN_CLUSTERS)? == 0 {
            choices.pick(
                glyphs
                    .get(..HEAD_GLYPHS)
                    .ok_or(FixtureError::Missing("all six line-head glyphs"))?,
            )?
        } else {
            choices.pick(glyphs)?
        };
        picked.push(glyph);
    }
    let text = glyph_text(&picked)?;
    let mut breaks = Vec::new();
    for cluster in text.clusters().iter().skip(1) {
        let offset = cluster.range().start;
        match choices.below(BREAK_CHOICES)? {
            0 => breaks.push(Break::mandatory(offset)),
            1 | 2 => breaks.push(Break::discretionary(offset)),
            3..=5 => {},
            _ => breaks.push(Break::allowed(offset)),
        }
    }
    let extent = choices.pick(&MEASURES)?;
    let indent = choices.pick(&FIRST_LINE_INDENTS)?;
    let mut builder = Paragraph::builder(text, InlineExtent::from_units(extent)).breaks(breaks);
    if indent < extent {
        builder = builder.first_line_indent(InlineExtent::from_units(indent));
    }
    if choices.below(WIDOW_CHOICES)? == 0 {
        builder = builder.widow(Widow::MinimumClusters(2));
    }
    Ok(builder.build()?)
}

/// A generated style: a published profile with its bracket pattern, reduction table, hanging and preference each chosen again.
///
/// Each list names every answer of its question, and the `match` beside it names them again, so that a new answer fails to compile here until the list has it.
fn generated_style(choices: &mut Choices) -> Result<Style, FixtureError> {
    let profile = choices.pick(&[
        Style::jlreq_2020(),
        Style::book_2020(),
        Style::magazine_2020(),
        Style::newspaper_2020(),
        Style::jis_reading_2020(),
    ])?;
    let pattern = choices.pick(&[
        LineHeadOpeningBracket::Pattern1,
        LineHeadOpeningBracket::Pattern2,
        LineHeadOpeningBracket::Pattern3,
    ])?;
    let table = choices.pick(&[
        ReductionTable::Table3,
        ReductionTable::Table4,
        ReductionTable::Table5,
    ])?;
    let hanging = choices.pick(&[HangingPunctuation::None, HangingPunctuation::Hanging])?;
    let preference = choices.pick(&[
        AdjustmentPreference::LeastAdjustment,
        AdjustmentPreference::EvenTexture,
    ])?;
    match pattern {
        LineHeadOpeningBracket::Pattern1
        | LineHeadOpeningBracket::Pattern2
        | LineHeadOpeningBracket::Pattern3 => {},
    }
    match table {
        ReductionTable::Table3 | ReductionTable::Table4 | ReductionTable::Table5 => {},
    }
    match hanging {
        HangingPunctuation::None | HangingPunctuation::Hanging => {},
    }
    match preference {
        AdjustmentPreference::LeastAdjustment | AdjustmentPreference::EvenTexture => {},
    }
    Ok(profile
        .to_builder()
        .line_head_opening_bracket(pattern)
        .reduction_table(table)
        .hanging_punctuation(hanging)
        .adjustment_preference(preference)
        .build()?)
}

/// Every node the pruned search keeps is the one the exhaustive search keeps, cost, predecessor and line count, in both of a widow minimum's searches.
fn assert_same_nodes(
    label: &str,
    pruned: &[Node],
    exhaustive: &[Node],
) -> Result<(), FixtureError> {
    equal(
        &pruned.len(),
        &exhaustive.len(),
        alloc::format!("{label}: candidate count"),
    )?;
    for (candidate, (kept, full)) in pruned.iter().zip(exhaustive).enumerate() {
        equal(
            &(kept.cost, kept.previous, kept.line_count, kept.edge),
            &(full.cost, full.previous, full.line_count, full.edge),
            alloc::format!("{label}: candidate {candidate} kept a different predecessor"),
        )?;
    }
    Ok(())
}

/// Whether the paragraph holds a shape that once took a line below the floor the search prunes on.
///
/// Under pattern 3 a first-line indent below half the em of an opening bracket at the paragraph's head once pulled the first line's head indent below zero, and a line opening at a cluster that sets nothing at a line head once gave back the space after it that it never set.
fn holds_a_former_hole(paragraph: &Paragraph, style: &Style) -> bool {
    let clusters = paragraph.text.clusters();
    let pulled = style.line_head_opening_bracket() == LineHeadOpeningBracket::Pattern3
        && class_of_cluster_with_style(paragraph, style, 0) == crate::spec::OPENING_BRACKET
        && clusters.first().is_some_and(|first| {
            paragraph.first_line_indent().units() < half_inline_size(paragraph, first)
        });
    pulled
        || (1..clusters.len()).any(|ordinal| {
            sets_nothing_at_a_line_head(paragraph, style, ordinal)
                && ordinal
                    .checked_add(1)
                    .is_some_and(|next| next < clusters.len())
        })
}

/// Pruning is not observable: over the narrow-bracket paragraph and thousands of generated ones, the pruned search keeps, for every candidate, what the search that weighs every contender keeps, and composes the same layout.
///
/// `docs/decisions/line-break-cost.md` defines the answer by the search run in full and lets an implementation skip only what it can prove would not be kept; this is that proof's witness.
/// It failed on the narrow-bracket paragraph and on generated ones while pattern 3 could pull a first line before its origin and a line-head word space could give back the space after it, until the floor counted an allowance for each; those line heads are now set as `docs/decisions/nothing-before-the-line-head.md` reads them, no line is narrower than its own-advance floor, and the floor has no allowance.
/// The corpus is required to prune, and to prune where one of those former holes stands, so that it cannot pass by never exercising the bound where it once failed.
#[test]
fn the_pruned_search_keeps_what_the_exhaustive_search_keeps() {
    let mut corpus = vec![
        (
            narrow_head_bracket(false).expect("valid proportional narrow bracket"),
            pattern_three().expect("valid pattern3 style"),
        ),
        (
            narrow_head_bracket(true).expect("valid full-em narrow bracket"),
            pattern_three().expect("valid pattern3 style"),
        ),
    ];
    let glyphs = glyphs().expect("valid glyph corpus");
    let mut choices = Choices(20_260_926);
    for _ in 0_usize..6_000 {
        let paragraph =
            generated_paragraph(&mut choices, &glyphs).expect("valid generated paragraph");
        corpus.push((
            paragraph,
            generated_style(&mut choices).expect("consistent generated style"),
        ));
    }
    let mut pruned_paragraphs = 0_usize;
    let mut pruned_at_a_former_hole = 0_usize;
    for (index, (paragraph, style)) in corpus.iter().enumerate() {
        let label = alloc::format!("paragraph {index} {:?}", paragraph.text.source());
        let mut pruned = Composer::new();
        let pruned_layout = pruned.compose(paragraph, style);
        let mut exhaustive = Composer::new();
        exhaustive.exhaustive = true;
        let exhaustive_layout = exhaustive.compose(paragraph, style);
        assert_eq!(pruned_layout, exhaustive_layout, "{label}: layout");
        assert_eq!(pruned.chosen, exhaustive.chosen, "{label}: lines");
        assert_same_nodes(&label, &pruned.nodes, &exhaustive.nodes)
            .expect("pruned and exhaustive widow nodes agree");
        assert_same_nodes(&label, &pruned.natural_nodes, &exhaustive.natural_nodes)
            .expect("pruned and exhaustive natural nodes agree");
        if pruned.transitions < exhaustive.transitions {
            pruned_paragraphs = pruned_paragraphs
                .checked_add(1)
                .expect("a count below the corpus size");
            if holds_a_former_hole(paragraph, style) {
                pruned_at_a_former_hole = pruned_at_a_former_hole
                    .checked_add(1)
                    .expect("a count below the corpus size");
            }
        }
    }
    assert!(
        pruned_paragraphs > 500,
        "the corpus must exercise the bound: {pruned_paragraphs} paragraphs pruned"
    );
    assert!(
        pruned_at_a_former_hole > 20,
        "the corpus must prune where a line once fell below its floor: \
         {pruned_at_a_former_hole} paragraphs"
    );
}
