// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pipeline's unit tests: the fixtures they share, and what holds of the composer as a whole —
//! the search work a fixed corpus costs, its two budgets, and the record a traced composition leaves.

mod adjustment;
mod cost;
mod placement;
mod ruby;
mod search;
mod tab_expansion;

use alloc::{string::String, vec, vec::Vec};
use core::ops::Range;

use crate::axis::{BlockExtent, BlockOffset, InlineExtent, InlineOffset};
use crate::construct::{Construct, Ruby, RubyKind, RubyRun};
use crate::model::{Cluster, Frame, ShapedText, Size, WritingMode};
use crate::paragraph::{Break, Paragraph, Widow};
use crate::pipeline::composition::{Composer, LineContext, LineInput};
use crate::style::Style;
use crate::tests::FixtureError;
use crate::trace::SearchCost;

const FIXTURE_EM: i32 = 1_000;
const PLACEMENT_EM: i32 = 9;
const FIXTURE_LINE_EXTENT: i32 = 10_000;

fn equal<T: core::fmt::Debug + PartialEq>(
    actual: &T,
    expected: &T,
    context: impl core::fmt::Display,
) -> Result<(), FixtureError> {
    if actual == expected {
        Ok(())
    } else {
        Err(FixtureError::Difference(alloc::format!(
            "{context}: actual {actual:?}, expected {expected:?}"
        )))
    }
}

const fn styled_line<'a>(
    paragraph: &'a Paragraph,
    style: &'a Style,
    range: &Range<usize>,
) -> LineInput<'a> {
    LineContext {
        start: range.start,
        end: range.end,
        index: 0,
    }
    .with_style(paragraph, style)
}

fn text(source: &str) -> Result<ShapedText, crate::InputError> {
    mapped_text(source, Frame::FullEm, |_, cluster| cluster)
}

fn scalar_clusters(source: &str, advance: InlineExtent) -> impl Iterator<Item = Cluster> {
    let mut scalars = source.char_indices();
    core::iter::from_fn(move || {
        let (start, _) = scalars.next()?;
        Some(Cluster::new(start..scalars.offset(), advance))
    })
}

fn mapped_text(
    source: &str,
    frame: Frame,
    mut map: impl FnMut(usize, Cluster) -> Cluster,
) -> Result<ShapedText, crate::InputError> {
    let clusters = scalar_clusters(source, InlineExtent::from_units(FIXTURE_EM))
        .enumerate()
        .map(|(ordinal, cluster)| map(ordinal, cluster));
    ShapedText::new(source, Size::square(FIXTURE_EM)?, frame, clusters)
}

fn ruby(
    kind: RubyKind,
    base: Range<usize>,
    annotation: &str,
    runs: Vec<RubyRun>,
) -> Result<Ruby, crate::InputError> {
    Ruby::new(kind, base, text(annotation)?, runs)
}

#[cfg(test)]
fn break_everywhere(
    source: &str,
    extent: i32,
    mode: WritingMode,
) -> Result<Paragraph, crate::InputError> {
    Paragraph::builder(text(source)?, InlineExtent::from_units(extent))
        .breaks(
            source
                .char_indices()
                .skip(1)
                .map(|(offset, _)| Break::allowed(offset)),
        )
        .writing_mode(mode)
        .build()
}

fn placement(
    ordinal: usize,
    cluster: &Cluster,
    inline: InlineOffset,
    transform: crate::CoordinateTransform,
) -> Result<crate::ClusterPlacement, crate::InputError> {
    Ok(crate::ClusterPlacement {
        origin: crate::PlacementOrigin::Cluster(ordinal),
        range: cluster.range(),
        inline,
        block: BlockOffset::zero(),
        advance: cluster.advance(),
        size: Size::square(PLACEMENT_EM)?,
        frame: Frame::FullEm,
        writing_mode: WritingMode::HorizontalTb,
        transform,
    })
}

