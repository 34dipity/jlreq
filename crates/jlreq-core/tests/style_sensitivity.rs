// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every typed policy choice, asked whether any input can tell its answers apart.
//!
//! `xtask api` holds `docs/public-api.toml` against `spec/derived/questions.tsv` in both directions: one JLReq question per typed choice,
//! and the right number of variants in each.
//! What it cannot ask is whether the composer reads any of them.
//! A choice whose answers no document distinguishes is a knob that turns and does nothing, which is worse than a missing one —
//! a caller who sets it believes they have chosen.
//!
//! So this composes one corpus under every value of every choice and compares the results.
//! The corpus is deliberately wide rather than targeted: kinsoku candidates, brackets and punctuation at line ends and heads, ruby of all three kinds with a reading longer than its base, an iteration mark, grouped numerals beside Western text, a measure tight enough to make the adjustment ladder run in both directions, and a code point outside the tables.
//! A question that stays silent across all of it is reported by name.
//!
//! This is a coverage statement, not a conformance one: the conformance suite says a question is answered *correctly*, and this says only that it is answered at all.
//! It is cheap enough to keep because it is the shape of check that found three construct defects — sweep the parameter rather than trust the one value a fixture happened to pick.

use core::fmt::Write as _;
use jlreq_core::style::{
    AdjustmentPreference, AmbiguousContext, ExpansionOrder, GroupRubyDistribution,
    GroupedNumeralBeforeWestern, GroupedNumeralQualification, HangingPunctuation, InseparableKind,
    IterationMarkAtLineHead, JapaneseLatinExpansionCeiling, JukugoRubyLayout, KinsokuLevel,
    LineEndFullStopComma, LineEndPunctuation, LineHeadOpeningBracket, ReductionTable,
    RelaxationMechanism, Remainder, RubyAlignment, RubyOverhangIndent, RubyOverhangKana,
    SentenceMedialDividingMark, StyleError, UnlistedCodePoint,
};

use jlreq_core::{
    Break, Cluster, Composer, Construct, Frame, InputError, Paragraph, Ruby, RubyKind, RubyRun,
    Size, Style, WritingMode,
};

/// One em in the units these fixtures are measured in.
const EM: i32 = 1_000;

enum TestError {
    Input(InputError),
    Format(core::fmt::Error),
}

impl core::fmt::Display for TestError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(formatter),
            Self::Format(error) => error.fmt(formatter),
        }
    }
}

impl core::fmt::Debug for TestError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(self, formatter)
    }
}

impl From<InputError> for TestError {
    fn from(error: InputError) -> Self {
        Self::Input(error)
    }
}

impl From<core::fmt::Error> for TestError {
    fn from(error: core::fmt::Error) -> Self {
        Self::Format(error)
    }
}

