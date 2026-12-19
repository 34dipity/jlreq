// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every code this crate publishes is produced by some input.
//!
//! `docs/error-codes.md` is the compatibility surface: a code is a key an adopter matches on, and `just repository` already holds the table and the string literals to each other in both directions.
//! What neither side asserted is that any input *reaches* one.
//! A code documented, exported and unreachable is a promise to handle a case that cannot happen —
//! and a code whose guard is later weakened stops being reachable in silence, because nothing was asking.
//!
//! This is the same discipline `jlreq_core::verify`'s own `the_fixture_holds_one_of_every_fault` applies to invariants, moved to the other half of the public vocabulary.
//! Each witness below is the smallest input that reaches its code,
//! which also makes this file the worked catalogue of what each code actually means.

mod composition_support;
mod text_support;
use composition_support::FixtureError;

use std::collections::BTreeSet;
use std::error::Error;

mod check_support;
use check_support::check;
use std::fs;
use std::path::{Path, PathBuf};

use jlreq_core::{
    BlockExtent, Break, Cluster, Composer, CompositionLimits, Construct, FlowLine, Frame,
    InlineExtent, InputError, InputErrorCode, PageError, Paragraph, RegionPlan, Ruby, RubyKind,
    RubyRun, ShapedText, Size, Style, StyleBuilder, TabAlignment, TabStop, Widow, flow,
    style::{GroupedNumeralBeforeWestern, KinsokuLevel, RelaxationMechanism},
};

/// The namespaces this crate owns.
/// The facade owns `document.`, `font.`, `limit.` and `layout.invalid-option`, and `crates/jlreq/tests/error_reachability.rs` witnesses those.
const OWNED: [&str; 4] = ["input.", "compose.", "style.", "layout."];

/// `layout.invalid-option` is the facade's, and it shares this crate's `layout.` namespace.
const NOT_OURS: [&str; 1] = ["layout.invalid-option"];

const UNWITNESSED: (&str, &str) = (
    "compose.invariant",
    "valid public input cannot violate an internal invariant",
);

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Every code `docs/error-codes.md` publishes in a namespace this crate owns.
/// Whether the repository's own error-code reference is reachable from here.
///
/// It is not when this crate is a published `.crate` archive: `scripts/verify-crates.sh` extracts each package and runs its whole suite, and `docs/error-codes.md` lives at the workspace root, outside every package.
/// The subject of this test is that document, so where the document is absent there is nothing to check.
///
/// That is not a silence anything can hide behind.
/// `xtask repository` fails if the document and the product's own string literals name different sets, and it runs in the repository where the document always exists — so in the only place this check can be lost, a different gate has already failed.
fn reference_is_present() -> bool {
    fs::metadata(workspace_root().join("docs/error-codes.md"))
        .is_ok_and(|metadata| metadata.is_file())
}

fn documented() -> std::io::Result<BTreeSet<String>> {
    let table = fs::read_to_string(workspace_root().join("docs/error-codes.md"))?;
    Ok(table
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split_once('`'))
        .map(|(code, _)| code.to_owned())
        .filter(|code| OWNED.iter().any(|owned| code.starts_with(owned)))
        .filter(|code| !NOT_OURS.contains(&code.as_str()))
        .collect())
}

fn text(source: &str, advance: i32) -> Result<ShapedText, InputError> {
    let clusters = text_support::characters(source)
        .map(|(range, _)| Cluster::new(range, InlineExtent::from_units(advance)));
    ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)
}

/// One witness: the code it must produce, and the input that produces it.
struct Witness {
    code: &'static str,
    produced: Vec<String>,
}

fn from_input(
    expected: InputErrorCode,
    code: &'static str,
    result: Result<impl Sized, InputError>,
) -> Witness {
    let produced = match result {
        Err(error) if error.code() == expected => vec![error.code().as_str().to_owned()],
        Err(error) => vec![format!("expected {expected:?}, observed {error:?}")],
        Ok(_) => Vec::new(),
    };
    Witness { code, produced }
}

/// The paragraph that reaches a code by composing rather than by failing to build.
fn composed(
    code: &'static str,
    paragraph: &Paragraph,
    style: &Style,
) -> Result<Witness, FixtureError> {
    let layout = jlreq_core::compose(paragraph, style)?;
    let produced = layout
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.code().to_owned())
        .collect();
    Ok(Witness { code, produced })
}