fn line(range: Range<usize>, clusters: Vec<crate::ClusterPlacement>) -> crate::Line {
    crate::Line {
        range,
        inline_origin: InlineOffset::zero(),
        block_origin: BlockOffset::from_units(FIXTURE_EM),
        inline_extent: InlineExtent::from_units(FIXTURE_LINE_EXTENT),
        block_extent: BlockExtent::from_units(FIXTURE_EM),
        clusters,
        attachments: Vec::new(),
        trims: Vec::new(),
    }
}

/// The exact work a fixed corpus costs, pinned.
///
/// The two budget tests below are the real thing and are too slow to run on every push,
/// so nothing stood between a commit and an algorithmic regression.
/// Composition is integer-only and deterministic, so the work a fixed input costs is a number, not a range — the same reasoning the goldens rest on.
/// A change here is a change in how much the search explores, and it belongs in the commit message either way.
///
/// A moved integer says only *that* the search changed, never what.
/// The trace goldens say what: `search.candidate` records every pair weighed with its whole cost breakdown and whether it was accepted, and `search.bound` records where the search stopped extending a line.
/// Read that diff first — the number here is the alarm, not the report.
///
/// These paragraphs are small enough that the whole test is imperceptible.
#[test]
fn a_fixed_corpus_costs_exactly_this_much_search() {
    fn transitions(
        cluster_count: usize,
        extent: i32,
        style: &Style,
    ) -> Result<usize, FixtureError> {
        let source: String = "日".repeat(cluster_count);
        let paragraph = break_everywhere(&source, extent, WritingMode::HorizontalTb)?;
        let mut composer = Composer::new();
        composer.compose(&paragraph, style)?;
        Ok(composer.transitions)
    }

    const SMALL_PARAGRAPH: usize = 64;
    const MEDIUM_PARAGRAPH: usize = 128;
    const LARGE_PARAGRAPH: usize = 256;
    const STANDARD_MEASURE: i32 = 20_000;
    const NARROW_MEASURE: i32 = 4_000;
    const EXPECTED_TRANSITIONS: [usize; 5] = [1_177, 2_585, 5_401, 1_521, 5_401];
    const MAX_SEARCH_GROWTH: usize = 8;
    const SMALL_CASE: usize = 0;
    const LARGE_CASE: usize = 2;

    let default = Style::default();
    let observed = [
        transitions(SMALL_PARAGRAPH, STANDARD_MEASURE, &default).expect("small corpus composes"),
        transitions(MEDIUM_PARAGRAPH, STANDARD_MEASURE, &default).expect("medium corpus composes"),
        transitions(LARGE_PARAGRAPH, STANDARD_MEASURE, &default).expect("large corpus composes"),
        transitions(LARGE_PARAGRAPH, NARROW_MEASURE, &default).expect("narrow corpus composes"),
        transitions(LARGE_PARAGRAPH, STANDARD_MEASURE, &Style::book_2020())
            .expect("book corpus composes"),
    ];

    assert_eq!(observed, EXPECTED_TRANSITIONS);
    assert!(
        observed[LARGE_CASE]
            < observed[SMALL_CASE]
                .checked_mul(MAX_SEARCH_GROWTH)
                .expect("bounded search budget"),
        "the search stopped bounding itself: {observed:?}"
    );
}

#[test]
#[ignore = "slow: `just test` runs it by name, in debug, on every platform"]
fn ten_thousand_cluster_standard_paragraph_stays_below_the_search_budget()
-> Result<(), FixtureError> {
    const STANDARD_MEASURE: i32 = 20_000;
    const SMALL_PARAGRAPH: usize = 1_000;
    const LARGE_PARAGRAPH: usize = 10_000;
    const SEARCH_BOUND: usize = 500_000;
    const MAX_SEARCH_GROWTH: usize = 12;
    fn transitions(cluster_count: usize) -> Result<usize, FixtureError> {
        let source: String = "日".repeat(cluster_count);
        let paragraph = break_everywhere(&source, STANDARD_MEASURE, WritingMode::HorizontalTb)?;
        let mut composer = Composer::new();
        composer.compose(&paragraph, &Style::default())?;
        Ok(composer.transitions)
    }

    let thousand = transitions(SMALL_PARAGRAPH)?;
    let ten_thousand = transitions(LARGE_PARAGRAPH)?;
    equal(
        &(ten_thousand <= SEARCH_BOUND),
        &true,
        alloc::format!("observed {ten_thousand} transitions"),
    )?;
    equal(
        &(thousand
            .checked_mul(MAX_SEARCH_GROWTH)
            .is_some_and(|bound| ten_thousand <= bound)),
        &true,
        alloc::format!("1k={thousand}, 10k={ten_thousand}"),
    )
}