fn shaped(source: &str) -> Result<jlreq_core::ShapedText, TestError> {
    let clusters: Vec<_> = source
        .char_indices()
        .map(|(start, character)| {
            let end = start.saturating_add(character.len_utf8());
            let advance = if character.is_ascii() { EM / 2 } else { EM };
            let cluster = Cluster::new(start..end, jlreq_core::InlineExtent::from_units(advance));
            if character.is_ascii() {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        })
        .collect();
    Ok(jlreq_core::ShapedText::new(
        source,
        Size::square(EM)?,
        Frame::FullEm,
        clusters,
    )?)
}

/// Every cluster boundary of `source`, offered as an ordinary break opportunity.
///
/// A `Paragraph` with no declared breaks has none: the composer sets one line and reports it overfull rather than wrapping, and a single line is the last line, which is never justified.
/// Without this the whole corpus below composed one unjustified line per document, so no question about a line end, a line head or the expansion ladder had anywhere to be asked.
/// Kinsoku still decides which of these are legal —
/// offering a boundary is not taking it — which is what makes a prohibition question observable at all.
fn every_boundary(source: &str) -> Vec<Break> {
    boundaries_outside(source, 0..0)
}

/// The same, minus the interior of one indivisible construct.
///
/// An inline structure refuses a break inside itself — `input.break-inside-construct` —
/// so a corpus that offered one would be asking a different question of the builder than of the composer.
fn boundaries_outside(source: &str, construct: core::ops::Range<usize>) -> Vec<Break> {
    source
        .char_indices()
        .map(|(start, _)| start)
        .filter(|start| *start > 0 && !(construct.start < *start && *start < construct.end))
        .map(Break::allowed)
        .collect()
}

fn ruby_paragraph(kind: RubyKind, extent: i32) -> Result<Paragraph, TestError> {
    let base = "日本語組版と数字12の例。";
    let annotation = shaped("にほんごくみはん")?;

    let runs = if kind == RubyKind::Mono {
        vec![
            RubyRun::new(0..3, 0..6),
            RubyRun::new(3..6, 6..12),
            RubyRun::new(6..9, 12..24),
        ]
    } else {
        vec![RubyRun::new(0..9, 0..24)]
    };
    let ruby = Ruby::new(kind, 0..9, annotation, runs)?;
    Ok(
        Paragraph::builder(shaped(base)?, jlreq_core::InlineExtent::from_units(extent))
            .breaks(boundaries_outside(base, 0..9))
            .constructs([Construct::ruby(ruby)])
            .build()?,
    )
}

/// The same text with every cluster proportional, so that a code point the tables do not list can be classified by its frame rather than as an ideograph and the two answers differ.
fn proportional(source: &str) -> Result<jlreq_core::ShapedText, TestError> {
    let clusters: Vec<_> = source
        .char_indices()
        .map(|(start, character)| {
            let end = start.saturating_add(character.len_utf8());
            Cluster::new(start..end, jlreq_core::InlineExtent::from_units(EM / 2))
                .with_frame(Frame::Proportional)
        })
        .collect();
    Ok(jlreq_core::ShapedText::new(
        source,
        Size::square(EM)?,
        Frame::Proportional,
        clusters,
    )?)
}

/// A reading shorter than the base it annotates, which is the case the two ruby alignments answer differently.
fn short_ruby_paragraph(extent: i32) -> Result<Paragraph, TestError> {
    let ruby = Ruby::new(
        RubyKind::Group,
        0..9,
        shaped("よ")?,
        [RubyRun::new(0..9, 0..3)],
    )?;
    let base = "日本語組版と数字の例。";
    Ok(
        Paragraph::builder(shaped(base)?, jlreq_core::InlineExtent::from_units(extent))
            .breaks(boundaries_outside(base, 0..9))
            .constructs([Construct::ruby(ruby)])
            .build()?,
    )
}

/// Documents chosen so that every question has something to be asked about.
fn corpus() -> Result<Vec<Paragraph>, TestError> {
    let mut corpus = Vec::new();

    for steps in 4..=24_i32 {
        let extent = steps.saturating_mul(EM) / 2;
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            for source in [
                "「引用」と（注記）、そして句読点。",
                "本当？そうだ！ですか。ええ。",
                "第12章とChapter 12の対照。",
                "人々の時々の同じ々。",
                "日本語とLatinとABCと日本語の混在。",
                "ABあいうえお。",
                "あ〳〵いうえお。",
                "記号\u{2603}と本文。",
            ] {
                corpus.push(
                    Paragraph::builder(
                        shaped(source)?,
                        jlreq_core::InlineExtent::from_units(extent),
                    )
                    .breaks(every_boundary(source))
                    .writing_mode(mode)
                    .build()?,
                );
            }
            let mixed = "記号☃と±本文。";
            corpus.push(
                Paragraph::builder(
                    proportional(mixed)?,
                    jlreq_core::InlineExtent::from_units(extent),
                )
                .breaks(every_boundary(mixed))
                .writing_mode(mode)
                .build()?,
            );
        }
        for kind in [RubyKind::Mono, RubyKind::Group, RubyKind::Jukugo] {
            corpus.push(ruby_paragraph(kind, extent)?);
        }

        corpus.push(short_ruby_paragraph(extent)?);
    }
    Ok(corpus)
}