fn shaped_text_witnesses(size: Size) -> Vec<Witness> {
    vec![
        from_input(
            InputErrorCode::InvalidSize,
            "input.invalid-size",
            Size::new(InlineExtent::zero(), BlockExtent::from_units(1_000)),
        ),
        from_input(
            InputErrorCode::UncoveredText,
            "input.uncovered-text",
            ShapedText::new(
                "日本",
                size,
                Frame::FullEm,
                [Cluster::new(0..3, InlineExtent::from_units(1_000))],
            ),
        ),
        from_input(
            InputErrorCode::ClusterOutOfRange,
            "input.cluster-out-of-range",
            ShapedText::new(
                "",
                size,
                Frame::FullEm,
                [Cluster::new(0..3, InlineExtent::from_units(1_000))],
            ),
        ),
        from_input(
            InputErrorCode::InvalidUtf8Boundary,
            "input.invalid-utf8-boundary",
            ShapedText::new(
                "日",
                size,
                Frame::FullEm,
                [
                    Cluster::new(0..1, InlineExtent::from_units(1_000)),
                    Cluster::new(1..3, InlineExtent::from_units(1_000)),
                ],
            ),
        ),
        from_input(
            InputErrorCode::OverlappingClusters,
            "input.overlapping-clusters",
            ShapedText::new(
                "日本",
                size,
                Frame::FullEm,
                [
                    Cluster::new(0..3, InlineExtent::from_units(1_000)),
                    Cluster::new(0..3, InlineExtent::from_units(1_000)),
                ],
            ),
        ),
        from_input(
            InputErrorCode::NegativeAdvance,
            "input.negative-advance",
            ShapedText::new(
                "日",
                size,
                Frame::FullEm,
                [Cluster::new(0..3, InlineExtent::from_units(-1))],
            ),
        ),
        from_input(
            InputErrorCode::ClusterCoversMultipleKeys,
            "input.cluster-covers-multiple-keys",
            ShapedText::new(
                "日本",
                size,
                Frame::FullEm,
                [Cluster::new(0..6, InlineExtent::from_units(1_000))],
            ),
        ),
    ]
}

fn ruby_constructor_witnesses(annotation: &ShapedText) -> Result<Vec<Witness>, InputError> {
    Ok(vec![
        from_input(
            InputErrorCode::EmptyConstruct,
            "input.empty-construct",
            Ruby::new(
                RubyKind::Mono,
                0..0,
                annotation.clone(),
                [RubyRun::new(0..3, 0..3)],
            ),
        ),
        from_input(
            InputErrorCode::RubyWithoutRuns,
            "input.ruby-without-runs",
            Ruby::new(RubyKind::Mono, 0..3, annotation.clone(), []),
        ),
        from_input(
            InputErrorCode::GroupRubyRunCount,
            "input.group-ruby-run-count",
            Ruby::new(
                RubyKind::Group,
                0..6,
                text("ルビ", 500)?,
                [RubyRun::new(0..3, 0..3), RubyRun::new(3..6, 3..6)],
            ),
        ),
        from_input(
            InputErrorCode::InvalidRubyBaseRun,
            "input.invalid-ruby-base-run",
            Ruby::new(
                RubyKind::Mono,
                0..3,
                annotation.clone(),
                [RubyRun::new(3..6, 0..3)],
            ),
        ),
        from_input(
            InputErrorCode::InvalidRubyAnnotationRun,
            "input.invalid-ruby-annotation-run",
            Ruby::new(
                RubyKind::Mono,
                0..3,
                annotation.clone(),
                [RubyRun::new(0..3, 0..9)],
            ),
        ),
        from_input(
            InputErrorCode::IncompleteRubyRuns,
            "input.incomplete-ruby-runs",
            Ruby::new(
                RubyKind::Mono,
                0..6,
                text("ルビ", 500)?,
                [RubyRun::new(0..3, 0..3)],
            ),
        ),
    ])
}