#[ignore = "slow: `just test` runs it by name, under --release, on every platform"]
#[test]
fn zero_width_pathological_paragraph_stops_at_the_default_search_budget() {
    let source: String = "日".repeat(4_100);
    let clusters = scalar_clusters(&source, InlineExtent::zero());
    let shaped = ShapedText::new(
        &source,
        Size::square(1_000).expect("positive fixture size"),
        Frame::FullEm,
        clusters,
    )
    .expect("valid zero-width fixture");
    let paragraph = Paragraph::builder(shaped, InlineExtent::from_units(20_000))
        .breaks(
            source
                .char_indices()
                .skip(1)
                .map(|(offset, _)| Break::allowed(offset)),
        )
        .build()
        .expect("pathological fixture remains inside static resource limits");
    let mut composer = Composer::new();
    let error = composer
        .compose(&paragraph, &Style::default())
        .expect_err("exact search must stop at the default transition budget");

    let limit = crate::CompositionLimits::DEFAULT_MAX_SEARCH_TRANSITIONS;
    assert_eq!(
        error.resource_limit(),
        Some((
            crate::CompositionResource::SearchTransitions,
            limit,
            limit.checked_add(1).expect("one request above the default"),
        ))
    );
    assert_eq!(composer.transitions, limit);
}

/// The reading lies over the whole half em after the comma, so the search counts nothing that the line can give.
#[test]
fn a_reduced_line_keeps_the_room_of_a_reading() {
    use super::adjustment::{LineMeasure, width_after_available_reduction};

    let run = RubyRun::new(6..9, 0..6);
    let ruby = ruby(RubyKind::Mono, 6..9, "かな", vec![run]).expect("a valid ruby");
    let text = text("始、漢続").expect("a valid text");
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(4_000))
        .constructs([Construct::ruby(ruby)])
        .build()
        .expect("a valid paragraph");
    let input = super::composition::ParagraphInput {
        paragraph: &paragraph,
        style: &Style::jlreq_2020(),
    };
    let measure = LineMeasure {
        natural: 4_500,
        available: 4_000,
    };
    let reduced = width_after_available_reduction(input, &(0..12), measure);
    assert_eq!(reduced, 4_500);
}

#[test]
fn a_furiwake_is_as_deep_as_its_sublines_and_the_gap_between_them() {
    let large = Size::square(2_000).expect("a positive size");
    let source = mapped_text("日本語", Frame::FullEm, |ordinal, cluster| match ordinal {
        1 => cluster.with_size(large),
        _ => cluster,
    });
    let extent = InlineExtent::from_units(FIXTURE_LINE_EXTENT);
    let paragraph = Paragraph::builder(source.expect("a valid text"), extent)
        .breaks([Break::allowed(6)])
        .build()
        .expect("a valid paragraph");
    let furiwake = super::composition::FuriwakeBodyInput {
        source: 0..3,
        columns: 2,
        line_gap: BlockExtent::from_units(100),
    };
    let depth = super::special::furiwake_block_extent(&paragraph, &furiwake);
    assert_eq!(depth, BlockExtent::from_units(3_100));
}