/// Everything the composer decided about one paragraph, as one comparable string.
fn render_one(
    composer: &mut Composer,
    paragraph: &Paragraph,
    style: &Style,
    into: &mut String,
) -> Result<(), TestError> {
    into.clear();
    match composer.compose(paragraph, style) {
        Ok(layout) => {
            for line in layout.lines() {
                write!(
                    into,
                    "{:?}/{}/{}/{}/{}|",
                    line.range(),
                    line.inline_origin().units(),
                    line.block_origin().units(),
                    line.inline_extent().units(),
                    line.block_extent().units()
                )?;
                for cluster in line.clusters() {
                    write!(
                        into,
                        "{},{},{};",
                        cluster.inline().units(),
                        cluster.block().units(),
                        cluster.advance().units()
                    )?;
                }
                for attachment in line.attachments() {
                    write!(
                        into,
                        "a{},{};",
                        attachment.inline().units(),
                        attachment.block().units()
                    )?;
                }
            }
            for diagnostic in layout.diagnostics() {
                write!(into, "!{diagnostic:?}")?;
            }
        },
        Err(error) => write!(into, "refused {error:?}")?,
    }
    Ok(())
}

/// Whether any document in `corpus` composes differently under any two of `answers`.
///
/// The question is only whether some input tells the answers apart, so the walk stops at the first document that does.
/// That is what makes the sweep affordable: a question the corpus *can* hear usually parts on one of the first few documents, and only a question it cannot hear pays for all four hundred and twenty.
/// Before this, every question composed the whole corpus once per answer whether or not the first document had already settled it — forty-five seconds of a forty-six-second test suite, which mutation testing then paid again for every one of thirteen hundred mutants.
fn tells_them_apart(
    corpus: &[Paragraph],
    answers: &[Result<Style, StyleError>],
) -> Result<bool, TestError> {
    let refusals: Vec<Option<&StyleError>> =
        answers.iter().map(|answer| answer.as_ref().err()).collect();
    if refusals.windows(2).any(|pair| pair[0] != pair[1]) {
        return Ok(true);
    }
    let styles: Vec<&Style> = answers
        .iter()
        .filter_map(|answer| match answer.as_ref() {
            Ok(style) => Some(style),
            Err(_) => None,
        })
        .collect();
    let Some((first, rest)) = styles.split_first() else {
        return Ok(false);
    };

    let mut composer = Composer::new();
    let mut baseline = String::new();
    let mut other = String::new();
    for paragraph in corpus {
        render_one(&mut composer, paragraph, first, &mut baseline)?;
        for style in rest {
            render_one(&mut composer, paragraph, style, &mut other)?;
            if baseline != other {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Questions this corpus cannot tell the answers of apart.
///
/// A name here is **not** a defect on its own: a question the composer answers only for an input this corpus does not hold looks exactly the same from here.
/// Each of these is read by the pipeline and has a targeted test of its own in `public_api.rs`; what the list records is the reach of this corpus,
/// and the corpus is the first thing to widen when a name is added.
///
/// Five names left this list at once, and how is the argument for the sweep.
/// Every document here declared no break opportunity, so the composer set one line per document and reported it overfull; one line is the last line, and the last line is never justified.
/// Nothing about a line end, a line head or the expansion ladder had anywhere to be asked, and the list recorded that as eight questions the corpus "could not tell apart".
/// Offering every cluster boundary — which is what a real caller's UAX #14 pass does, and what the census has always done — is the whole change, and it unsilenced `spacing.line_end_punctuation`, `spacing.line_end_full_stop_comma`,
/// `kinsoku.iteration_mark_at_line_head`,
/// `adjustment.japanese_latin_expansion_ceiling` and `adjustment.expansion_order`.
///
/// The last of those had been here for a different reason — it read nothing at all, a knob that turned and did nothing — until `docs/decisions/western-character-fourth-order-expansion.md` gave its two answers §E.2 note 11's own coordinate.
/// The sweep found that defect without being told, and then measured the repair.
const KNOWN_SILENT: &[&str] = &[
    "ruby.overhang_indent",
    "ruby.alignment",
    "kinsoku.grouped_numeral_before_western",
    "spacing.sentence_medial_dividing_mark",
    "adjustment.preference",
    "classification.unlisted_code_point",
    "classification.grouped_numeral_qualification",
    "kinsoku.relaxation_mechanism",
];

/// One `#[test]` per question, and the list of the questions asked.
///
/// One test rather than one loop inside one test, because a test is the unit the harness parallelizes: twenty-three questions that each compose a corpus are twenty-three independent walks, and running them one after another on an eighteen-core machine was leaving seventeen of them idle.
/// It also makes the failure say which question moved without a list to read.
macro_rules! sweep {
    ($( $name:ident : $question:literal => $setter:ident [$($value:expr),+ $(,)?] ; )+) => {
        /// Every question this file sweeps, in the order they are declared.
        const ASKED: &[&str] = &[$($question),+];

        $(
            #[test]
            fn $name() -> Result<(), TestError> {
                let answers: Vec<Result<Style, StyleError>> = [$($value),+]
                    .into_iter()
                    .map(|value| Style::builder().$setter(value).build())
                    .collect();
                let paragraphs = corpus()?;
                let heard = tells_them_apart(&paragraphs, &answers)?;
                let expected = !KNOWN_SILENT.contains(&$question);
                assert_eq!(
                    heard,
                    expected,
                    "`{question}` is {was} by this corpus and `KNOWN_SILENT` says it is {said}",
                    question = $question,
                    was = if heard { "heard" } else { "not heard" },
                    said = if expected { "heard" } else { "not heard" },
                );
                Ok(())
            }
        )+
    };
}

sweep! {
    kinsoku_level: "kinsoku.level" => kinsoku_level [
        KinsokuLevel::VeryLoose,
        KinsokuLevel::Loose,
        KinsokuLevel::Strict,
        KinsokuLevel::VeryStrict,
    ];
    reduction_table: "adjustment.reduction_table" => reduction_table [
        ReductionTable::Table3,
        ReductionTable::Table4,
        ReductionTable::Table5,
    ];
    line_end_punctuation: "spacing.line_end_punctuation" => line_end_punctuation [
        LineEndPunctuation::HalfEm,
        LineEndPunctuation::Solid,
    ];
    line_end_full_stop_comma: "spacing.line_end_full_stop_comma" => line_end_full_stop_comma [
        LineEndFullStopComma::Preferred,
        LineEndFullStopComma::Jis,
    ];
    line_head_opening_bracket: "spacing.line_head_opening_bracket" => line_head_opening_bracket [
        LineHeadOpeningBracket::Pattern1,
        LineHeadOpeningBracket::Pattern2,
        LineHeadOpeningBracket::Pattern3,
    ];
    ruby_overhang_kana: "ruby.overhang_kana" => ruby_overhang_kana [
        RubyOverhangKana::Kana,
        RubyOverhangKana::Jis,
        RubyOverhangKana::Any,
        RubyOverhangKana::None,
    ];
    ruby_overhang_indent: "ruby.overhang_indent" => ruby_overhang_indent [
        RubyOverhangIndent::Permitted,
        RubyOverhangIndent::Prohibited,
    ];
    ruby_alignment: "ruby.alignment" => ruby_alignment [
        RubyAlignment::Nakatsuki,
        RubyAlignment::Katatsuki,
    ];
    group_ruby_distribution: "ruby.group_distribution" => group_ruby_distribution [
        GroupRubyDistribution::Jis,
        GroupRubyDistribution::Flush,
    ];
    jukugo_ruby_layout: "ruby.jukugo_layout" => jukugo_ruby_layout [
        JukugoRubyLayout::Group,
        JukugoRubyLayout::Phonetic,
    ];
    iteration_mark_at_line_head: "kinsoku.iteration_mark_at_line_head" => iteration_mark_at_line_head [
        IterationMarkAtLineHead::Prohibited,
        IterationMarkAtLineHead::Permitted,
        IterationMarkAtLineHead::Replaced,
    ];
    hanging_punctuation: "adjustment.hanging_punctuation" => hanging_punctuation [
        HangingPunctuation::None,
        HangingPunctuation::Hanging,
    ];
    grouped_numeral_before_western: "kinsoku.grouped_numeral_before_western" => grouped_numeral_before_western [
        GroupedNumeralBeforeWestern::Breakable,
        GroupedNumeralBeforeWestern::Unbreakable,
    ];
    sentence_medial_dividing_mark: "spacing.sentence_medial_dividing_mark" => sentence_medial_dividing_mark [
        SentenceMedialDividingMark::Solid,
        SentenceMedialDividingMark::QuarterEm,
    ];
    japanese_latin_expansion_ceiling: "adjustment.japanese_latin_expansion_ceiling" => japanese_latin_expansion_ceiling [
        JapaneseLatinExpansionCeiling::HalfEm,
        JapaneseLatinExpansionCeiling::ThirdEm,
        JapaneseLatinExpansionCeiling::Rigid,
    ];
    expansion_order: "adjustment.expansion_order" => expansion_order [
        ExpansionOrder::Jis,
        ExpansionOrder::Implementation,
    ];
    adjustment_preference: "adjustment.preference" => adjustment_preference [
        AdjustmentPreference::LeastAdjustment,
        AdjustmentPreference::EvenTexture,
    ];
    remainder: "adjustment.remainder" => remainder [
        Remainder::Leading,
        Remainder::Trailing,
    ];
    unlisted_code_point: "classification.unlisted_code_point" => unlisted_code_point [
        UnlistedCodePoint::ByFrame,
        UnlistedCodePoint::Ideographic,
    ];
    ambiguous_context: "classification.ambiguous_context" => ambiguous_context [
        AmbiguousContext::LowestClass,
        AmbiguousContext::HighestClass,
    ];
    grouped_numeral_qualification: "classification.grouped_numeral_qualification" => grouped_numeral_qualification [
        GroupedNumeralQualification::ByWidth,
        GroupedNumeralQualification::ByRole,
    ];
    relaxation_mechanism: "kinsoku.relaxation_mechanism" => relaxation_mechanism [
        RelaxationMechanism::Reclassify,
        RelaxationMechanism::Matrix,
    ];
    inseparable_kind: "spacing.inseparable_kind" => inseparable_kind [
        InseparableKind::MarkFamily,
        InseparableKind::Member,
    ];
}

/// Every question `Style` publishes is one this file sweeps, and nothing else is.
///
/// The sweep is a coverage statement, and a coverage statement that quietly stopped covering a question would be worth less than no statement at all.
/// `Style::answers` names every question the specification inventories, and `xtask api` holds that against `spec/derived/questions.tsv`, so this is the whole chain.
#[test]
fn every_published_question_is_swept() {
    let published: Vec<&str> = Style::default()
        .answers()
        .iter()
        .map(|(question, _)| *question)
        .collect();
    let mut asked: Vec<&str> = ASKED.to_vec();
    let mut expected: Vec<&str> = published;
    asked.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        asked, expected,
        "a published question this file does not ask"
    );
    assert_eq!(ASKED.len(), Style::QUESTIONS);

    for silent in KNOWN_SILENT {
        assert!(
            ASKED.contains(silent),
            "`{silent}` is listed as silent and is not asked"
        );
    }
}