/// One witness per code, each the smallest input that reaches it.
fn witnesses() -> Result<Vec<Witness>, InputError> {
    let one = Size::square(1_000)?;
    let plain = text("日本", 1_000)?;
    let annotation = text("ル", 500)?;
    let mut found = shaped_text_witnesses(one);
    found.extend(ruby_constructor_witnesses(&annotation)?);

    found.push(from_input(
        InputErrorCode::InvalidTabStop,
        "input.invalid-tab-stop",
        TabStop::new(InlineExtent::from_units(0), TabAlignment::Start),
    ));
    found.push(from_input(
        InputErrorCode::InvalidLineExtent,
        "input.invalid-line-extent",
        Paragraph::builder(text("日", 1_000)?, InlineExtent::from_units(0)).build(),
    ));
    found.push(from_input(
        InputErrorCode::InvalidIndent,
        "input.invalid-indent",
        Paragraph::builder(text("日", 1_000)?, InlineExtent::from_units(1_000))
            .first_line_indent(InlineExtent::from_units(-1))
            .build(),
    ));
    found.extend(construct_witnesses(&plain)?);
    found.extend(break_witnesses(&plain));
    found.extend(tab_witnesses(&plain)?);
    found.extend(ruby_shape_witnesses(one)?);
    found.extend(style_witnesses());
    Ok(found)
}

fn construct_witnesses(plain: &ShapedText) -> Result<Vec<Witness>, InputError> {
    Ok(vec![
        from_input(
            InputErrorCode::ConstructOutOfRange,
            "input.construct-out-of-range",
            Paragraph::builder(text("日", 1_000)?, InlineExtent::from_units(1_000))
                .constructs([Construct::emphasis_dots(0..9, '・')])
                .build(),
        ),
        from_input(
            InputErrorCode::ConstructSplitsCluster,
            "input.construct-splits-cluster",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .constructs([Construct::emphasis_dots(0..1, '・')])
                .build(),
        ),
        from_input(
            InputErrorCode::CrossingConstructs,
            "input.crossing-constructs",
            Paragraph::builder(text("日本語組", 1_000)?, InlineExtent::from_units(8_000))
                .constructs([
                    Construct::emphasis_dots(0..6, '・'),
                    Construct::jidori(3..9, 2),
                ])
                .build(),
        ),
        from_input(
            InputErrorCode::InvalidFuriwakeColumns,
            "input.invalid-furiwake-columns",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .constructs([Construct::furiwake(0..6, 0, BlockExtent::zero())])
                .build(),
        ),
        from_input(
            InputErrorCode::InvalidFuriwakeLineGap,
            "input.invalid-furiwake-line-gap",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .constructs([Construct::furiwake(0..6, 2, BlockExtent::from_units(-1))])
                .build(),
        ),
        from_input(
            InputErrorCode::InvalidJidoriCells,
            "input.invalid-jidori-cells",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .constructs([Construct::jidori(0..6, 0)])
                .build(),
        ),
        from_input(
            InputErrorCode::FuriwakeSplitCount,
            "input.furiwake-split-count",
            Paragraph::builder(text("日本語", 1_000)?, InlineExtent::from_units(6_000))
                .constructs([Construct::furiwake(0..9, 2, BlockExtent::zero())])
                .build(),
        ),
        from_input(
            InputErrorCode::FuriwakeEmptySubline,
            "input.furiwake-empty-subline",
            Paragraph::builder(text("日本", 1_000)?, InlineExtent::from_units(6_000))
                .constructs([Construct::furiwake(0..6, 3, BlockExtent::zero())])
                .breaks([Break::allowed(3)])
                .build(),
        ),
    ])
}

fn break_witnesses(plain: &ShapedText) -> Vec<Witness> {
    vec![
        from_input(
            InputErrorCode::BreakSplitsCluster,
            "input.break-splits-cluster",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .breaks([Break::allowed(1)])
                .build(),
        ),
        from_input(
            InputErrorCode::BreakInsideConstruct,
            "input.break-inside-construct",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .constructs([Construct::tate_chu_yoko(0..6)])
                .breaks([Break::allowed(3)])
                .build(),
        ),
        from_input(
            InputErrorCode::DuplicateBreak,
            "input.duplicate-break",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .breaks([Break::allowed(3), Break::mandatory(3)])
                .build(),
        ),
    ]
}