/// The corpus the tracing-equivalence tests run over.
///
/// It is deliberately shaped to reach every branch that changes the search's work:
/// a plain paragraph, both writing modes, a ruby construct, a paragraph that is one line, and one that overflows its measure.
#[cfg(test)]
fn tracing_corpus() -> Result<Vec<(Paragraph, Style)>, crate::InputError> {
    let mut corpus = Vec::new();
    for mode in WritingMode::ALL {
        corpus.push((
            break_everywhere("日本語組版", 3_000, mode)?,
            Style::default(),
        ));
        corpus.push((
            break_everywhere("日本語組版", 60_000, mode)?,
            Style::default(),
        ));
        corpus.push((
            break_everywhere("日、本。語（版）", 2_500, mode)?,
            Style::book_2020(),
        ));
        corpus.push((
            break_everywhere("あA1あA1あ", 2_000, mode)?,
            Style::default(),
        ));
    }
    corpus.push((
        Paragraph::builder(text("日本語組版")?, InlineExtent::from_units(2_000))
            .constructs(vec![Construct::ruby(ruby(
                RubyKind::Mono,
                0..3,
                "にほ",
                vec![RubyRun::new(0..3, 0..6)],
            )?)])
            .breaks(
                "日本語組版"
                    .char_indices()
                    .skip(1)
                    .map(|(offset, _)| Break::allowed(offset)),
            )
            .widow(Widow::MinimumClusters(2))
            .build()?,
        Style::default(),
    ));
    Ok(corpus)
}

/// Recording must not change the answer, and must not change the work charged for it.
///
/// This is the census guard.
/// The three-implementation census cannot be re-run without the OCaml and Racket toolchains, so the standing invariant is that core behavior on existing input does not move.
/// `compose` and `compose_traced` share one body and this holds them to the same layout, the same error, and — the sharper of the two —
/// the same charged transition count, which a changed search would move even where the final geometry happened to agree.
#[test]
fn tracing_changes_neither_the_layout_nor_the_charged_work() {
    for (paragraph, style) in tracing_corpus().expect("valid tracing fixtures") {
        let mut plain = Composer::new();
        let mut traced = Composer::new();
        let mut trace = crate::trace::Trace::with_categories(crate::trace::Categories::ALL);

        let expected = plain.compose(&paragraph, &style);
        let observed = traced.compose_traced(&paragraph, &style, &mut trace);

        assert_eq!(expected, observed);
        assert_eq!(plain.transitions, traced.transitions);
        assert_eq!(plain.chosen, traced.chosen);
    }
}

/// A refused paragraph keeps the decisions taken before the refusal.
#[test]
fn a_refused_composition_returns_the_same_error_and_keeps_its_trace() {
    let source = "日本語組版".repeat(64);
    let paragraph = Paragraph::builder(
        text(&source).expect("valid fixture text"),
        InlineExtent::from_units(20_000),
    )
    .breaks(
        source
            .char_indices()
            .skip(1)
            .map(|(offset, _)| Break::allowed(offset)),
    )
    .build()
    .expect("valid fixture paragraph");
    let limits = crate::CompositionLimits::DEFAULT.with_max_search_transitions(4);

    let mut plain = Composer::with_limits(limits);
    let mut traced = Composer::with_limits(limits);
    let mut trace = crate::trace::Trace::new();

    let expected = plain.compose(&paragraph, &Style::default());
    let observed = traced.compose_traced(&paragraph, &Style::default(), &mut trace);

    assert_eq!(expected, observed);
    observed.unwrap_err();
    assert_eq!(plain.transitions, traced.transitions);
    let kinds: Vec<&str> = trace
        .events()
        .iter()
        .map(crate::trace::Event::kind)
        .collect();
    assert_eq!(kinds, vec!["prepare.paragraph", "search.refused"]);

    assert!(matches!(
        trace.events()[1].fact(),
        crate::trace::Fact::SearchRefused { charged, limit }
            if *charged == traced.transitions && *limit == 4
    ));
}