fn tab_witnesses(plain: &ShapedText) -> Result<Vec<Witness>, InputError> {
    Ok(vec![
        from_input(
            InputErrorCode::TabStopOutsideLine,
            "input.tab-stop-outside-line",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(1_000))
                .tab_stops([TabStop::new(
                    InlineExtent::from_units(2_000),
                    TabAlignment::Start,
                )?])
                .build(),
        ),
        from_input(
            InputErrorCode::DuplicateTabStop,
            "input.duplicate-tab-stop",
            Paragraph::builder(plain.clone(), InlineExtent::from_units(4_000))
                .tab_stops([
                    TabStop::new(InlineExtent::from_units(1_000), TabAlignment::Start)?,
                    TabStop::new(InlineExtent::from_units(1_000), TabAlignment::End)?,
                ])
                .build(),
        ),
        from_input(
            InputErrorCode::InsufficientTabStops,
            "input.insufficient-tab-stops",
            Paragraph::builder(text("日\t本\t語", 1_000)?, InlineExtent::from_units(8_000))
                .tab_stops([TabStop::new(
                    InlineExtent::from_units(1_000),
                    TabAlignment::Start,
                )?])
                .build(),
        ),
    ])
}

fn ruby_shape_witnesses(one: Size) -> Result<Vec<Witness>, InputError> {
    let mut found = Vec::new();
    let joined = ShapedText::new(
        "ab",
        one,
        Frame::Proportional,
        [Cluster::new(0..2, InlineExtent::from_units(500))],
    )?;
    let letters = ShapedText::new(
        "xy",
        Size::square(500)?,
        Frame::Proportional,
        [
            Cluster::new(0..1, InlineExtent::from_units(250)),
            Cluster::new(1..2, InlineExtent::from_units(250)),
        ],
    )?;
    found.push(from_input(
        InputErrorCode::RubyRunSplitsCluster,
        "input.ruby-run-splits-cluster",
        Paragraph::builder(joined, InlineExtent::from_units(1_000))
            .constructs([Construct::ruby(Ruby::new(
                RubyKind::Jukugo,
                0..2,
                letters,
                [RubyRun::new(0..1, 0..1), RubyRun::new(1..2, 1..2)],
            )?)])
            .build(),
    ));

    let split = ShapedText::new(
        "ab",
        one,
        Frame::Proportional,
        [
            Cluster::new(0..1, InlineExtent::from_units(500)),
            Cluster::new(1..2, InlineExtent::from_units(500)),
        ],
    )?;
    found.push(from_input(
        InputErrorCode::MonoRubyRunShape,
        "input.mono-ruby-run-shape",
        Paragraph::builder(split, InlineExtent::from_units(1_000))
            .constructs([Construct::ruby(Ruby::new(
                RubyKind::Mono,
                0..2,
                text("ル", 500)?,
                [RubyRun::new(0..2, 0..3)],
            )?)])
            .build(),
    ));

    Ok(found)
}

/// The codes a composition policy reaches, which a paragraph never sees.
fn style_witnesses() -> Vec<Witness> {
    let mut found = vec![from_style(
        "style.very-strict-grouped-numeral",
        Style::builder()
            .kinsoku_level(KinsokuLevel::VeryStrict)
            .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Breakable)
            .build(),
    )];
    found.push(from_style(
        "style.very-strict-relaxation",
        Style::builder()
            .kinsoku_level(KinsokuLevel::VeryStrict)
            .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
            .relaxation_mechanism(RelaxationMechanism::Reclassify)
            .build(),
    ));

    found.push(from_style(
        "style.unknown-question",
        Style::builder()
            .answer("kinsoku.levels", "loose")
            .and_then(StyleBuilder::build),
    ));
    found.push(from_style(
        "style.unknown-answer",
        Style::builder()
            .answer("kinsoku.level", "quite-loose")
            .and_then(StyleBuilder::build),
    ));
    found
}

fn from_style(code: &'static str, result: Result<Style, jlreq_core::StyleError>) -> Witness {
    let produced = match result {
        Err(error) => vec![error.code().to_owned()],
        Ok(_) => Vec::new(),
    };
    Witness { code, produced }
}

/// The codes a composition reaches rather than a validation: the four resource limits, the two line diagnostics, and the frame contradiction.
fn composed_witnesses() -> Result<Vec<Witness>, FixtureError> {
    let mut found = Vec::new();
    let style = Style::default();

    let overfull =
        Paragraph::builder(text("日本", 1_000)?, InlineExtent::from_units(1_000)).build()?;
    found.push(composed("layout.overfull", &overfull, &style)?);

    let widow = Paragraph::builder(text("日", 1_000)?, InlineExtent::from_units(4_000))
        .widow(Widow::MinimumClusters(2))
        .build()?;
    found.push(composed("layout.widow", &widow, &style)?);

    let contradiction = Paragraph::builder(
        ShapedText::new(
            "、",
            Size::square(1_000)?,
            Frame::FullEm,
            [Cluster::new(0..3, InlineExtent::from_units(400))],
        )?,
        InlineExtent::from_units(4_000),
    )
    .build()?;
    found.push(composed(
        "layout.frame-contradicts-advance",
        &contradiction,
        &style,
    )?);

    for (code, limits) in [
        (
            "compose.cluster-limit",
            CompositionLimits::default().with_max_clusters(1),
        ),
        (
            "compose.break-candidate-limit",
            CompositionLimits::default().with_max_break_candidates(1),
        ),
        (
            "compose.construct-limit",
            CompositionLimits::default().with_max_constructs(0),
        ),
        (
            "compose.tab-stop-limit",
            CompositionLimits::default().with_max_tab_stops(0),
        ),
        (
            "compose.transition-limit",
            CompositionLimits::default().with_max_search_transitions(1),
        ),
    ] {
        let paragraph =
            Paragraph::builder(text("日本\t語", 1_000)?, InlineExtent::from_units(8_000))
                .breaks([Break::allowed(3), Break::allowed(6)])
                .constructs([Construct::emphasis_dots(0..3, '・')])
                .tab_stops([TabStop::new(
                    InlineExtent::from_units(2_000),
                    TabAlignment::Start,
                )?])
                .build()?;
        let mut composer = Composer::with_limits(limits);
        found.push(Witness {
            code,
            produced: match composer.compose(&paragraph, &style) {
                Err(error) => vec![error.code().to_owned()],
                Ok(_) => Vec::new(),
            },
        });
    }
    Ok(found)
}

/// The codes the block axis reaches: a plan's own numbers, and what a flow could not do.
fn flow_witnesses() -> Result<Vec<Witness>, FixtureError> {
    let mut found = Vec::new();
    for (variant, code, plan) in [
        (
            InputErrorCode::InvalidRegionExtent,
            "input.invalid-region-extent",
            RegionPlan::builder(BlockExtent::from_units(0)),
        ),
        (
            InputErrorCode::InvalidRegionGap,
            "input.invalid-region-gap",
            RegionPlan::builder(BlockExtent::from_units(1_000))
                .line_gap(BlockExtent::from_units(-1)),
        ),
        (
            InputErrorCode::InvalidRegionCount,
            "input.invalid-region-count",
            RegionPlan::builder(BlockExtent::from_units(1_000)).count(0),
        ),
    ] {
        found.push(from_input(variant, code, plan.build()));
    }
    found.push(from_input(
        InputErrorCode::InvalidLineExtent,
        "input.invalid-line-extent",
        FlowLine::new(0..1, BlockExtent::from_units(-1), 0),
    ));
    let run = [
        FlowLine::new(0..3, BlockExtent::from_units(1_000), 0)?,
        FlowLine::new(3..6, BlockExtent::from_units(1_000), 0)?,
        FlowLine::new(6..9, BlockExtent::from_units(1_000), 0)?,
    ];
    for (code, plan) in [
        (
            "layout.region-overfull",
            RegionPlan::builder(BlockExtent::from_units(500)).build()?,
        ),
        (
            "layout.regions-exhausted",
            RegionPlan::builder(BlockExtent::from_units(1_000))
                .count(1)
                .build()?,
        ),
    ] {
        found.push(Witness {
            code,
            produced: flow(&run, &plan)?
                .diagnostics()
                .iter()
                .map(|diagnostic| diagnostic.code().to_owned())
                .collect(),
        });
    }
    Ok(found)
}