/// Preparation and search may not speak for a line, because neither is setting one.
#[test]
fn the_recorded_phases_match_the_stages_that_produced_them() {
    let paragraph = break_everywhere("日本語組版", 3_000, WritingMode::HorizontalTb)
        .expect("valid trace fixture");
    let mut composer = Composer::new();
    let mut trace = crate::trace::Trace::with_categories(crate::trace::Categories::ALL);
    let layout = composer
        .compose_traced(&paragraph, &Style::default(), &mut trace)
        .expect("small fixture composes");

    let kinds: Vec<&str> = trace
        .events()
        .iter()
        .map(crate::trace::Event::kind)
        .collect();
    assert_eq!(kinds.first(), Some(&"prepare.paragraph"));
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == "search.chosen")
            .count(),
        layout.lines().len()
    );
    assert!(!trace.is_truncated());

    for event in trace.events() {
        let names_a_line = event.site().line().is_some();
        let paragraph_scoped = matches!(
            event.kind(),
            "prepare.paragraph"
                | "search.candidate"
                | "search.bound-stop"
                | "search.refused-candidate"
                | "search.refused"
                | "classify.cluster"
                | "widow.pass"
        );
        assert_eq!(names_a_line, !paragraph_scoped, "{}", event.kind());
    }
}

/// A trace that is off costs an empty vector and records nothing.
#[test]
fn an_untraced_composition_records_nothing() {
    let paragraph = break_everywhere("日本語組版", 3_000, WritingMode::HorizontalTb)
        .expect("valid trace fixture");
    let mut composer = Composer::new();
    let mut trace = crate::trace::Trace::with_categories(crate::trace::Categories::NONE);
    composer
        .compose_traced(&paragraph, &Style::default(), &mut trace)
        .expect("small fixture composes");
    assert_eq!(trace.events(), []);
}

/// The search's own reasoning is recoverable: what it weighed, what it charged, and what a rejected line would have cost.
#[test]
fn the_search_records_what_it_weighed_and_what_it_refused() {
    let paragraph = break_everywhere("日本語組版", 2_500, WritingMode::HorizontalTb)
        .expect("valid trace fixture");
    let mut composer = Composer::new();
    let mut trace = crate::trace::Trace::with_categories(crate::trace::Categories::ALL);
    composer
        .compose_traced(&paragraph, &Style::default(), &mut trace)
        .expect("small fixture composes");

    let candidates: Vec<(i64, i64, i64, i64, SearchCost, SearchCost)> = trace
        .events()
        .iter()
        .filter_map(|event| {
            if let crate::trace::Fact::SearchCandidate {
                natural_width,
                reduced_width,
                available,
                delta,
                edge_cost,
                total_cost,
                ..
            } = *event.fact()
            {
                Some((
                    natural_width,
                    reduced_width,
                    available,
                    delta,
                    edge_cost,
                    total_cost,
                ))
            } else {
                None
            }
        })
        .collect();
    assert_ne!(candidates, []);
    assert!(trace.events().iter().any(|event| matches!(
        *event.fact(),
        crate::trace::Fact::SearchCandidate { accepted: true, .. }
    )));

    for (natural_width, reduced_width, available, delta, edge_cost, total_cost) in candidates {
        assert!(reduced_width <= natural_width);
        assert_eq!(Some(delta), available.checked_sub(reduced_width));
        assert!(total_cost >= edge_cost);
    }
}

/// Every family can be silenced on its own, and silencing one silences nothing else.
#[test]
fn categories_select_exactly_the_families_they_name() {
    let paragraph = break_everywhere("日本語組版", 2_500, WritingMode::HorizontalTb)
        .expect("valid trace fixture");
    let mut composer = Composer::new();

    let mut everything = crate::trace::Trace::with_categories(crate::trace::Categories::ALL);
    composer
        .compose_traced(&paragraph, &Style::default(), &mut everything)
        .expect("small fixture composes");

    let mut only_search = crate::trace::Trace::with_categories(crate::trace::Categories::SEARCH);
    composer
        .compose_traced(&paragraph, &Style::default(), &mut only_search)
        .expect("small fixture composes");

    assert!(everything.events().len() > only_search.events().len());
    assert!(
        only_search
            .events()
            .iter()
            .all(|event| event.category() == crate::trace::Categories::SEARCH)
    );
    assert!(
        everything
            .events()
            .iter()
            .any(|event| event.category() == crate::trace::Categories::SEARCH_CANDIDATES)
    );
}