fn page_witnesses() -> Result<Vec<Witness>, InputError> {
    use jlreq_core::{
        DividableTable, Illustration, IllustrationSide, PageGrid, PagePlan, WrappedIllustration,
    };
    let paragraph =
        Paragraph::builder(text("日", 1_000)?, InlineExtent::from_units(1_000)).build()?;
    let grid = PageGrid::new(1_000, 1, 3, 1)?;
    let cell = InlineExtent::from_units(500);
    let depth = BlockExtent::from_units(500);
    let image = WrappedIllustration::new(
        Illustration::new(Size::square(500)?),
        IllustrationSide::InlineEnd,
    );
    let mut found = Vec::new();
    let labels = jlreq_core::PageLabels::new(Some(Size::square(1_001)?), None);
    let label_result = grid.place_labels(jlreq_core::WritingMode::HorizontalTb, 1, labels);
    let refusal = match label_result {
        Ok(_) => Vec::new(),
        Err(error @ PageError::LabelDoesNotFit) => vec![error.code().to_owned()],
        Err(error) => vec![format!("unexpected {error:?}")],
    };
    found.push(Witness {
        code: "layout.label-does-not-fit",
        produced: refusal,
    });
    for (variant, code, plan) in [
        (
            PageError::InvalidFootnoteAnchor,
            "input.invalid-footnote-anchor",
            PagePlan::new(grid).with_footnote(0, 1, &[(cell, depth)])?,
        ),
        (
            PageError::InvalidIllustrationAnchor,
            "input.invalid-illustration-anchor",
            PagePlan::new(grid).with_illustration(1, image),
        ),
        (
            PageError::InvalidTableAnchor,
            "input.invalid-table-anchor",
            PagePlan::new(grid).with_table(0, 1, DividableTable::new(cell, &[depth])),
        ),
        (
            PageError::TableDoesNotFit,
            "layout.table-does-not-fit",
            PagePlan::new(grid).with_table(
                0,
                0,
                DividableTable::new(cell, &[BlockExtent::from_units(3_001)]),
            ),
        ),
        (
            PageError::NoPlacement,
            "layout.line-does-not-fit",
            PagePlan::new(PageGrid::new(500, 2, 1, 1)?),
        ),
    ] {
        let result = Composer::new().compose_pages(&paragraph, &Style::default(), &plan);
        let produced = match result {
            Ok(_) => Vec::new(),
            Err(error) if error == variant => vec![error.code().to_owned()],
            Err(error) => vec![format!("expected {variant:?}, observed {error:?}")],
        };
        found.push(Witness { code, produced });
    }
    Ok(found)
}

#[test]
fn every_published_code_is_produced_by_some_input() -> Result<(), Box<dyn Error>> {
    if !reference_is_present() {
        return Ok(());
    }
    let mut reached = BTreeSet::new();
    let mut wrong = Vec::new();
    let mut all = witnesses()?;
    all.extend(composed_witnesses()?);
    all.extend(flow_witnesses()?);
    all.extend(page_witnesses()?);
    for witness in &all {
        if !witness.produced.iter().any(|code| code == witness.code) {
            wrong.push(format!(
                "the witness for `{code}` produced {produced:?} instead",
                code = witness.code,
                produced = witness.produced
            ));
        }
        reached.extend(witness.produced.iter().cloned());
    }
    check!(
        wrong.is_empty(),
        "{count} witness(es) no longer reach their code:\n{report}",
        count = wrong.len(),
        report = wrong.join("\n")
    );

    let documented = documented()?;
    let unreachable: Vec<&String> = documented
        .difference(&reached)
        .filter(|code| code.as_str() != UNWITNESSED.0)
        .collect();
    check!(
        unreachable.is_empty(),
        "{count} published code(s) have no input that produces them: {report}. A code that \
         nothing reaches is a promise to handle a case that cannot happen; either write the \
         witness or retire the code.",
        count = unreachable.len(),
        report = unreachable
            .iter()
            .map(|code| code.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    check!(
        documented.contains(UNWITNESSED.0),
        "`{}` is exempted ({}) but not published",
        UNWITNESSED.0,
        UNWITNESSED.1
    );
    check!(
        !reached.contains(UNWITNESSED.0),
        "`{}` is now reachable; remove its exemption",
        UNWITNESSED.0
    );

    let undocumented: Vec<&String> = reached
        .difference(&documented)
        .filter(|code| {
            OWNED.iter().any(|owned| code.starts_with(owned)) && !NOT_OURS.contains(&code.as_str())
        })
        .collect();
    check!(
        undocumented.is_empty(),
        "{report} reached but not in docs/error-codes.md",
        report = undocumented
            .iter()
            .map(|code| code.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(())
}
