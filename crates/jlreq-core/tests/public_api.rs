// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Black-box acceptance tests for the intentionally small public API.

mod grid_support;
mod text_support;

use grid_support::GridOfCells;

use jlreq_core::{
    Alignment, Break, Cluster, ClusterRole, Composer, CompositionLimits, CompositionResource,
    Construct, CoordinateTransform, Frame, InputErrorCode, Paragraph, Registered, Ruby, RubyKind,
    RubyRun, ShapedText, Size, Style, TabAlignment, TabStop, Widow, WritingMode,
    style::{
        AdjustmentPreference, AmbiguousContext, ExpansionOrder, GroupRubyDistribution,
        GroupedNumeralBeforeWestern, GroupedNumeralQualification, HangingPunctuation,
        IterationMarkAtLineHead, JapaneseLatinExpansionCeiling, JukugoRubyLayout, KinsokuLevel,
        LineEndFullStopComma, LineEndPunctuation, LineHeadOpeningBracket, ReductionTable,
        RelaxationMechanism, Remainder, RubyAlignment, RubyOverhangIndent, RubyOverhangKana,
        SentenceMedialDividingMark, UnlistedCodePoint,
    },
    trace::{Categories, Event, Fact, Trace},
};

#[derive(Debug)]
enum FixtureError {
    Input(jlreq_core::InputError),
    Composition(jlreq_core::ComposeError),
    Style(jlreq_core::StyleError),
    Missing(&'static str),
    Mismatch(String),
}

impl From<jlreq_core::InputError> for FixtureError {
    fn from(error: jlreq_core::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<jlreq_core::ComposeError> for FixtureError {
    fn from(error: jlreq_core::ComposeError) -> Self {
        Self::Composition(error)
    }
}

impl From<jlreq_core::StyleError> for FixtureError {
    fn from(error: jlreq_core::StyleError) -> Self {
        Self::Style(error)
    }
}

impl core::fmt::Display for FixtureError {
    fn fmt(&self, output: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(output),
            Self::Composition(error) => error.fmt(output),
            Self::Style(error) => error.fmt(output),
            Self::Missing(context) => output.write_str(context),
            Self::Mismatch(context) => output.write_str(context),
        }
    }
}

macro_rules! compose_ok {
    ($paragraph:expr, $style:expr) => {
        jlreq_core::compose($paragraph, $style).expect("fixture stays within composition limits")
    };
}

fn shaped(source: &str, frame: Frame, advance: i32) -> Result<ShapedText, jlreq_core::InputError> {
    let clusters = text_support::characters(source)
        .map(|(range, _)| Cluster::new(range, jlreq_core::InlineExtent::from_units(advance)));
    ShapedText::new(source, Size::square(1_000)?, frame, clusters)
}

#[test]
fn every_one_of_the_settings_accepts_a_non_default_choice() {
    let choices = [
        Style::builder()
            .kinsoku_level(KinsokuLevel::VeryStrict)
            .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
            .relaxation_mechanism(RelaxationMechanism::Matrix),
        Style::builder().reduction_table(ReductionTable::Table4),
        Style::builder().line_end_punctuation(LineEndPunctuation::Solid),
        Style::builder().line_end_full_stop_comma(LineEndFullStopComma::Jis),
        Style::builder().line_head_opening_bracket(LineHeadOpeningBracket::Pattern2),
        Style::builder().ruby_overhang_kana(RubyOverhangKana::None),
        Style::builder().ruby_overhang_indent(RubyOverhangIndent::Prohibited),
        Style::builder().ruby_alignment(RubyAlignment::Katatsuki),
        Style::builder().group_ruby_distribution(GroupRubyDistribution::Flush),
        Style::builder().jukugo_ruby_layout(JukugoRubyLayout::Phonetic),
        Style::builder().iteration_mark_at_line_head(IterationMarkAtLineHead::Replaced),
        Style::builder().hanging_punctuation(HangingPunctuation::Hanging),
        Style::builder().grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable),
        Style::builder().sentence_medial_dividing_mark(SentenceMedialDividingMark::QuarterEm),
        Style::builder().japanese_latin_expansion_ceiling(JapaneseLatinExpansionCeiling::Rigid),
        Style::builder().expansion_order(ExpansionOrder::Implementation),
        Style::builder().adjustment_preference(AdjustmentPreference::EvenTexture),
        Style::builder().remainder(Remainder::Trailing),
        Style::builder().unlisted_code_point(UnlistedCodePoint::Ideographic),
        Style::builder().ambiguous_context(AmbiguousContext::HighestClass),
        Style::builder().grouped_numeral_qualification(GroupedNumeralQualification::ByRole),
        Style::builder().relaxation_mechanism(RelaxationMechanism::Matrix),
    ];
    for (ordinal, choice) in choices.into_iter().enumerate() {
        assert!(choice.build().is_ok(), "non-default choice {ordinal}");
    }
}

#[test]
fn contradictory_style_combinations_have_stable_codes() {
    let grouped = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryStrict)
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect_err("default breakable grouped numerals conflict");
    assert_eq!(grouped.code(), "style.very-strict-grouped-numeral");

    let relaxation = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryStrict)
        .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
        .build()
        .expect_err("default reclassification conflicts");
    assert_eq!(relaxation.code(), "style.very-strict-relaxation");
}

#[test]
fn default_is_permanently_the_dated_jlreq_profile() {
    assert_eq!(Style::default(), Style::jlreq_2020());
    assert_ne!(Style::book_2020(), Style::jlreq_2020());
    assert_ne!(Style::magazine_2020(), Style::newspaper_2020());
    assert_ne!(Style::jis_reading_2020(), Style::jlreq_2020());
}

#[test]
fn all_nine_constructs_compose_in_both_writing_modes() {
    let annotation = shaped("に", Frame::FullEm, 500).expect("valid annotation");
    let ruby = Ruby::new(
        RubyKind::Group,
        0..3,
        annotation.clone(),
        [RubyRun::new(0..3, 0..3)],
    )
    .expect("valid group ruby");
    let constructs = [
        Construct::ruby(ruby),
        Construct::tate_chu_yoko(0..3),
        Construct::emphasis_dots(0..3, '・'),
        Construct::warichu(0..3),
        Construct::furiwake(0..3, 1, jlreq_core::BlockExtent::zero()),
        Construct::jidori(0..3, 2),
        Construct::reference_mark(0..3, annotation.clone()),
        Construct::script(0..3, annotation),
        Construct::formula(0..3),
    ];

    for mode in WritingMode::ALL {
        for construct in &constructs {
            let text = shaped("日", Frame::FullEm, 1_000).expect("valid base");
            let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_000))
                .constructs([construct.clone()])
                .writing_mode(mode)
                .build()
                .expect("valid construct paragraph");
            let layout = compose_ok!(&paragraph, &Style::default());
            assert_eq!(layout.lines().len(), 1);
            assert_eq!(layout.lines()[0].clusters().len(), 1);
        }
    }
}

fn jidori_facts(paragraph: &Paragraph) -> Vec<Fact> {
    let style = Style::default();
    let mut trace = Trace::with_categories(Categories::JIDORI);
    let traced = jlreq_core::compose_traced(paragraph, &style, &mut trace);
    assert!(traced.is_ok(), "{traced:?}");
    assert_eq!(traced, jlreq_core::compose(paragraph, &style));
    trace.events().iter().map(Event::fact).cloned().collect()
}

#[test]
fn jidori_trace_omits_unplaced_nested_runs() {
    for nested in [0..3, 3..6] {
        let text = shaped("日本語", Frame::FullEm, 1_000).expect("three full cells");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(12_000))
            .constructs([Construct::jidori(0..6, 4), Construct::jidori(nested, 8)])
            .alignment(Alignment::Start)
            .build()
            .expect("the ranges may nest");
        assert_eq!(
            jidori_facts(&paragraph),
            [Fact::Jidori {
                construct: 0,
                cells: 4,
                natural: 2_000,
                target: 4_000,
                surplus: 2_000,
                sites: 1,
            }]
        );
    }
}

#[test]
fn jidori_trace_distinguishes_coincident_declarations() {
    for (first, second, target) in [(4, 6, 4_000), (6, 4, 6_000), (4, 4, 4_000)] {
        let text = shaped("日本", Frame::FullEm, 1_000).expect("two full cells");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(12_000))
            .constructs([
                Construct::jidori(0..6, first),
                Construct::jidori(0..6, second),
            ])
            .alignment(Alignment::Start)
            .build()
            .expect("the ranges may coincide");
        assert_eq!(
            jidori_facts(&paragraph),
            [Fact::Jidori {
                construct: 0,
                cells: first,
                natural: 2_000,
                target,
                surplus: target - 2_000,
                sites: 1,
            }]
        );
    }
}

#[test]
fn jidori_trace_keeps_the_callers_declaration_order() {
    for mode in WritingMode::ALL {
        let text = shaped("日本語文", Frame::FullEm, 1_000).expect("four full cells");
        let plain = Paragraph::builder(text.clone(), jlreq_core::InlineExtent::from_units(12_000))
            .writing_mode(mode)
            .build()
            .expect("valid plain line");
        assert_eq!(jidori_facts(&plain), []);
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(12_000))
            .constructs([Construct::jidori(6..12, 5), Construct::jidori(0..6, 3)])
            .writing_mode(mode)
            .alignment(Alignment::Start)
            .build()
            .expect("disjoint runs in reverse order");
        assert_eq!(
            jidori_facts(&paragraph),
            [
                Fact::Jidori {
                    construct: 0,
                    cells: 5,
                    natural: 2_000,
                    target: 5_000,
                    surplus: 3_000,
                    sites: 1,
                },
                Fact::Jidori {
                    construct: 1,
                    cells: 3,
                    natural: 2_000,
                    target: 3_000,
                    surplus: 1_000,
                    sites: 1,
                },
            ]
        );
    }
}

#[test]
fn jidori_trace_keeps_nested_runs_selected_at_different_starts() {
    let text = shaped("日本語", Frame::FullEm, 1_000).expect("three full cells");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(16_000))
        .constructs([Construct::jidori(3..6, 8), Construct::jidori(0..6, 4)])
        .alignment(Alignment::Start)
        .build()
        .expect("two selected ranges");
    assert_eq!(
        jidori_facts(&paragraph),
        [
            Fact::Jidori {
                construct: 0,
                cells: 8,
                natural: 1_000,
                target: 8_000,
                surplus: 7_000,
                sites: 0,
            },
            Fact::Jidori {
                construct: 1,
                cells: 4,
                natural: 2_000,
                target: 4_000,
                surplus: 2_000,
                sites: 1,
            },
        ]
    );
}

#[test]
fn jidori_fills_declared_cells_and_keeps_its_outer_boundary_separate() {
    for mode in WritingMode::ALL {
        let text = shaped("日本語", Frame::FullEm, 1_000).expect("valid jidori fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
            .constructs([Construct::jidori(0..6, 4)])
            .writing_mode(mode)
            .alignment(Alignment::Start)
            .build()
            .expect("valid jidori paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        let line = &layout.lines()[0];
        assert_eq!(
            line.clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            [0, 3_000, 4_000]
        );
        assert_eq!(
            line.clusters()
                .iter()
                .map(|placement| placement.advance().units())
                .collect::<Vec<_>>(),
            [3_000, 1_000, 1_000]
        );
        assert_eq!(line.inline_extent().units(), 5_000);
    }
}

#[test]
fn jidori_leaves_trailing_space_when_no_internal_boundary_can_expand() {
    for source in ["日", "——"] {
        let text = shaped(source, Frame::FullEm, 1_000).expect("valid closed jidori fixture");
        let end = source.len();
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .constructs([Construct::jidori(0..end, 4)])
            .alignment(Alignment::Start)
            .build()
            .expect("valid closed jidori paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        let line = &layout.lines()[0];
        assert_eq!(line.inline_extent().units(), 4_000);
        assert_eq!(line.clusters()[0].inline().units(), 0);
        assert_eq!(
            line.clusters()
                .last()
                .expect("non-empty line")
                .advance()
                .units(),
            if source == "日" { 4_000 } else { 3_000 }
        );
    }
}

#[test]
fn vertical_western_text_exposes_upright_rotated_and_tate_chu_yoko_methods() {
    let upright = Paragraph::builder(
        shaped("Ａ", Frame::FullEm, 1_000).expect("valid upright fixture"),
        jlreq_core::InlineExtent::from_units(1_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid upright paragraph");
    let upright_layout = compose_ok!(&upright, &Style::default());
    let upright_cluster = &upright_layout.lines()[0].clusters()[0];
    assert_eq!(upright_cluster.writing_mode(), WritingMode::VerticalRl);
    assert_eq!(upright_cluster.transform(), CoordinateTransform::Identity);

    let rotated = Paragraph::builder(
        shaped("AB", Frame::Proportional, 500).expect("valid rotated fixture"),
        jlreq_core::InlineExtent::from_units(1_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid rotated paragraph");
    let rotated_layout = compose_ok!(&rotated, &Style::default());
    assert!(rotated_layout.lines()[0].clusters().iter().all(|cluster| {
        cluster.writing_mode() == WritingMode::VerticalRl
            && cluster.transform() == CoordinateTransform::RotateClockwise
    }));

    let tate_chu_yoko = Paragraph::builder(
        shaped("12", Frame::Proportional, 500).expect("valid tate-chu-yoko fixture"),
        jlreq_core::InlineExtent::from_units(1_000),
    )
    .constructs([Construct::tate_chu_yoko(0..2)])
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid tate-chu-yoko paragraph");
    let tate_chu_yoko_layout = compose_ok!(&tate_chu_yoko, &Style::default());
    assert!(
        tate_chu_yoko_layout.lines()[0]
            .clusters()
            .iter()
            .all(|cluster| {
                cluster.writing_mode() == WritingMode::HorizontalTb
                    && cluster.transform() == CoordinateTransform::TateChuYoko
            })
    );
}

#[test]
fn tate_chu_yoko_is_one_centered_solid_item_in_a_vertical_line() {
    let text = ShapedText::new(
        "日123本語",
        Size::square(1_000).expect("positive base size"),
        Frame::FullEm,
        [
            Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(3..4, jlreq_core::InlineExtent::from_units(400))
                .with_frame(Frame::Proportional),
            Cluster::new(4..5, jlreq_core::InlineExtent::from_units(400))
                .with_frame(Frame::Proportional),
            Cluster::new(5..6, jlreq_core::InlineExtent::from_units(400))
                .with_frame(Frame::Proportional),
            Cluster::new(6..9, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(9..12, jlreq_core::InlineExtent::from_units(1_000)),
        ],
    )
    .expect("valid mixed vertical fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
        .breaks([Break::mandatory(9)])
        .constructs([Construct::tate_chu_yoko(3..6)])
        .alignment(Alignment::Justify)
        .writing_mode(WritingMode::VerticalRl)
        .build()
        .expect("valid tate-chu-yoko paragraph");

    let layout = compose_ok!(&paragraph, &Style::default());
    let first = &layout.lines()[0];
    assert_eq!(first.inline_extent().units(), 4_000);
    assert_eq!(first.block_extent().units(), 1_200);
    assert_eq!(first.clusters()[0].inline().units(), 0);
    assert_eq!(first.clusters()[4].inline().units(), 3_000);

    let digits = &first.clusters()[1..4];
    assert_eq!(digits[0].inline().units(), 1_500);
    assert_eq!(digits[1].inline().units(), 1_500);
    assert_eq!(digits[2].inline().units(), 1_500);

    assert_eq!(digits[0].block().units(), -800);
    assert_eq!(digits[1].block().units(), -400);
    assert_eq!(digits[2].block().units(), 0);
    assert!(digits.iter().all(|cluster| {
        cluster.writing_mode() == WritingMode::HorizontalTb
            && cluster.transform() == CoordinateTransform::TateChuYoko
    }));

    assert_eq!(layout.lines()[1].block_origin().units(), -1_200);
}

#[test]
fn tate_chu_yoko_punctuation_boundaries_follow_the_directional_half_em_rules() {
    let cases = [
        ("）12", 1_000, None, 2_000),
        ("。12", 1_000, None, 2_000),
        ("、12", 1_000, None, 2_000),
        ("「12", 500, None, 1_500),
        ("12（", 0, Some(1_500), 2_000),
        ("12）", 0, Some(1_000), 2_000),
        ("12。", 0, Some(1_000), 2_000),
        ("12、", 0, Some(1_000), 2_000),
    ];

    for (source, expected_digits, expected_following, expected_extent) in cases {
        let digit_start = source.find('1').expect("fixture contains a digit run");
        let clusters = text_support::characters(source).map(|(range, character)| {
            let cluster = Cluster::new(
                range,
                jlreq_core::InlineExtent::from_units(if character.is_ascii_digit() {
                    500
                } else {
                    1_000
                }),
            );
            if character.is_ascii_digit() {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        });
        let text = ShapedText::new(
            source,
            Size::square(1_000).expect("positive punctuation fixture size"),
            Frame::FullEm,
            clusters,
        )
        .expect("valid punctuation fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .constructs([Construct::tate_chu_yoko(
                digit_start..digit_start.checked_add(2).expect("two fixture digits"),
            )])
            .writing_mode(WritingMode::VerticalRl)
            .build()
            .expect("valid punctuation paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        let line = &layout.lines()[0];
        let first_digit = line
            .clusters()
            .iter()
            .find(|cluster| cluster.range().start == digit_start)
            .expect("placed first digit");
        assert_eq!(
            first_digit.inline().units(),
            expected_digits,
            "source {source}"
        );
        if let Some(expected) = expected_following {
            assert_eq!(
                line.clusters()
                    .last()
                    .expect("following punctuation")
                    .inline()
                    .units(),
                expected,
                "source {source}"
            );
        }
        assert_eq!(
            line.inline_extent().units(),
            expected_extent,
            "source {source}"
        );
    }
}

#[test]
fn tate_chu_yoko_preserves_a_full_stop_at_a_mandatory_line_end() {
    {
        let text = ShapedText::new(
            "。12",
            Size::square(1_000).expect("positive line-end fixture size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..4, jlreq_core::InlineExtent::from_units(500))
                    .with_frame(Frame::Proportional),
                Cluster::new(4..5, jlreq_core::InlineExtent::from_units(500))
                    .with_frame(Frame::Proportional),
            ],
        )
        .expect("valid line-end fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_000))
            .breaks([Break::mandatory(3)])
            .constructs([Construct::tate_chu_yoko(3..5)])
            .writing_mode(WritingMode::VerticalRl)
            .build()
            .expect("valid line-end paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines()[0].inline_extent().units(), 1_000);
        assert_eq!(layout.lines()[0].clusters()[0].advance().units(), 1_000);
    }
}

#[test]
fn tate_chu_yoko_keeps_a_multi_key_cluster_indivisible() {
    {
        let text = ShapedText::new(
            "。x12",
            Size::square(1_000).expect("positive multi-key fixture size"),
            Frame::Proportional,
            [
                Cluster::new(0..4, jlreq_core::InlineExtent::from_units(1_500)),
                Cluster::new(4..5, jlreq_core::InlineExtent::from_units(500)),
                Cluster::new(5..6, jlreq_core::InlineExtent::from_units(500)),
            ],
        )
        .expect("valid indivisible proportional fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
            .constructs([Construct::tate_chu_yoko(4..6)])
            .writing_mode(WritingMode::VerticalRl)
            .build()
            .expect("valid multi-key paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(
            layout.lines()[0].clusters()[1].inline().units(),
            1_500,
            "a multi-code-point shaping cluster is not classified by its first character alone"
        );
    }
}

#[test]
fn appendix_a_opening_brackets_are_not_limited_to_a_handwritten_subset() {
    let text = shaped("日⦅日", Frame::FullEm, 1_000).expect("valid Appendix A fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
        .build()
        .expect("valid Appendix A paragraph");

    let layout = compose_ok!(&paragraph, &Style::default());
    let line = &layout.lines()[0];
    assert_eq!(
        line.clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        vec![0, 1_500, 2_000]
    );
    assert_eq!(line.inline_extent().units(), 3_000);
}

#[test]
fn sentence_medial_dividing_mark_choice_requires_the_declared_role() {
    let compose_with = |choice, role| {
        let text = ShapedText::new(
            "日？日",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..6, jlreq_core::InlineExtent::from_units(1_000)).with_role(role),
                Cluster::new(6..9, jlreq_core::InlineExtent::from_units(1_000)),
            ],
        )
        .expect("valid dividing-mark fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .build()
            .expect("valid dividing-mark paragraph");
        let style = Style::builder()
            .sentence_medial_dividing_mark(choice)
            .build()
            .expect("consistent dividing-mark style");
        compose_ok!(&paragraph, &style).lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        compose_with(
            SentenceMedialDividingMark::Solid,
            ClusterRole::SentenceMedial,
        ),
        [0, 1_000, 2_000]
    );
    assert_eq!(
        compose_with(
            SentenceMedialDividingMark::QuarterEm,
            ClusterRole::SentenceMedial,
        ),
        [0, 1_250, 2_500]
    );
    assert_eq!(
        compose_with(
            SentenceMedialDividingMark::QuarterEm,
            ClusterRole::SentenceTerminator,
        ),
        [0, 1_000, 3_000],
        "the medial alternative is not guessed; the independent sentence-final rule inserts one em"
    );
}

#[test]
fn a_wrapped_sentence_terminator_keeps_a_whole_em_only_when_it_fits() {
    let text = ShapedText::new(
        "日？日",
        Size::square(1_000).expect("positive size"),
        Frame::FullEm,
        [
            Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(3..6, jlreq_core::InlineExtent::from_units(1_000))
                .with_role(ClusterRole::SentenceTerminator),
            Cluster::new(6..9, jlreq_core::InlineExtent::from_units(1_000)),
        ],
    )
    .expect("valid sentence-final dividing-mark fixture");

    {
        let one_line =
            Paragraph::builder(text.clone(), jlreq_core::InlineExtent::from_units(4_000))
                .build()
                .expect("valid one-line paragraph");
        let layout = compose_ok!(&one_line, &Style::default());
        assert_eq!(layout.lines().len(), 1);
        assert_eq!(layout.lines()[0].inline_extent().units(), 4_000);
        assert_eq!(
            layout.lines()[0]
                .clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            [0, 1_000, 3_000],
            "a sentence-final dividing mark carries a fixed one-em following space"
        );
    }

    for (measure, end) in [(3_000, 3_000), (2_999, 2_000), (2_000, 2_000)] {
        let wrapped =
            Paragraph::builder(text.clone(), jlreq_core::InlineExtent::from_units(measure))
                .breaks([Break::allowed(6)])
                .build()
                .expect("valid wrapping paragraph");
        let layout = compose_ok!(&wrapped, &Style::default());
        assert_eq!(layout.lines().len(), 2);
        assert_eq!(layout.lines()[0].range(), 0..6);
        assert_eq!(layout.lines()[0].inline_extent().units(), end, "{measure}");
        assert_eq!(layout.lines()[1].range(), 6..9);
        assert_eq!(layout.lines()[1].clusters()[0].inline().units(), 0);
    }
}

/// §3.1.6's own first Note, and what it means for an author who typed the space.
///
/// > Many implementations use full-width ideographic space (cl-14) for the one em spacing
/// > to be appended after dividing punctuation marks (cl-04).
///
/// The Note says the character *is* the one em, not a second one beside it, so a composer that charges §3.1.6's own em on top of an author's cl-14 sets two ems at a coordinate the specification states one for.
/// The second half is §3.1.6's own line-end rule read through the same Note: "do not carry over the one em space usually appended after the dividing punctuation marks to the line head of the next line; the line in this case should be set tentsuki" — which, when the em is a character, is a statement about that character (`docs/decisions/sentence-final-one-em-realization.md`).
#[test]
fn an_authors_ideographic_space_is_the_sentence_final_one_em_and_never_indents_a_line() {
    let text = || {
        ShapedText::new(
            "日？　日",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..6, jlreq_core::InlineExtent::from_units(1_000))
                    .with_role(ClusterRole::SentenceTerminator),
                Cluster::new(6..9, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(9..12, jlreq_core::InlineExtent::from_units(1_000)),
            ],
        )
        .expect("valid realized-one-em fixture")
    };

    {
        let whole = Paragraph::builder(text(), jlreq_core::InlineExtent::from_units(8_000))
            .build()
            .expect("valid one-line paragraph");
        let layout = compose_ok!(&whole, &Style::default());
        assert_eq!(layout.lines().len(), 1);
        assert_eq!(
            layout.lines()[0]
                .clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            [0, 1_000, 2_000, 3_000],
            "the author's cl-14 carries §3.1.6's one em; the composer does not charge a second"
        );
        assert_eq!(layout.lines()[0].inline_extent().units(), 4_000);
    }

    {
        let wrapped = Paragraph::builder(text(), jlreq_core::InlineExtent::from_units(2_000))
            .breaks([Break::allowed(6)])
            .build()
            .expect("valid wrapping paragraph");
        let layout = compose_ok!(&wrapped, &Style::default());
        assert_eq!(layout.lines().len(), 2);
        assert_eq!(layout.lines()[1].range(), 6..12);
        assert_eq!(
            layout.lines()[1]
                .clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            [0, 0],
            "the realized em is not carried to the next line head; the line is set tentsuki"
        );
        assert_eq!(layout.lines()[1].inline_extent().units(), 1_000);
    }
}

/// A style survives being written down, in the specification's own vocabulary.
///
/// `Style::answers` and `StyleBuilder::answer` are inverses over the whole policy space,
/// which is what lets a caller put a composition policy in a file — a replay bundle, a conformance request, a configuration — and get the same policy back.
/// The names are `spec/derived/questions.tsv`'s rather than this crate's field names, so the round trip goes through the vocabulary every other implementation reads too.
#[test]
fn every_policy_answer_round_trips_through_its_published_name() {
    let presets = [
        Style::jlreq_2020(),
        Style::book_2020(),
        Style::magazine_2020(),
        Style::newspaper_2020(),
        Style::jis_reading_2020(),
        Style::default(),
    ];
    for style in presets {
        let answers = style.answers();
        assert_eq!(answers.len(), Style::QUESTIONS);
        let mut builder = Style::builder();
        for (question, answer) in answers {
            builder = builder
                .answer(question, answer)
                .unwrap_or_else(|error| panic!("{question}={answer}: {}", error.code()));
        }
        let restored = builder
            .build()
            .expect("a preset's own answers are consistent");
        assert_eq!(restored, style, "answers: {answers:?}");
    }

    let mut names: Vec<&str> = Style::default()
        .answers()
        .iter()
        .map(|(question, _)| *question)
        .collect();
    names.sort_unstable();
    let total = names.len();
    names.dedup();
    assert_eq!(names.len(), total, "a question is named twice");

    let one = Style::builder()
        .answer("kinsoku.level", "loose")
        .expect("a stated answer")
        .build()
        .expect("consistent");
    assert_eq!(one.kinsoku_level(), KinsokuLevel::Loose);
    assert_eq!(
        one.answers()
            .iter()
            .filter(|(_, answer)| *answer != "loose")
            .count(),
        Style::QUESTIONS - 1
    );

    assert_eq!(
        Style::builder()
            .answer("kinsoku.levels", "loose")
            .expect_err("no question has that name")
            .code(),
        "style.unknown-question"
    );
    assert_eq!(
        Style::builder()
            .answer("kinsoku.level", "quite-loose")
            .expect_err("that question has no such answer")
            .code(),
        "style.unknown-answer"
    );

    assert_eq!(
        Style::builder()
            .answer("kinsoku.level", "very-strict")
            .expect("a stated answer")
            .answer("kinsoku.grouped_numeral_before_western", "breakable")
            .expect("a stated answer")
            .build()
            .expect_err("very-strict excludes a breakable grouped-numeral boundary")
            .code(),
        "style.very-strict-grouped-numeral"
    );
}

#[test]
fn classification_choices_change_black_box_spacing_and_breaks() {
    let unlisted = |choice| {
        let text = ShapedText::new(
            "🦀日",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..4, jlreq_core::InlineExtent::from_units(700))
                    .with_size(Size::square(700).expect("positive emoji size"))
                    .with_frame(Frame::Proportional),
                Cluster::new(4..7, jlreq_core::InlineExtent::from_units(1_000)),
            ],
        )
        .expect("valid unlisted fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
            .build()
            .expect("valid unlisted paragraph");
        let style = Style::builder()
            .unlisted_code_point(choice)
            .build()
            .expect("consistent unlisted style");
        compose_ok!(&paragraph, &style).lines()[0].clusters()[1]
            .inline()
            .units()
    };
    assert_eq!(unlisted(UnlistedCodePoint::ByFrame), 950);
    assert_eq!(unlisted(UnlistedCodePoint::Ideographic), 700);

    let ambiguous = |choice| {
        let text = ShapedText::new(
            "↔A",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..4, jlreq_core::InlineExtent::from_units(400))
                    .with_size(Size::square(400).expect("positive Latin size"))
                    .with_frame(Frame::Proportional),
            ],
        )
        .expect("valid ambiguous fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_000))
            .build()
            .expect("valid ambiguous paragraph");
        let style = Style::builder()
            .ambiguous_context(choice)
            .build()
            .expect("consistent ambiguity style");
        compose_ok!(&paragraph, &style).lines()[0].clusters()[1]
            .inline()
            .units()
    };
    assert_eq!(ambiguous(AmbiguousContext::LowestClass), 1_000);
    assert_eq!(ambiguous(AmbiguousContext::HighestClass), 1_250);

    let grouped = |choice| {
        let text = ShapedText::new(
            "1A末",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..1, jlreq_core::InlineExtent::from_units(500))
                    .with_frame(Frame::HalfEm),
                Cluster::new(1..2, jlreq_core::InlineExtent::from_units(500))
                    .with_size(Size::square(500).expect("positive Latin size"))
                    .with_frame(Frame::Proportional),
                Cluster::new(2..5, jlreq_core::InlineExtent::from_units(1_000)),
            ],
        )
        .expect("valid grouped-numeral fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_750))
            .breaks([Break::allowed(1)])
            .build()
            .expect("valid grouped-numeral paragraph");
        let style = Style::builder()
            .grouped_numeral_qualification(choice)
            .build()
            .expect("consistent grouped-numeral style");
        compose_ok!(&paragraph, &style).lines().len()
    };
    assert_eq!(grouped(GroupedNumeralQualification::ByWidth), 2);
    assert_eq!(grouped(GroupedNumeralQualification::ByRole), 1);
}

#[test]
fn table_one_spaces_japanese_and_western_text_by_the_referents_em() {
    fn positions(source: &str) -> (Vec<i32>, i32) {
        let clusters = text_support::characters(source).map(|(range, character)| {
            let cluster = Cluster::new(
                range,
                jlreq_core::InlineExtent::from_units(if character.is_ascii() {
                    400
                } else {
                    1_000
                }),
            );
            if character.is_ascii() {
                cluster
                    .with_frame(Frame::Proportional)
                    .with_size(Size::square(400).expect("positive Western size"))
            } else {
                cluster
            }
        });
        let text = ShapedText::new(
            source,
            Size::square(1_000).expect("positive Japanese size"),
            Frame::FullEm,
            clusters,
        )
        .expect("valid mixed-size text");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
            .build()
            .expect("valid mixed-size paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        let line = &layout.lines()[0];
        (
            line.clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect(),
            line.inline_extent().units(),
        )
    }

    assert_eq!(positions("日A"), (vec![0, 1_250], 1_650));
    assert_eq!(positions("A日"), (vec![0, 650], 1_650));
}

fn decimal_positions(
    source: &str,
    role: Option<(usize, ClusterRole)>,
    mode: WritingMode,
) -> Result<(Vec<i32>, i32), FixtureError> {
    let clusters = text_support::characters(source)
        .enumerate()
        .map(|(ordinal, (range, _))| {
            let cluster = Cluster::new(range, jlreq_core::InlineExtent::from_units(1_000));
            match role {
                Some((target, kind)) if target == ordinal => cluster.with_role(kind),
                Some(_) | None => cluster,
            }
        });
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
        .writing_mode(mode)
        .build()?;
    let layout = jlreq_core::compose(&paragraph, &Style::default())?;
    let line = layout
        .lines()
        .first()
        .ok_or(FixtureError::Missing("punctuation line"))?;
    Ok((
        line.clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect(),
        line.inline_extent().units(),
    ))
}

#[test]
fn contextual_decimal_punctuation_withdraws_its_ordinary_space() {
    assert_eq!(
        decimal_positions("一、二", None, WritingMode::VerticalRl).expect("valid comma fixture"),
        (vec![0, 1_000, 2_000], 3_000),
        "an ordinary ideographic comma retains its following half em"
    );
    assert_eq!(
        decimal_positions(
            "一、二",
            Some((1, ClusterRole::DigitGroupSeparator)),
            WritingMode::VerticalRl,
        )
        .expect("valid digit separator fixture"),
        (vec![0, 1_000, 1_500], 2_500),
        "a vertical digit-group separator is solid"
    );
    assert_eq!(
        decimal_positions("一・五", None, WritingMode::VerticalRl)
            .expect("valid middle dot fixture"),
        (vec![0, 1_250, 2_000], 3_000),
        "an ordinary middle dot retains both quarter em spaces"
    );
    assert_eq!(
        decimal_positions(
            "一・五",
            Some((1, ClusterRole::DecimalPoint)),
            WritingMode::VerticalRl,
        )
        .expect("valid vertical decimal fixture"),
        (vec![0, 1_000, 1_500], 2_500),
        "a vertical decimal point is solid"
    );
    assert_eq!(
        decimal_positions(
            "一・五",
            Some((1, ClusterRole::DecimalPoint)),
            WritingMode::HorizontalTb,
        )
        .expect("valid horizontal decimal fixture"),
        (vec![0, 1_250, 2_000], 3_000),
        "the main decimal exception remains vertical-only"
    );
    for role in [
        ClusterRole::GroupedNumeral,
        ClusterRole::UnitSymbol,
        ClusterRole::Formula,
    ] {
        assert_eq!(
            decimal_positions("A・B", Some((1, role)), WritingMode::HorizontalTb)
                .expect("valid role fixture"),
            (vec![0, 1_000, 1_500], 2_500),
            "the closing Note's construct roles are solid in the locale union"
        );
    }
}

#[test]
fn western_word_space_collapses_only_at_true_line_edges() {
    fn compose_ascii(
        source: &str,
        breaks: impl IntoIterator<Item = Break>,
        alignment: Alignment,
        line_extent: i32,
    ) -> jlreq_core::Layout {
        let clusters = text_support::characters(source).map(|(range, character)| {
            Cluster::new(
                range,
                jlreq_core::InlineExtent::from_units(if character == ' ' { 333 } else { 500 }),
            )
        });
        let text = ShapedText::new(
            source,
            Size::square(1_000).expect("positive word-space size"),
            Frame::Proportional,
            clusters,
        )
        .expect("valid word-space text");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(line_extent))
            .breaks(breaks)
            .alignment(alignment)
            .build()
            .expect("valid word-space paragraph");
        compose_ok!(&paragraph, &Style::default())
    }

    let edged = compose_ascii(" AB ", [], Alignment::Start, 2_000);
    assert_eq!(
        edged.lines()[0]
            .clusters()
            .iter()
            .map(|cluster| (cluster.inline().units(), cluster.advance().units()))
            .collect::<Vec<_>>(),
        vec![(0, 0), (0, 500), (500, 500), (1_000, 0)]
    );
    assert_eq!(edged.lines()[0].inline_extent().units(), 1_000);

    let interior = compose_ascii("A B", [], Alignment::Start, 2_000);
    assert_eq!(
        interior.lines()[0]
            .clusters()
            .iter()
            .map(|cluster| (cluster.inline().units(), cluster.advance().units()))
            .collect::<Vec<_>>(),
        vec![(0, 500), (500, 333), (833, 500)],
        "the caller-supplied width is restored away from an edge"
    );

    let moved_to_edge = compose_ascii("A B", [Break::mandatory(2)], Alignment::Start, 2_000);
    assert_eq!(moved_to_edge.lines()[0].inline_extent().units(), 500);
    assert_eq!(moved_to_edge.lines()[0].clusters()[1].advance().units(), 0);
    assert_eq!(moved_to_edge.lines()[1].clusters()[0].inline().units(), 0);

    let justified = compose_ascii(" A B", [Break::mandatory(3)], Alignment::Justify, 2_000);
    assert_eq!(justified.lines()[0].inline_extent().units(), 500);
    assert_eq!(
        justified.lines()[0]
            .clusters()
            .iter()
            .map(|cluster| (cluster.inline().units(), cluster.advance().units()))
            .collect::<Vec<_>>(),
        vec![(0, 0), (0, 500), (500, 0)],
        "line adjustment does not reopen either suppressed edge space"
    );
}

fn warichu_note_text(source: &str) -> Result<ShapedText, jlreq_core::InputError> {
    let main_size = Size::square(1_000)?;
    let note_size = Size::square(500)?;
    let clusters = text_support::characters(source).map(|(range, character)| {
        let outside = range.start == 0 || range.end == source.len();
        let is_bracket = matches!(character, '(' | ')');
        let cluster = Cluster::new(
            range,
            jlreq_core::InlineExtent::from_units(if is_bracket { 1_000 } else { 500 }),
        )
        .with_size(if is_bracket { main_size } else { note_size });
        if is_bracket && outside {
            cluster.with_role(ClusterRole::WarichuBracket)
        } else {
            cluster
        }
    });
    ShapedText::new(source, main_size, Frame::FullEm, clusters)
}

#[test]
fn nested_warichu_preserves_the_advance_of_every_member() {
    for mode in WritingMode::ALL {
        for inner in [0..3, 1..3, 2..4, 0..4] {
            let outer = Construct::warichu(0..4);
            let nested = Construct::warichu(inner);
            for notes in [[nested.clone(), outer.clone()], [outer, nested]] {
                let paragraph = Paragraph::builder(
                    warichu_note_text("abcd").expect("measured note"),
                    jlreq_core::InlineExtent::from_units(1_000),
                )
                .constructs(notes)
                .writing_mode(mode)
                .build()
                .expect("nested notes");
                let layout = compose_ok!(&paragraph, &Style::default());
                let line = &layout.lines()[0];
                assert_eq!(line.inline_extent().units(), 1_000);
                let positions = line
                    .clusters()
                    .iter()
                    .map(|p| (p.inline().units(), p.advance().units()))
                    .collect::<Vec<_>>();
                assert_eq!(positions, [(0, 500), (500, 500), (0, 500), (500, 500)]);
            }
        }
    }
}

#[test]
fn warichu_builds_two_balanced_sublines() {
    for mode in WritingMode::ALL {
        let paragraph = Paragraph::builder(
            warichu_note_text("(abcd)").expect("valid balanced warichu text"),
            jlreq_core::InlineExtent::from_units(3_000),
        )
        .breaks([Break::allowed(2), Break::allowed(3), Break::allowed(4)])
        .constructs([Construct::warichu(0..6)])
        .writing_mode(mode)
        .build()
        .expect("valid balanced warichu paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines().len(), 1);
        let line = &layout.lines()[0];
        assert_eq!(line.inline_extent().units(), 3_000);
        assert_eq!(line.block_extent().units(), 1_000);
        assert_eq!(
            line.clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            vec![0, 1_000, 1_500, 1_000, 1_500, 2_000]
        );
        assert_eq!(
            line.clusters()
                .iter()
                .map(|placement| placement.block().units())
                .collect::<Vec<_>>(),
            if mode == WritingMode::HorizontalTb {
                vec![0, 0, 0, 500, 500, 0]
            } else {
                vec![0, 0, 0, -500, -500, 0]
            }
        );
    }

    {
        let source = " A B ";
        let clusters = text_support::characters(source).map(|(range, character)| {
            Cluster::new(
                range,
                jlreq_core::InlineExtent::from_units(if character == ' ' { 167 } else { 250 }),
            )
            .with_size(Size::square(500).expect("positive small-note size"))
        });
        let text = ShapedText::new(
            source,
            Size::square(1_000).expect("positive main-text size"),
            Frame::Proportional,
            clusters,
        )
        .expect("valid word-space warichu text");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_000))
            .breaks([Break::allowed(3)])
            .constructs([Construct::warichu(0..5)])
            .build()
            .expect("word-space breaks are valid inside warichu");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines().len(), 1);
        assert_eq!(layout.lines()[0].inline_extent().units(), 250);
        assert_eq!(
            layout.lines()[0]
                .clusters()
                .iter()
                .map(|cluster| (
                    cluster.inline().units(),
                    cluster.block().units(),
                    cluster.advance().units()
                ))
                .collect::<Vec<_>>(),
            vec![
                (0, 0, 0),
                (0, 0, 250),
                (250, 0, 0),
                (0, 500, 250),
                (250, 500, 0)
            ]
        );
    }
}

#[test]
fn warichu_can_straddle_main_lines() {
    {
        let paragraph = Paragraph::builder(
            warichu_note_text("(abcdefgh)").expect("valid straddling warichu text"),
            jlreq_core::InlineExtent::from_units(3_000),
        )
        .breaks((2..9).map(Break::allowed))
        .constructs([Construct::warichu(0..10)])
        .build()
        .expect("valid straddling warichu paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines().len(), 2);
        assert_eq!(layout.lines()[0].range(), 0..5);
        assert_eq!(layout.lines()[1].range(), 5..10);
        assert_eq!(
            layout
                .lines()
                .iter()
                .flat_map(jlreq_core::Line::clusters)
                .map(jlreq_core::ClusterPlacement::range)
                .collect::<Vec<_>>(),
            (0..10).map(|start| start..start + 1).collect::<Vec<_>>()
        );
    }
}

/// §3.8.3's ladder stops where the line stops: at the block a warichu makes.
///
/// `※〈〉あ※`, a three-member half-em note between two full-em characters.
/// §3.4.2's balance divides the note two and one, so `〈〉` share the first subline and `あ` has the second, and Table 1 states exactly two nonzero amounts on the line — both 250 units, half of the note's own half em.
/// One of them, `cl-19`→`cl-01`, stands before the block and is on the line.
/// The other, `cl-02`→`cl-15`, falls on the *seam* where the note's two sublines meet: the character that ends a subline reports its body alone, so nothing of that amount was ever placed.
///
/// The line's natural width is 3,250.
/// At a 3,000 measure §3.8.3 has 250 units to give back and exactly one boundary to give them back at.
/// Offering it the seam as well — the two are the same `1/2-0 stage 5` cell of Table 3 — halves what the line recovers and leaves it overfull by the other half, which is the defect issue #26 records and `docs/decisions/stacked-structure-geometry.md` settles.
#[test]
fn the_reduction_ladder_does_not_reach_the_seam_between_a_warichu_s_sublines() {
    fn note() -> ShapedText {
        let clusters =
            text_support::characters("※〈〉あ※")
                .enumerate()
                .map(|(ordinal, (range, _))| {
                    let inside = (1..=3).contains(&ordinal);
                    let advance = if inside { 500 } else { 1_000 };
                    let cluster =
                        Cluster::new(range, jlreq_core::InlineExtent::from_units(advance));
                    if inside {
                        cluster.with_size(Size::square(500).expect("positive note size"))
                    } else {
                        cluster
                    }
                });
        ShapedText::new(
            "※〈〉あ※",
            Size::square(1_000).expect("positive main-text size"),
            Frame::FullEm,
            clusters,
        )
        .expect("valid seam fixture")
    }

    fn compose_at(measure: i32) -> jlreq_core::Layout {
        let paragraph = Paragraph::builder(note(), jlreq_core::InlineExtent::from_units(measure))
            .constructs([Construct::warichu(3..12)])
            .build()
            .expect("valid seam paragraph");
        compose_ok!(&paragraph, &Style::default())
    }

    let natural = compose_at(16_000);
    assert_eq!(natural.lines()[0].inline_extent().units(), 2_750);
    assert_eq!(
        natural.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        vec![0, 1_250, 1_500, 1_250, 1_750],
        "the seam's own amount stands nowhere on the line even where nothing adjusts"
    );

    let reduced = compose_at(3_000);
    assert_eq!(reduced.lines().len(), 1);
    let line = &reduced.lines()[0];
    assert_eq!(
        line.inline_extent().units(),
        2_750,
        "the whole 250 units come off the one boundary the line was composed from"
    );
    assert_eq!(line.block_extent().units(), 1_000);
    assert_eq!(
        line.clusters()
            .iter()
            .map(|cluster| (
                cluster.inline().units(),
                cluster.block().units(),
                cluster.advance().units()
            ))
            .collect::<Vec<_>>(),
        vec![
            (0, 0, 1_250),
            (1_250, 0, 250),
            (1_500, 0, 250),
            (1_250, 500, 500),
            (1_750, 0, 1_000)
        ]
    );
    assert!(
        reduced.diagnostics().is_empty(),
        "a line that gave back everything it needed is not overfull"
    );

    let halfway = compose_at(3_125);
    assert_eq!(halfway.lines()[0].inline_extent().units(), 2_750);
    assert_eq!(halfway.diagnostics(), []);
}

#[test]
fn furiwake_aligns_declared_sublines_and_never_becomes_an_outer_break() {
    for mode in WritingMode::ALL {
        let text = shaped("甲乙丙", Frame::FullEm, 1_000).expect("valid furiwake fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
            .breaks([Break::mandatory(3)])
            .constructs([Construct::furiwake(
                0..9,
                2,
                jlreq_core::BlockExtent::from_units(200),
            )])
            .writing_mode(mode)
            .build()
            .expect("one declared split builds two furiwake lines");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines().len(), 1);
        let line = &layout.lines()[0];
        assert_eq!(line.inline_extent().units(), 2_000);
        assert_eq!(line.block_extent().units(), 2_200);
        assert_eq!(
            line.clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            vec![0, 0, 1_000]
        );
        assert_eq!(
            line.clusters()
                .iter()
                .map(|placement| placement.block().units())
                .collect::<Vec<_>>(),
            if mode == WritingMode::HorizontalTb {
                vec![0, 1_200, 1_200]
            } else {
                vec![0, -1_200, -1_200]
            }
        );
    }

    let text = shaped("甲乙丙", Frame::FullEm, 1_000).expect("valid split-count fixture");
    let error = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
        .constructs([Construct::furiwake(
            0..9,
            2,
            jlreq_core::BlockExtent::zero(),
        )])
        .build()
        .expect_err("two furiwake lines require one declared split");
    assert_eq!(error.code(), InputErrorCode::FuriwakeSplitCount);
}

#[test]
fn formula_spacing_width_and_breaks_follow_math_token_context() {
    {
        let source = "文x=y文";
        let clusters = [
            Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(3..4, jlreq_core::InlineExtent::from_units(500))
                .with_frame(Frame::Proportional)
                .with_role(ClusterRole::Formula),
            Cluster::new(4..5, jlreq_core::InlineExtent::from_units(400))
                .with_role(ClusterRole::Formula),
            Cluster::new(5..6, jlreq_core::InlineExtent::from_units(500))
                .with_frame(Frame::Proportional)
                .with_role(ClusterRole::Formula),
            Cluster::new(6..9, jlreq_core::InlineExtent::from_units(1_000)),
        ];
        let text = ShapedText::new(
            source,
            Size::square(1_000).expect("positive formula size"),
            Frame::FullEm,
            clusters,
        )
        .expect("valid inline formula");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
            .constructs([Construct::formula(3..6)])
            .build()
            .expect("valid inline formula paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(
            layout.lines()[0]
                .clusters()
                .iter()
                .map(|cluster| (cluster.inline().units(), cluster.advance().units()))
                .collect::<Vec<_>>(),
            vec![
                (0, 1_250),
                (1_250, 500),
                (1_750, 1_000),
                (2_750, 750),
                (3_500, 1_000)
            ]
        );
        assert_eq!(layout.lines()[0].inline_extent().units(), 4_500);
    }
}

#[test]
fn display_formula_equality_has_spacing_and_operators_stay_solid() {
    {
        let text = shaped("a=b+c", Frame::Proportional, 500).expect("valid display formula");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
            .constructs([Construct::formula(0..5)])
            .build()
            .expect("valid display formula paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(
            layout.lines()[0]
                .clusters()
                .iter()
                .map(|placement| placement.advance().units())
                .collect::<Vec<_>>(),
            vec![750, 1_250, 500, 1_000, 500],
            "display equations have quarter-em equality spacing and solid operators"
        );
    }
}

#[test]
fn formula_accepts_breaks_on_either_side_of_equality() {
    {
        let text = shaped("a=b", Frame::Proportional, 500).expect("valid formula break fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_000))
            .breaks([Break::mandatory(1), Break::allowed(2)])
            .constructs([Construct::formula(0..3)])
            .build()
            .expect("either side of an equality token is a valid caller-declared break");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines().len(), 2);
        assert_eq!(layout.lines()[0].inline_extent().units(), 500);
        assert_eq!(layout.lines()[1].inline_extent().units(), 1_750);
    }
}

#[test]
fn formula_prefers_an_equality_break_to_an_operator_break() {
    {
        let text =
            shaped("ab=cd+ef", Frame::Proportional, 500).expect("valid formula priority fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_500))
            .breaks([Break::allowed(2), Break::allowed(5)])
            .constructs([Construct::formula(0..8)])
            .build()
            .expect("valid independent formula alternatives");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(
            layout
                .lines()
                .iter()
                .map(jlreq_core::Line::range)
                .collect::<Vec<_>>(),
            vec![0..2, 2..8],
            "a feasible break before an equality symbol precedes one before an operator"
        );
    }
}

#[test]
fn formula_rejects_breaks_inside_letter_runs() {
    {
        let text = shaped("abc", Frame::Proportional, 500).expect("valid solid formula fixture");
        let error = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_000))
            .breaks([Break::allowed(1)])
            .constructs([Construct::formula(0..3)])
            .build()
            .expect_err("formula letters remain indivisible away from a math token");
        assert_eq!(error.code(), InputErrorCode::BreakInsideConstruct);
    }
}

#[test]
fn emphasis_dots_are_half_sized_centered_and_reserve_their_side() {
    let source = "日本";
    let text = ShapedText::new(
        source,
        Size::square(1_000).expect("positive base size"),
        Frame::FullEm,
        [
            Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(3..6, jlreq_core::InlineExtent::from_units(600))
                .with_size(Size::square(600).expect("positive mixed size")),
        ],
    )
    .expect("valid emphasis fixture");

    for (mode, expected_blocks) in [
        (WritingMode::HorizontalTb, [0, 200]),
        (WritingMode::VerticalRl, [0, -200]),
    ] {
        let paragraph =
            Paragraph::builder(text.clone(), jlreq_core::InlineExtent::from_units(2_000))
                .constructs([Construct::emphasis_dots(0..6, '•')])
                .writing_mode(mode)
                .build()
                .expect("valid emphasis paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        let line = &layout.lines()[0];
        assert_eq!(line.block_extent().units(), 1_500);
        assert_eq!(line.attachments().len(), 2);

        let placements: Vec<_> = line
            .attachments()
            .iter()
            .map(|attachment| {
                (
                    attachment.inline().units(),
                    attachment.block().units(),
                    attachment.advance().units(),
                    attachment.size().inline().units(),
                    attachment.size().block().units(),
                    attachment.symbol(),
                )
            })
            .collect();
        assert_eq!(
            placements,
            [
                (250, expected_blocks[0], 0, 500, 500, Some('•')),
                (1_150, expected_blocks[1], 0, 300, 300, Some('•')),
            ]
        );
    }

    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_000))
        .constructs([
            Construct::emphasis_dots(0..3, '•'),
            Construct::emphasis_dots(3..6, '•'),
        ])
        .build()
        .expect("two disjoint emphasis runs are valid");
    let layout = compose_ok!(&paragraph, &Style::default());
    assert_eq!(layout.lines()[0].attachments().len(), 2);
    assert_eq!(
        layout.lines()[0].block_extent().units(),
        1_500,
        "disjoint emphasis runs share one side rather than stacking"
    );
}

#[test]
fn ruby_is_on_block_start_and_reserves_the_largest_annotation_size() {
    const EXPECTED_BODY_BLOCK_OFFSET: i32 = 700;
    let annotation = ShapedText::new(
        "にほ",
        Size::square(500).expect("positive ruby size"),
        Frame::FullEm,
        [
            Cluster::new(0..3, jlreq_core::InlineExtent::from_units(500)),
            Cluster::new(3..6, jlreq_core::InlineExtent::from_units(500))
                .with_size(Size::square(700).expect("positive mixed ruby size")),
        ],
    )
    .expect("valid mixed-size ruby annotation");
    let ruby = Ruby::new(
        RubyKind::Group,
        0..6,
        annotation,
        [RubyRun::new(0..6, 0..6)],
    )
    .expect("valid group ruby");

    for (mode, expected_blocks) in [
        (WritingMode::HorizontalTb, [200, 0]),
        (WritingMode::VerticalRl, [-200, 0]),
    ] {
        let paragraph = Paragraph::builder(
            shaped("日本", Frame::FullEm, 1_000).expect("valid ruby base"),
            jlreq_core::InlineExtent::from_units(2_000),
        )
        .constructs([Construct::ruby(ruby.clone())])
        .writing_mode(mode)
        .build()
        .expect("valid ruby paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        let line = &layout.lines()[0];
        assert_eq!(line.block_extent().units(), 1_700);
        assert_eq!(line.attachments().len(), 2);
        assert_eq!(line.attachments()[0].inline().units(), 250);
        assert_eq!(line.attachments()[0].block().units(), expected_blocks[0]);
        assert_eq!(line.attachments()[1].inline().units(), 1_250);
        assert_eq!(line.attachments()[1].block().units(), expected_blocks[1]);

        let body = line.clusters().first().expect("one base cluster");
        let expected_body = match mode {
            WritingMode::HorizontalTb => EXPECTED_BODY_BLOCK_OFFSET,
            WritingMode::VerticalRl => -EXPECTED_BODY_BLOCK_OFFSET,
        };
        assert_eq!(body.block().units(), expected_body);
        let report = jlreq_core::verify::inspect(&layout, &paragraph);
        assert!(report.is_sound(), "{mode:?}: {report}");
    }
}

#[test]
fn group_ruby_distribution_changes_leading_and_interior_shares() {
    let annotation = shaped("にほん", Frame::FullEm, 300).expect("valid group reading");
    let ruby = Ruby::new(
        RubyKind::Group,
        0..9,
        annotation,
        [RubyRun::new(0..9, 0..9)],
    )
    .expect("valid group ruby");
    let compose_with = |distribution| {
        let paragraph = Paragraph::builder(
            shaped("日本語", Frame::FullEm, 400).expect("valid group base"),
            jlreq_core::InlineExtent::from_units(1_200),
        )
        .constructs([Construct::ruby(ruby.clone())])
        .build()
        .expect("valid group-ruby paragraph");
        let style = Style::builder()
            .group_ruby_distribution(distribution)
            .build()
            .expect("consistent group-ruby style");
        compose_ok!(&paragraph, &style).lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        compose_with(GroupRubyDistribution::Jis),
        [50, 450, 850],
        "JIS divides surplus with 1:2:2:1 edge/interior weights"
    );
    assert_eq!(
        compose_with(GroupRubyDistribution::Flush),
        [0, 450, 900],
        "flush aligns both run ends and divides only the interior gaps"
    );
}

#[test]
fn single_character_group_ruby_flush_stays_at_the_base_start() {
    let annotation = shaped("に", Frame::FullEm, 300).expect("valid one-character reading");
    let ruby = Ruby::new(
        RubyKind::Group,
        0..6,
        annotation,
        [RubyRun::new(0..6, 0..3)],
    )
    .expect("valid one-character group ruby");
    let compose_with = |distribution| {
        let paragraph = Paragraph::builder(
            shaped("日本", Frame::FullEm, 1_000).expect("valid group base"),
            jlreq_core::InlineExtent::from_units(2_000),
        )
        .constructs([Construct::ruby(ruby.clone())])
        .alignment(Alignment::Start)
        .build()
        .expect("valid group-ruby paragraph");
        let style = Style::builder()
            .group_ruby_distribution(distribution)
            .build()
            .expect("consistent group-ruby style");
        compose_ok!(&paragraph, &style).lines()[0].attachments()[0]
            .inline()
            .units()
    };

    assert_eq!(compose_with(GroupRubyDistribution::Jis), 850);
    assert_eq!(compose_with(GroupRubyDistribution::Flush), 0);
}

#[test]
fn group_ruby_longer_than_base_distributes_the_base_by_the_selected_method() {
    let compose_with = |distribution| {
        let annotation = shaped("にほんごかな", Frame::FullEm, 500).expect("valid long reading");
        let annotation_end = annotation.source().len();
        let ruby = Ruby::new(
            RubyKind::Group,
            0..6,
            annotation,
            [RubyRun::new(0..6, 0..annotation_end)],
        )
        .expect("valid long group ruby");
        let paragraph = Paragraph::builder(
            shaped("日本", Frame::FullEm, 1_000).expect("valid group-ruby base"),
            jlreq_core::InlineExtent::from_units(3_000),
        )
        .constructs([Construct::ruby(ruby)])
        .alignment(Alignment::Start)
        .build()
        .expect("valid long group-ruby paragraph");
        let style = Style::builder()
            .group_ruby_distribution(distribution)
            .build()
            .expect("valid group-ruby style");
        compose_ok!(&paragraph, &style)
    };

    let jis = compose_with(GroupRubyDistribution::Jis);
    assert_eq!(
        jis.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [250, 1_750],
        "JIS distributes the surplus at a 1:2:1 leading/interior/trailing ratio"
    );
    assert_eq!(
        jis.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [0, 500, 1_000, 1_500, 2_000, 2_500]
    );

    let flush = compose_with(GroupRubyDistribution::Flush);
    assert_eq!(
        flush.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 2_000],
        "flush aligns both ends and puts the whole surplus between base characters"
    );
    assert_eq!(
        flush.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [0, 500, 1_000, 1_500, 2_000, 2_500]
    );
}

fn ruby_kind_fixtures() -> Result<[Ruby; 3], jlreq_core::InputError> {
    let annotation = shaped("にほん", Frame::FullEm, 500)?;
    let runs = [RubyRun::new(0..3, 0..3), RubyRun::new(3..6, 3..9)];
    let mono = Ruby::new(RubyKind::Mono, 0..6, annotation.clone(), runs.clone())?;
    let jukugo = Ruby::new(RubyKind::Jukugo, 0..6, annotation.clone(), runs)?;
    let group = Ruby::new(
        RubyKind::Group,
        0..6,
        annotation,
        [RubyRun::new(0..6, 0..9)],
    )?;
    Ok([mono, jukugo, group])
}

#[test]
fn jidori_trace_preserves_a_group_ruby_base() {
    for mode in WritingMode::ALL {
        let [_, _, group] = ruby_kind_fixtures().expect("valid group ruby");
        let text = shaped("日本", Frame::FullEm, 1_000).expect("two full cells");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(6_000))
            .constructs([Construct::ruby(group), Construct::jidori(0..6, 3)])
            .writing_mode(mode)
            .alignment(Alignment::Start)
            .build()
            .expect("a group ruby on a single run");
        assert_eq!(
            jidori_facts(&paragraph),
            [Fact::Jidori {
                construct: 1,
                cells: 3,
                natural: 2_000,
                target: 3_000,
                surplus: 1_000,
                sites: 0,
            }]
        );
    }
}

#[test]
fn ruby_kinds_preserve_base_associations_and_break_semantics() {
    let [mono, jukugo, group] = ruby_kind_fixtures().expect("valid ruby kind fixtures");
    let compose_kind = |ruby| {
        let paragraph = Paragraph::builder(
            shaped("日本", Frame::FullEm, 1_000).expect("valid ruby base"),
            jlreq_core::InlineExtent::from_units(2_000),
        )
        .constructs([Construct::ruby(ruby)])
        .build()
        .expect("valid ruby paragraph");
        compose_ok!(&paragraph, &Style::default())
    };

    let mono_layout = compose_kind(mono.clone());
    let mono_inline: Vec<_> = mono_layout.lines()[0]
        .attachments()
        .iter()
        .map(|attachment| attachment.inline().units())
        .collect();
    assert_eq!(mono_inline, [250, 1_000, 1_500]);

    let jukugo_layout = compose_kind(jukugo.clone());
    let jukugo_inline: Vec<_> = jukugo_layout.lines()[0]
        .attachments()
        .iter()
        .map(|attachment| attachment.inline().units())
        .collect();
    assert_eq!(jukugo_inline, mono_inline);

    let group_layout = compose_kind(group.clone());
    let group_inline: Vec<_> = group_layout.lines()[0]
        .attachments()
        .iter()
        .map(|attachment| attachment.inline().units())
        .collect();
    assert_eq!(group_inline, [84, 751, 1_417]);

    for (ruby, expected_second_base) in [
        (mono.clone(), 2_000),
        (jukugo.clone(), 1_000),
        (group.clone(), 1_000),
    ] {
        let paragraph = Paragraph::builder(
            shaped("日本語", Frame::FullEm, 1_000).expect("valid adjusted ruby base"),
            jlreq_core::InlineExtent::from_units(3_000),
        )
        .breaks([Break::mandatory(6)])
        .constructs([Construct::ruby(ruby)])
        .alignment(Alignment::Justify)
        .build()
        .expect("valid adjusted ruby paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(
            layout.lines()[0].clusters()[1].inline().units(),
            expected_second_base,
            "only mono ruby exposes its internal base boundary to line adjustment"
        );
    }

    for ruby in [mono, jukugo] {
        let paragraph = Paragraph::builder(
            shaped("日本", Frame::FullEm, 1_000).expect("valid split ruby base"),
            jlreq_core::InlineExtent::from_units(1_000),
        )
        .breaks([Break::mandatory(3)])
        .constructs([Construct::ruby(ruby)])
        .build()
        .expect("mono and jukugo may split at a declared run boundary");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines().len(), 2);
        assert_eq!(layout.lines()[0].attachments().len(), 1);
        assert_eq!(layout.lines()[0].attachments()[0].range(), 0..3);
        assert_eq!(layout.lines()[1].attachments().len(), 2);
        assert_eq!(layout.lines()[1].attachments()[0].range(), 3..6);
        assert_eq!(layout.lines()[1].attachments()[1].range(), 6..9);
    }

    let error = Paragraph::builder(
        shaped("日本", Frame::FullEm, 1_000).expect("valid group ruby base"),
        jlreq_core::InlineExtent::from_units(1_000),
    )
    .breaks([Break::allowed(3)])
    .constructs([Construct::ruby(group)])
    .build()
    .expect_err("group ruby is indivisible");
    assert_eq!(error.code(), InputErrorCode::BreakInsideConstruct);
}

fn jukugo_fixture(
    base: core::ops::Range<usize>,
    reading: &str,
    runs: impl IntoIterator<Item = RubyRun>,
) -> Result<Construct, jlreq_core::InputError> {
    let annotation = shaped(reading, Frame::FullEm, 500)?;
    Ok(Construct::ruby(Ruby::new(
        RubyKind::Jukugo,
        base,
        annotation,
        runs,
    )?))
}

fn phonetic_base(
    source: &str,
    extent: i32,
    end: usize,
) -> Result<jlreq_core::ParagraphBuilder, jlreq_core::InputError> {
    Ok(Paragraph::builder(
        shaped(source, Frame::FullEm, 1_000)?,
        jlreq_core::InlineExtent::from_units(extent),
    )
    .breaks([Break::mandatory(end)])
    .alignment(Alignment::Start)
    .writing_mode(WritingMode::HorizontalTb))
}

fn compose_phonetic(
    builder: Result<jlreq_core::ParagraphBuilder, jlreq_core::InputError>,
    construct: Result<Construct, jlreq_core::InputError>,
) -> Result<jlreq_core::Layout, FixtureError> {
    let phonetic = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .ruby_alignment(RubyAlignment::Katatsuki)
        .build()?;
    let paragraph = builder?.constructs([construct?]).build()?;
    Ok(jlreq_core::compose(&paragraph, &phonetic)?)
}

#[test]
fn phonetic_jukugo_follows_runs_before_expanding_eligible_base_gaps() {
    let forward = compose_phonetic(
        phonetic_base("前日本あ末", 4_000, 12),
        jukugo_fixture(
            3..9,
            "にほんかな",
            [RubyRun::new(3..6, 0..9), RubyRun::new(6..9, 9..15)],
        ),
    )
    .expect("valid forward phonetic fixture");
    assert_eq!(
        forward.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_000, 2_000, 3_000],
        "F.2 prefers overhanging the following base and then the following kana"
    );
    assert_eq!(
        forward.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [1_000, 1_500, 2_000, 2_500, 3_000]
    );

    let backward = compose_phonetic(
        phonetic_base("あ日本後末", 4_000, 12),
        jukugo_fixture(
            3..9,
            "にほんかな",
            [RubyRun::new(3..6, 0..9), RubyRun::new(6..9, 9..15)],
        ),
    )
    .expect("valid backward phonetic fixture");
    assert_eq!(
        backward.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_000, 2_000, 3_000],
        "F.2 falls back to the preceding permitted character when the following one forbids overhang"
    );
    assert_eq!(
        backward.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [500, 1_000, 1_500, 2_000, 2_500]
    );
}

#[test]
fn phonetic_jukugo_expands_only_eligible_base_gaps() {
    for mode in WritingMode::ALL {
        let expanded = compose_phonetic(
            phonetic_base("前日本後末", 4_500, 12).map(|builder| builder.writing_mode(mode)),
            jukugo_fixture(
                3..9,
                "にほんかな",
                [RubyRun::new(3..6, 0..9), RubyRun::new(6..9, 9..15)],
            ),
        )
        .expect("valid expanding phonetic fixture");
        assert_eq!(
            expanded.lines()[0]
                .clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            [0, 1_250, 2_500, 3_500],
            "F.3 splits the remaining ruby-character width around the run with three ruby characters"
        );
        assert_eq!(
            expanded.lines()[0]
                .attachments()
                .iter()
                .map(|attachment| attachment.inline().units())
                .collect::<Vec<_>>(),
            [1_000, 1_500, 2_000, 2_500, 3_000]
        );
        assert_eq!(expanded.lines()[0].inline_extent().units(), 4_500);
    }

    let four_ruby = compose_phonetic(
        phonetic_base("前居候後末", 4_500, 12),
        jukugo_fixture(
            3..9,
            "いそうろう",
            [RubyRun::new(3..6, 0..3), RubyRun::new(6..9, 3..15)],
        ),
    )
    .expect("valid four-character phonetic fixture");
    assert_eq!(
        four_ruby.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_000, 2_250, 3_500],
        "F.4's four-ruby example assigns one ruby-character width around only the eligible base"
    );
    assert_eq!(
        four_ruby.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [1_000, 1_500, 2_000, 2_500, 3_000]
    );
}

#[test]
fn phonetic_jukugo_keeps_line_edges_flush() {
    let line_head = compose_phonetic(
        phonetic_base("日本後末", 3_500, 9),
        jukugo_fixture(
            0..6,
            "にほんかな",
            [RubyRun::new(0..3, 0..9), RubyRun::new(3..6, 9..15)],
        ),
    )
    .expect("valid line-head phonetic fixture");
    assert_eq!(
        line_head.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_500, 2_500],
        "F.3 keeps both starts flush at line head and puts the whole assigned space after the first base"
    );
    assert_eq!(
        line_head.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [0, 500, 1_000, 1_500, 2_000]
    );

    let line_end = compose_phonetic(
        phonetic_base("前居候末", 3_500, 9),
        jukugo_fixture(
            3..9,
            "いそうろう",
            [RubyRun::new(3..6, 0..3), RubyRun::new(6..9, 3..15)],
        ),
    )
    .expect("valid line-end phonetic fixture");
    assert_eq!(
        line_end.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_000, 2_500],
        "F.3 keeps both ends flush at line end and puts the whole assigned space before the final base"
    );
    assert_eq!(
        line_end.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [1_000, 1_500, 2_000, 2_500, 3_000]
    );
}

#[test]
fn phonetic_jukugo_apportions_expansion_by_reading_length() {
    let proportional = compose_phonetic(
        phonetic_base("前日本語後末", 6_500, 15),
        jukugo_fixture(
            3..12,
            "にほんごくみはんじ",
            [
                RubyRun::new(3..6, 0..9),
                RubyRun::new(6..9, 9..21),
                RubyRun::new(9..12, 21..27),
            ],
        ),
    )
    .expect("valid proportional phonetic fixture");
    assert_eq!(
        proportional.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_322, 3_072, 4_500, 5_500],
        "F.3 apportions the total expansion in the 3:4 solid-reading-length ratio and sends the integer remainder leading"
    );
    assert_eq!(
        proportional.lines()[0]
            .attachments()
            .iter()
            .map(|attachment| attachment.inline().units())
            .collect::<Vec<_>>(),
        [
            1_000, 1_500, 2_000, 2_500, 3_000, 3_500, 4_000, 4_500, 5_000
        ]
    );
}

fn long_group_ruby(
    base: core::ops::Range<usize>,
    reading: &str,
) -> Result<Ruby, jlreq_core::InputError> {
    let annotation = shaped(reading, Frame::FullEm, 500)?;
    let annotation_end = annotation.source().len();
    Ruby::new(
        RubyKind::Group,
        base.clone(),
        annotation,
        [RubyRun::new(base, 0..annotation_end)],
    )
}

#[test]
fn long_group_ruby_distributes_the_base_in_jis_proportion() {
    {
        let paragraph = Paragraph::builder(
            shaped("前日本後末", Frame::FullEm, 1_000).expect("valid long-ruby base"),
            jlreq_core::InlineExtent::from_units(5_000),
        )
        .constructs([Construct::ruby(
            long_group_ruby(3..9, "にほんごかな").expect("valid long group ruby"),
        )])
        .breaks([Break::mandatory(12)])
        .alignment(Alignment::Start)
        .build()
        .expect("valid long-ruby paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(
            layout.lines()[0]
                .clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            [0, 1_250, 2_750, 4_000],
            "a long group ruby distributes the base at the JIS 1:2:1 ratio"
        );
        assert_eq!(layout.lines()[0].inline_extent().units(), 5_000);
        assert_eq!(
            layout.lines()[0]
                .attachments()
                .iter()
                .map(|attachment| attachment.inline().units())
                .collect::<Vec<_>>(),
            [1_000, 1_500, 2_000, 2_500, 3_000, 3_500]
        );
    }
}

fn compose_ruby_preceding(
    preceding: char,
    style: &Style,
) -> Result<jlreq_core::Layout, FixtureError> {
    let source = format!("{preceding}日後末");
    let paragraph = Paragraph::builder(
        shaped(&source, Frame::FullEm, 1_000)?,
        jlreq_core::InlineExtent::from_units(3_500),
    )
    .constructs([Construct::ruby(long_group_ruby(3..6, "にほん")?)])
    .breaks([Break::mandatory(9)])
    .alignment(Alignment::Start)
    .build()?;
    Ok(jlreq_core::compose(&paragraph, style)?)
}

#[test]
fn long_ruby_respects_neighbor_overhang_budgets() {
    let ideograph =
        compose_ruby_preceding('前', &Style::default()).expect("valid ideograph neighbor");
    let opening = compose_ruby_preceding('「', &Style::default()).expect("valid bracket neighbor");
    let ideographic_space =
        compose_ruby_preceding('　', &Style::default()).expect("valid space neighbor");
    assert_eq!(ideograph.lines()[0].clusters()[1].inline().units(), 1_250);
    assert_eq!(
        ideograph.lines()[0].attachments()[0].inline().units(),
        1_000
    );

    assert_eq!(opening.lines()[0].clusters()[1].inline().units(), 500);
    assert_eq!(opening.lines()[0].attachments()[0].inline().units(), 250);
    assert_eq!(opening.lines()[0].clusters()[2].inline().units(), 1_750);
    assert_eq!(
        ideographic_space.lines()[0].clusters()[1].inline().units(),
        1_000
    );
    assert_eq!(
        ideographic_space.lines()[0].attachments()[0]
            .inline()
            .units(),
        750
    );
    assert_eq!(
        ideographic_space.lines()[0].clusters()[2].inline().units(),
        2_250
    );
}

#[test]
fn ruby_neighbor_policy_selects_eligible_overhangs() {
    let jis_katakana = compose_ruby_preceding('ア', &Style::jis_reading_2020())
        .expect("valid JIS katakana neighbor");
    let preferred_katakana =
        compose_ruby_preceding('ア', &Style::default()).expect("valid preferred katakana neighbor");
    let any_ideograph = compose_ruby_preceding(
        '前',
        &Style::builder()
            .ruby_overhang_kana(RubyOverhangKana::Any)
            .build()
            .expect("valid any-neighbor ruby style"),
    )
    .expect("valid any-ideograph neighbor");
    let any_fullwidth_latin = compose_ruby_preceding(
        'Ａ',
        &Style::builder()
            .ruby_overhang_kana(RubyOverhangKana::Any)
            .build()
            .expect("valid any-neighbor ruby style"),
    )
    .expect("valid any-Latin neighbor");
    let no_hiragana = compose_ruby_preceding(
        'あ',
        &Style::builder()
            .ruby_overhang_kana(RubyOverhangKana::None)
            .build()
            .expect("valid no-neighbor ruby style"),
    )
    .expect("valid prohibited neighbor");
    assert_eq!(
        preferred_katakana.lines()[0].clusters()[1].inline().units(),
        1_000
    );
    assert_eq!(
        jis_katakana.lines()[0].clusters()[1].inline().units(),
        1_250
    );
    assert_eq!(
        any_ideograph.lines()[0].clusters()[1].inline().units(),
        1_000
    );
    assert_eq!(
        any_fullwidth_latin.lines()[0].clusters()[1]
            .inline()
            .units(),
        1_000,
        "the Any alternative means every neighboring character, not only Japanese scripts"
    );
    assert_eq!(no_hiragana.lines()[0].clusters()[1].inline().units(), 1_250);
    let katatsuki_ideograph = compose_ruby_preceding(
        '前',
        &Style::builder()
            .ruby_alignment(RubyAlignment::Katatsuki)
            .build()
            .expect("valid katatsuki ruby style"),
    )
    .expect("valid katatsuki neighbor");
    assert_eq!(
        katatsuki_ideograph.lines()[0].clusters()[1]
            .inline()
            .units(),
        1_250
    );
    assert_eq!(
        katatsuki_ideograph.lines()[0].attachments()[0]
            .inline()
            .units(),
        1_000,
        "katatsuki falls back to the centered method when adjacent cl-19 forbids overhang"
    );
}

fn compose_ruby_indent(style: &Style) -> Result<jlreq_core::Layout, FixtureError> {
    let paragraph = Paragraph::builder(
        shaped("日後末", Frame::FullEm, 1_000)?,
        jlreq_core::InlineExtent::from_units(3_500),
    )
    .constructs([Construct::ruby(long_group_ruby(0..3, "にほん")?)])
    .breaks([Break::mandatory(6)])
    .first_line_indent(jlreq_core::InlineExtent::from_units(1_000))
    .alignment(Alignment::Start)
    .build()?;
    Ok(jlreq_core::compose(&paragraph, style)?)
}

#[test]
fn long_ruby_respects_indent_overhang_policy() {
    let permitted = compose_ruby_indent(&Style::default()).expect("valid permitted indent fixture");
    let prohibited = compose_ruby_indent(
        &Style::builder()
            .ruby_overhang_indent(RubyOverhangIndent::Prohibited)
            .build()
            .expect("valid prohibited-indent style"),
    )
    .expect("valid prohibited indent fixture");
    assert_eq!(permitted.lines()[0].clusters()[0].inline().units(), 1_000);
    assert_eq!(permitted.lines()[0].attachments()[0].inline().units(), 750);
    assert_eq!(permitted.lines()[0].inline_extent().units(), 3_250);
    assert_eq!(prohibited.lines()[0].clusters()[0].inline().units(), 1_250);
    assert_eq!(
        prohibited.lines()[0].attachments()[0].inline().units(),
        1_000
    );
    assert_eq!(prohibited.lines()[0].inline_extent().units(), 3_500);
}

#[test]
fn ruby_break_search_remeasures_the_changing_neighbors() {
    let fixpoint = Paragraph::builder(
        shaped("前日後末", Frame::FullEm, 1_000).expect("valid overhang-fixpoint base"),
        jlreq_core::InlineExtent::from_units(2_000),
    )
    .constructs([Construct::ruby(
        long_group_ruby(3..6, "にほんご").expect("valid fixpoint ruby"),
    )])
    .breaks([Break::allowed(3), Break::allowed(6), Break::allowed(9)])
    .alignment(Alignment::Start)
    .build()
    .expect("valid overhang-fixpoint paragraph");
    let fixpoint = compose_ok!(&fixpoint, &Style::default());
    assert_eq!(
        fixpoint
            .lines()
            .iter()
            .map(jlreq_core::Line::range)
            .collect::<Vec<_>>(),
        [0..3, 3..6, 6..12],
        "break search remeasures the ruby after each candidate changes its neighbors"
    );
    assert!(
        fixpoint
            .diagnostics()
            .iter()
            .all(|diagnostic| diagnostic.code() != "layout.overfull")
    );
}

fn construct_run_positions(
    constructs: impl IntoIterator<Item = Construct>,
    mode: WritingMode,
    inline_extent: i32,
) -> Result<Vec<i32>, FixtureError> {
    let paragraph = Paragraph::builder(
        shaped("日本語文", Frame::FullEm, 1_000)?,
        jlreq_core::InlineExtent::from_units(inline_extent),
    )
    .constructs(constructs)
    .breaks([Break::mandatory(9)])
    .alignment(Alignment::Justify)
    .writing_mode(mode)
    .build()?;
    let layout = jlreq_core::compose(&paragraph, &Style::default())?;
    Ok(layout
        .lines()
        .first()
        .ok_or(FixtureError::Missing("construct run line"))?
        .clusters()
        .iter()
        .map(|placement| placement.inline().units())
        .collect())
}

#[test]
fn construct_run_boundaries_expand_at_third_order_but_not_inside_one_run() {
    {
        let mark = shaped("注", Frame::FullEm, 500).expect("valid script annotation");
        assert_eq!(
            construct_run_positions(
                [
                    Construct::script(0..3, mark.clone()),
                    Construct::script(3..6, mark.clone()),
                ],
                WritingMode::HorizontalTb,
                3_750,
            )
            .expect("valid distinct script boundaries"),
            [0, 1_250, 2_750],
            "the outer second-order site is exhausted before the distinct complexes' third-order site"
        );
        assert_eq!(
            construct_run_positions(
                [Construct::script(0..6, mark)],
                WritingMode::HorizontalTb,
                3_500,
            )
            .expect("valid solid script run"),
            [0, 1_000, 2_500],
            "the same ornamented complex stays solid internally"
        );
    }

    let annotation = shaped("にほん", Frame::FullEm, 500).expect("valid ruby annotation");
    let runs = [RubyRun::new(0..3, 0..3), RubyRun::new(3..6, 3..9)];
    let mono =
        Ruby::new(RubyKind::Mono, 0..6, annotation.clone(), runs.clone()).expect("valid mono ruby");
    assert_eq!(
        construct_run_positions([Construct::ruby(mono)], WritingMode::HorizontalTb, 3_250)
            .expect("valid mono run boundaries"),
        [0, 1_125, 2_250],
        "the two third-order simple-ruby boundaries expand in equal size proportion"
    );

    let jukugo = Ruby::new(RubyKind::Jukugo, 0..6, annotation, runs).expect("valid jukugo ruby");
    assert_eq!(
        construct_run_positions([Construct::ruby(jukugo)], WritingMode::HorizontalTb, 3_250,)
            .expect("valid jukugo run boundary"),
        [0, 1_000, 2_250],
        "one jukugo-ruby compound has no internal expansion opportunity"
    );

    assert_eq!(
        construct_run_positions(
            [
                Construct::tate_chu_yoko(0..3),
                Construct::tate_chu_yoko(3..6),
            ],
            WritingMode::VerticalRl,
            3_250,
        )
        .expect("valid distinct tate-chu-yoko runs"),
        [0, 1_125, 2_250],
        "the two third-order tate-chu-yoko boundaries expand in equal size proportion"
    );

    let same_tcy = Paragraph::builder(
        shaped("日本語文", Frame::FullEm, 1_000).expect("valid tate-chu-yoko fixture"),
        jlreq_core::InlineExtent::from_units(2_250),
    )
    .constructs([Construct::tate_chu_yoko(0..6)])
    .breaks([Break::mandatory(9)])
    .alignment(Alignment::Justify)
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("valid single tate-chu-yoko run");
    let same_tcy = compose_ok!(&same_tcy, &Style::default());
    assert_eq!(
        same_tcy.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 0, 1_250],
        "members of one tate-chu-yoko run share an inline item and cannot expand internally"
    );
}

#[test]
fn mixed_size_constructs_split_third_order_expansion_proportionally() {
    let mixed = ShapedText::new(
        "日本語文末",
        Size::square(1_000).expect("positive mixed-size default"),
        Frame::FullEm,
        [
            Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000))
                .with_size(Size::square(800).expect("positive small complex size")),
            Cluster::new(3..6, jlreq_core::InlineExtent::from_units(1_000))
                .with_size(Size::square(1_200).expect("positive large complex size")),
            Cluster::new(6..9, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(9..12, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(12..15, jlreq_core::InlineExtent::from_units(1_000)),
        ],
    )
    .expect("valid mixed-size complex fixture");
    let mark = shaped("注", Frame::FullEm, 500).expect("valid mixed-size annotation");
    let mixed = Paragraph::builder(mixed, jlreq_core::InlineExtent::from_units(4_750))
        .constructs([
            Construct::script(0..3, mark.clone()),
            Construct::script(3..6, mark.clone()),
            Construct::script(6..9, mark),
        ])
        .breaks([Break::mandatory(12)])
        .alignment(Alignment::Justify)
        .build()
        .expect("valid mixed-size complex paragraph");
    let mixed = compose_ok!(&mixed, &Style::default());
    assert_eq!(
        mixed.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_100, 2_250, 3_750],
        "the outer second-order site takes 250 first, then third-order shares split the remaining 250 as 100 and 150"
    );
}

#[test]
fn appendix_pair_is_normalized_across_shaping_clusters() {
    let source = "\u{31f7}\u{309a}";
    let first_end = '\u{31f7}'.len_utf8();
    let text = ShapedText::new(
        source,
        Size::square(1_000).expect("positive size"),
        Frame::FullEm,
        [
            Cluster::new(0..first_end, jlreq_core::InlineExtent::from_units(500)),
            Cluster::new(
                first_end..source.len(),
                jlreq_core::InlineExtent::from_units(0),
            ),
        ],
    )
    .expect("the normalizer accepts split shaping clusters");
    let error = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_000))
        .breaks([Break::allowed(first_end)])
        .build()
        .expect_err("a break may not split one Appendix A key");
    assert_eq!(error.code(), InputErrorCode::BreakSplitsCluster);
}

#[test]
fn non_latin_cluster_cannot_hide_two_appendix_keys() {
    let error = ShapedText::new(
        "日本",
        Size::square(1_000).expect("positive size"),
        Frame::FullEm,
        [Cluster::new(
            0..6,
            jlreq_core::InlineExtent::from_units(2_000),
        )],
    )
    .expect_err("two Japanese keys cannot be one shaped cluster");
    assert_eq!(error.code(), InputErrorCode::ClusterCoversMultipleKeys);

    ShapedText::new(
        "ffi",
        Size::square(1_000).expect("positive size"),
        Frame::Proportional,
        [Cluster::new(
            0..3,
            jlreq_core::InlineExtent::from_units(1_500),
        )],
    )
    .unwrap();
}

#[test]
fn invalid_utf8_crossing_ranges_and_construct_internal_breaks_are_rejected() {
    let utf8 = ShapedText::new(
        "日",
        Size::square(1_000).expect("positive size"),
        Frame::FullEm,
        [Cluster::new(
            0..1,
            jlreq_core::InlineExtent::from_units(1_000),
        )],
    )
    .expect_err("byte one is inside a code point");
    assert_eq!(utf8.code(), InputErrorCode::InvalidUtf8Boundary);

    {
        let text = shaped("日本語", Frame::FullEm, 1_000).expect("valid crossing fixture");
        let crossing = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .constructs([
                Construct::emphasis_dots(0..6, '・'),
                Construct::formula(3..9),
            ])
            .build()
            .expect_err("constructs cross");
        assert_eq!(crossing.code(), InputErrorCode::CrossingConstructs);
    }

    {
        let text = shaped("abc", Frame::Proportional, 1_000).expect("valid formula fixture");
        let internal = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .constructs([Construct::formula(0..3)])
            .breaks([Break::allowed(1)])
            .build()
            .expect_err("formula is indivisible away from a math token");
        assert_eq!(internal.code(), InputErrorCode::BreakInsideConstruct);
    }
}

#[test]
fn complex_break_rules_distinguish_internal_and_run_boundaries() {
    let annotation = shaped("注", Frame::FullEm, 500).expect("valid script annotation");
    let text = shaped("日本", Frame::FullEm, 1_000).expect("valid script base");
    let internal = Paragraph::builder(text.clone(), jlreq_core::InlineExtent::from_units(2_000))
        .breaks([Break::allowed(3)])
        .constructs([Construct::script(0..6, annotation.clone())])
        .build()
        .expect_err("one ornamented complex is indivisible");
    assert_eq!(internal.code(), InputErrorCode::BreakInsideConstruct);

    let separate = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_000))
        .breaks([Break::mandatory(3)])
        .constructs([
            Construct::script(0..3, annotation.clone()),
            Construct::script(3..6, annotation),
        ])
        .build()
        .expect("the boundary between distinct ornamented complexes is breakable");
    assert_eq!(compose_ok!(&separate, &Style::default()).lines().len(), 2);
}

#[test]
fn mono_ruby_requires_one_run_for_each_base_cluster() {
    let annotation = shaped("にほん", Frame::FullEm, 500).expect("valid annotation");
    let ruby = Ruby::new(RubyKind::Mono, 0..6, annotation, [RubyRun::new(0..6, 0..9)])
        .expect("run partitions are locally valid until base shaping is known");
    let text = shaped("日本", Frame::FullEm, 1_000).expect("valid base");
    let error = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
        .constructs([Construct::ruby(ruby)])
        .build()
        .expect_err("mono ruby cannot associate one run with two base clusters");
    assert_eq!(error.code(), InputErrorCode::MonoRubyRunShape);
}

#[test]
fn mandatory_discretionary_widow_and_tabs_share_the_paragraph_pipeline() {
    {
        let source = "A\tB";
        let stop = TabStop::new(
            jlreq_core::InlineExtent::from_units(3_000),
            TabAlignment::Start,
        )
        .expect("valid tab stop");
        let text = shaped(source, Frame::Proportional, 500).expect("valid tab fixture");
        let tabbed = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
            .tab_stops([stop])
            .alignment(Alignment::Start)
            .build()
            .expect("valid tab paragraph");
        let layout = compose_ok!(&tabbed, &Style::default());
        assert_eq!(layout.lines()[0].clusters()[2].inline().units(), 3_000);
    }

    {
        let source = "日本語";
        let text = shaped(source, Frame::FullEm, 1_000).expect("valid break fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
            .breaks([Break::discretionary(3), Break::mandatory(6)])
            .widow(Widow::MinimumClusters(2))
            .build()
            .expect("valid mixed-break paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines().len(), 2);
        assert_eq!(layout.lines()[0].range(), 0..6);
    }
}

#[test]
fn tab_characters_require_declared_stops() {
    {
        let text = shaped("A\tB", Frame::Proportional, 500).expect("valid tab fixture");
        let error = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
            .build()
            .expect_err("a tab without a corresponding stop is incomplete input");
        assert_eq!(error.code(), InputErrorCode::InsufficientTabStops);
    }

    {
        let text =
            shaped("A\tBC\tD", Frame::Proportional, 500).expect("valid two-line tab fixture");
        Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
            .breaks([Break::mandatory(3)])
            .tab_stops([TabStop::new(
                jlreq_core::InlineExtent::from_units(3_000),
                TabAlignment::Start,
            )
            .expect("valid reusable stop")])
            .build()
            .expect("the same tab-stop declaration is reusable on each mandatory-delimited line");
    }
}

#[test]
fn tabs_set_off_the_line_do_not_consume_or_require_stops() {
    let cases = [
        (
            Construct::tate_chu_yoko(1..2),
            WritingMode::VerticalRl,
            "vertical tate-chu-yoko",
        ),
        (
            Construct::warichu(1..2),
            WritingMode::HorizontalTb,
            "warichu",
        ),
        (
            Construct::furiwake(1..2, 1, jlreq_core::BlockExtent::zero()),
            WritingMode::HorizontalTb,
            "furiwake",
        ),
    ];
    for (construct, mode, label) in cases {
        let paragraph = Paragraph::builder(
            shaped("A\tB", Frame::Proportional, 500).expect("valid tab fixture"),
            jlreq_core::InlineExtent::from_units(4_000),
        )
        .constructs([construct])
        .writing_mode(mode)
        .build()
        .unwrap_or_else(|error| panic!("{label} rejected its internal tab: {error}"));
        assert_eq!(paragraph.tab_stops(), []);
        compose_ok!(&paragraph, &Style::default());
    }

    let horizontal = Paragraph::builder(
        shaped("A\tB", Frame::Proportional, 500).expect("valid horizontal fixture"),
        jlreq_core::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::tate_chu_yoko(1..2)])
    .writing_mode(WritingMode::HorizontalTb)
    .build()
    .expect_err("horizontal tate-chu-yoko is ordinary inline text");
    assert_eq!(horizontal.code(), InputErrorCode::InsufficientTabStops);
}

#[test]
fn tab_alignments_are_direction_independent() {
    let cases = [
        (TabAlignment::Start, [3_000, 3_500]),
        (TabAlignment::Center, [2_500, 3_000]),
        (TabAlignment::End, [2_000, 2_500]),
        (TabAlignment::Character('C'), [2_500, 3_000]),
    ];
    for writing_mode in WritingMode::ALL {
        for (alignment, expected) in cases {
            let text = shaped("A\tBC", Frame::Proportional, 500).expect("valid tab fixture");
            let stop = TabStop::new(jlreq_core::InlineExtent::from_units(3_000), alignment)
                .expect("valid tab stop");
            let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(5_000))
                .tab_stops([stop])
                .alignment(Alignment::Start)
                .writing_mode(writing_mode)
                .build()
                .expect("valid tab paragraph");
            let layout = compose_ok!(&paragraph, &Style::default());
            assert_eq!(
                [
                    layout.lines()[0].clusters()[2].inline().units(),
                    layout.lines()[0].clusters()[3].inline().units(),
                ],
                expected
            );
        }
    }
}

#[test]
fn jidori_measures_resolved_tabs_and_reserves_only_real_shortfall() {
    for raw_tab in [0, 10, 1_000, 9_000] {
        for (stop, expected) in [(3_000, [0, 1_000, 3_000]), (5_500, [0, 1_000, 5_500])] {
            let text = ShapedText::new(
                "a\tb",
                Size::square(1_000).expect("valid size"),
                Frame::Proportional,
                [1_000, raw_tab, 1_000]
                    .into_iter()
                    .enumerate()
                    .map(|(index, advance)| {
                        Cluster::new(
                            index..index + 1,
                            jlreq_core::InlineExtent::from_units(advance),
                        )
                    }),
            )
            .expect("valid tab fixture");
            let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(10_000))
                .constructs([Construct::jidori(0..3, 6)])
                .tab_stops([TabStop::new(
                    jlreq_core::InlineExtent::from_units(stop),
                    TabAlignment::Start,
                )
                .expect("valid stop")])
                .alignment(Alignment::Start)
                .build()
                .expect("valid jidori tab paragraph");
            let layout = compose_ok!(&paragraph, &Style::default());
            let line = &layout.lines()[0];
            assert_eq!(
                line.clusters()
                    .iter()
                    .map(|cluster| cluster.inline().units())
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(line.inline_extent().units(), 6_000.max(stop + 1_000));
        }
    }
}

fn jidori_tab_paragraph(
    source: &str,
    advances: &[i32],
    run: (core::ops::Range<usize>, u16),
    stops: &[(i32, TabAlignment)],
) -> Result<Paragraph, jlreq_core::InputError> {
    let text = ShapedText::new(
        source,
        Size::square(1_000)?,
        Frame::Proportional,
        source
            .char_indices()
            .zip(advances)
            .map(|((offset, character), advance)| {
                Cluster::new(
                    offset
                        ..offset
                            .checked_add(character.len_utf8())
                            .unwrap_or(source.len()),
                    jlreq_core::InlineExtent::from_units(*advance),
                )
            }),
    )?;
    let stops = stops
        .iter()
        .map(|(position, alignment)| {
            TabStop::new(jlreq_core::InlineExtent::from_units(*position), *alignment)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Paragraph::builder(text, jlreq_core::InlineExtent::from_units(20_000))
        .constructs([Construct::jidori(run.0, run.1)])
        .tab_stops(stops)
        .alignment(Alignment::Start)
        .build()
}

#[test]
fn jidori_trace_reports_the_resolved_tab_measure() {
    for raw in [0, 10, 9_000] {
        for (stop, natural, surplus) in [(3_000, 4_000, 2_000), (5_500, 6_500, 0)] {
            let paragraph = jidori_tab_paragraph(
                "a\tb",
                &[1_000, raw, 1_000],
                (0..3, 6),
                &[(stop, TabAlignment::Start)],
            )
            .expect("one tab inside the run");
            assert_eq!(
                jidori_facts(&paragraph),
                [Fact::Jidori {
                    construct: 0,
                    cells: 6,
                    natural,
                    target: 6_000,
                    surplus,
                    sites: 0,
                }]
            );
        }
    }
}

#[test]
fn jidori_tail_alignment_distinguishes_inside_and_outside_targets() {
    for (alignment, inside, outside) in [
        (TabAlignment::Start, 3_000, 5_000),
        (TabAlignment::Center, 2_500, 3_500),
        (TabAlignment::End, 2_000, 1_000),
        (TabAlignment::Character('b'), 3_000, 5_000),
        (TabAlignment::Character('c'), 2_000, 1_000),
        (TabAlignment::Character('.'), 2_000, 1_000),
    ] {
        let paragraph = jidori_tab_paragraph(
            "a\tb",
            &[1_000, 10, 1_000],
            (0..3, 6),
            &[(3_000, alignment)],
        )
        .expect("valid internal field");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(
            layout.lines()[0].clusters()[2].inline().units(),
            inside,
            "inside {alignment:?}"
        );
        assert_eq!(layout.lines()[0].inline_extent().units(), 6_000);
        let outside_paragraph = jidori_tab_paragraph(
            "a\tbc",
            &[1_000, 10, 500, 500],
            (0..3, 6),
            &[(5_000, alignment)],
        )
        .expect("valid outside field");
        let outside_layout = compose_ok!(&outside_paragraph, &Style::default());
        let line = &outside_layout.lines()[0];
        assert_eq!(
            line.clusters()[2].inline().units(),
            outside,
            "outside {alignment:?}"
        );
        assert_eq!(
            line.clusters()[3].inline().units(),
            6_000,
            "outside {alignment:?}"
        );
        assert_eq!(line.inline_extent().units(), 6_500);
    }
}

#[test]
fn jidori_resolves_multiple_tabs_and_reserves_absorbed_character_shares() {
    let paragraph = jidori_tab_paragraph(
        "a\tb\tc",
        &[1_000, 10, 1_000, 20, 1_000],
        (0..5, 8),
        &[(3_000, TabAlignment::Start), (5_000, TabAlignment::Start)],
    )
    .expect("valid multiple tab run");
    let layout = compose_ok!(&paragraph, &Style::default());
    let line = &layout.lines()[0];
    assert_eq!(
        line.clusters()
            .iter()
            .map(|cluster| cluster.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_000, 3_000, 4_000, 5_000]
    );
    assert_eq!(line.inline_extent().units(), 8_000);
    let shared_paragraph = jidori_tab_paragraph(
        "日月\t火水",
        &[1_000, 1_000, 10, 1_000, 1_000],
        (0..13, 10),
        &[(5_000, TabAlignment::Start)],
    )
    .expect("valid character shares");
    let shared_layout = compose_ok!(&shared_paragraph, &Style::default());
    let shared_line = &shared_layout.lines()[0];
    assert_eq!(
        shared_line
            .clusters()
            .iter()
            .map(|cluster| cluster.inline().units())
            .collect::<Vec<_>>(),
        [0, 2_500, 3_500, 5_000, 7_500]
    );
    assert_eq!(shared_line.inline_extent().units(), 10_000);
}

#[test]
fn jidori_ending_at_a_tab_reserves_width_before_the_outside_target() {
    const TARGETS: [TabAlignment; 4] = {
        match TabAlignment::Start {
            TabAlignment::Start
            | TabAlignment::End
            | TabAlignment::Center
            | TabAlignment::Character(_) => {},
        }
        [
            TabAlignment::Start,
            TabAlignment::End,
            TabAlignment::Center,
            TabAlignment::Character('b'),
        ]
    };
    for alignment in TARGETS {
        let paragraph = jidori_tab_paragraph(
            "a\tb",
            &[1_000, 10, 1_000],
            (0..2, 6),
            &[(3_000, alignment)],
        )
        .expect("valid tab-ended run");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines()[0].clusters()[2].inline().units(), 6_000);
        assert_eq!(layout.lines()[0].inline_extent().units(), 7_000);
    }
}

#[test]
fn successive_jidori_runs_preserve_actual_origins_and_previous_tab_anchors() {
    let cases = [
        (
            "abc\td",
            Frame::Proportional,
            vec![Construct::jidori(0..2, 4), Construct::jidori(2..5, 4)],
            vec![(6_000, TabAlignment::Start)],
            vec![0, 1_000, 4_000, 5_000, 6_000],
            8_000,
        ),
        (
            "日\t月火水\t木",
            Frame::Proportional,
            vec![Construct::jidori(0..7, 6), Construct::jidori(7..17, 10)],
            vec![(5_000, TabAlignment::Center), (12_000, TabAlignment::Start)],
            vec![0, 1_000, 1_000, 6_000, 10_000, 11_000, 12_000],
            16_000,
        ),
        (
            "a\tbあい\tc",
            Frame::FullEm,
            vec![Construct::jidori(3..11, 6)],
            vec![(6_000, TabAlignment::Center), (10_000, TabAlignment::Start)],
            vec![0, 1_000, 4_250, 5_250, 6_750, 7_750, 10_000],
            11_250,
        ),
    ];
    for reverse in [false, true] {
        for (source, frame, constructs, stops, positions, extent) in &cases {
            let mut ordered = constructs.clone();
            if reverse {
                ordered.reverse();
            }
            let paragraph = Paragraph::builder(
                shaped(source, *frame, 1_000).expect("valid successive fields"),
                jlreq_core::InlineExtent::from_units(20_000),
            )
            .constructs(ordered)
            .tab_stops(stops.iter().map(|(position, alignment)| {
                TabStop::new(jlreq_core::InlineExtent::from_units(*position), *alignment)
                    .expect("valid tab stop")
            }))
            .alignment(Alignment::Start)
            .build()
            .expect("valid successive fields");
            let layout = compose_ok!(&paragraph, &Style::default());
            let line = &layout.lines()[0];
            assert_eq!(
                line.clusters()
                    .iter()
                    .map(|cluster| cluster.inline().units())
                    .collect::<Vec<_>>(),
                *positions
            );
            assert_eq!(line.inline_extent().units(), *extent);
        }
    }
}

#[test]
fn adjacent_jidori_fields_keep_their_floors_across_small_alignment_grid() {
    for first_cells in [3_u16, 6] {
        for second_cells in [3_u16, 6, 10] {
            for first_stop in [4_000_i32, 5_000, 6_000] {
                for (first_alignment, field_offset) in [
                    (TabAlignment::Start, 0),
                    (TabAlignment::Center, 1_500),
                    (TabAlignment::End, 3_000),
                ] {
                    let paragraph = Paragraph::builder(
                        shaped("日\t月火水\t木", Frame::Proportional, 1_000)
                            .expect("valid grid text"),
                        jlreq_core::InlineExtent::from_units(40_000),
                    )
                    .constructs([
                        Construct::jidori(0..7, first_cells),
                        Construct::jidori(7..17, second_cells),
                    ])
                    .tab_stops([
                        TabStop::new(
                            jlreq_core::InlineExtent::from_units(first_stop),
                            first_alignment,
                        )
                        .expect("valid first stop"),
                        TabStop::new(
                            jlreq_core::InlineExtent::from_units(12_000),
                            TabAlignment::Start,
                        )
                        .expect("valid second stop"),
                    ])
                    .alignment(Alignment::Start)
                    .build()
                    .expect("valid grid paragraph");
                    let layout = compose_ok!(&paragraph, &Style::default());
                    let line = &layout.lines()[0];
                    let natural_first = first_stop
                        .checked_sub(field_offset)
                        .expect("stop exceeds alignment offset")
                        .max(1_000)
                        .checked_add(1_000)
                        .expect("small fixture");
                    let first_floor = natural_first.max(
                        i32::from(first_cells)
                            .checked_mul(1_000)
                            .expect("small fixture"),
                    );
                    let natural_second = 13_000_i32
                        .checked_sub(first_floor)
                        .expect("reachable second stop");
                    let second_floor = natural_second.max(
                        i32::from(second_cells)
                            .checked_mul(1_000)
                            .expect("small fixture"),
                    );
                    assert_eq!(
                        line.clusters()[3].inline().units(),
                        first_floor,
                        "first={first_cells} second={second_cells} stop={first_stop} alignment={first_alignment:?}"
                    );
                    assert_eq!(
                        line.inline_extent().units(),
                        first_floor
                            .checked_add(second_floor)
                            .expect("small fixture")
                    );
                }
            }
        }
    }
}

#[test]
fn exhausted_tab_positions_continue_on_the_next_line() {
    let text = shaped("AAAA\tB", Frame::Proportional, 500).expect("valid overflowing tab fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_500))
        .tab_stops([TabStop::new(
            jlreq_core::InlineExtent::from_units(1_000),
            TabAlignment::Start,
        )
        .expect("valid tab stop")])
        .alignment(Alignment::Start)
        .build()
        .expect("valid overflowing tab paragraph");
    let layout = compose_ok!(&paragraph, &Style::default());

    assert_eq!(layout.lines().len(), 2);
    assert_eq!(layout.lines()[0].range(), 0..4);
    assert_eq!(layout.lines()[1].range(), 4..6);
    assert_eq!(layout.lines()[1].clusters()[1].inline().units(), 1_000);
}

/// A tab sign that opens a tate-chu-yoko run is a member of the run, not a sign of the line: it takes no stop, and §3.6.3's cut is never chosen there (`docs/decisions/tab-line-correspondence.md`).
///
/// `A⇥B` in a three-em measure, the run over `⇥B`, one stop at 500 the line has already gone past.
/// `A` takes its em from the line head, the run stands at 1000 and takes one em of the line because that is the block size its members are set at, and the two members are set across the line from -1000 — half the 2000 units they take across it.
/// The whole content is two ems wide in a three-em measure, so nothing is cut.
#[test]
fn a_tab_sign_that_opens_a_tate_chu_yoko_run_is_set_in_the_run() {
    let text = shaped("A\tB", Frame::FullEm, 1_000).expect("valid tate-chu-yoko tab fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
        .constructs([Construct::tate_chu_yoko(1..3)])
        .tab_stops([TabStop::new(
            jlreq_core::InlineExtent::from_units(500),
            TabAlignment::Start,
        )
        .expect("valid tab stop")])
        .alignment(Alignment::Start)
        .writing_mode(WritingMode::VerticalRl)
        .build()
        .expect("valid tate-chu-yoko tab paragraph");
    let layout = compose_ok!(&paragraph, &Style::default());

    assert_eq!(layout.lines().len(), 1);
    let line = &layout.lines()[0];
    assert_eq!(line.inline_extent().units(), 2_000);
    assert_eq!(line.block_extent().units(), 2_000);
    let geometry: Vec<_> = line
        .clusters()
        .iter()
        .map(|cluster| {
            (
                cluster.inline().units(),
                cluster.block().units(),
                cluster.advance().units(),
            )
        })
        .collect();
    assert_eq!(
        geometry,
        [(0, 0, 1_000), (1_000, -1_000, 1_000), (1_000, 0, 1_000)]
    );
    assert_eq!(
        layout.lines()[0].clusters()[1].transform(),
        CoordinateTransform::TateChuYoko
    );
}

/// A tab sign inside a warichu takes no stop either, and the stop of the *next* sign is measured from the line's own walk, where the whole block is one step (`docs/decisions/tab-line-correspondence.md`).
///
/// `A⇥B⇥C`, all proportional at half an em, the first three characters inside a warichu that divides before `B`, a four-em measure.
/// The block sets `A⇥` on its first subline and `B` on its second, so it is 1000 wide and the line steps by 1000 once.
/// The inner sign keeps the advance it was shaped with; the outer sign is the line's first sign and takes the first stop ahead of 1000.
#[test]
fn a_tab_sign_inside_a_warichu_takes_no_stop_and_steps_no_cursor() {
    for (stops, expected) in [
        ([1_200, 3_000], [200, 1_200, 1_700]),
        ([2_000, 2_500], [1_000, 2_000, 2_500]),
    ] {
        let text = shaped("A\tB\tC", Frame::Proportional, 500).expect("valid warichu tab fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .breaks([Break::allowed(2)])
            .constructs([Construct::warichu(0..3)])
            .tab_stops(stops.map(|position| {
                TabStop::new(
                    jlreq_core::InlineExtent::from_units(position),
                    TabAlignment::Start,
                )
                .expect("valid tab stop")
            }))
            .alignment(Alignment::Start)
            .build()
            .expect("valid warichu tab paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());

        assert_eq!(layout.lines().len(), 1);
        let line = &layout.lines()[0];
        let geometry: Vec<_> = line
            .clusters()
            .iter()
            .map(|cluster| {
                (
                    cluster.inline().units(),
                    cluster.block().units(),
                    cluster.advance().units(),
                )
            })
            .collect();
        assert_eq!(
            geometry,
            [
                (0, -500, 500),
                (500, -500, 500),
                (0, 500, 500),
                (1_000, 0, expected[0]),
                (expected[1], 0, 500),
            ]
        );

        assert_eq!(line.inline_extent().units(), expected[2]);
        assert_eq!(line.block_extent().units(), 1_000);
    }
}

#[test]
fn segmenter_offsets_can_include_paragraph_boundaries_verbatim() {
    let text = shaped("日本", Frame::FullEm, 1_000).expect("valid segmenter fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_000))
        .breaks([Break::allowed(0), Break::allowed(3), Break::allowed(6)])
        .build()
        .expect("segmenter offsets include zero and source length");
    assert_eq!(paragraph.breaks().len(), 2);
    assert_eq!(paragraph.breaks()[0].offset(), 3);
    assert!(paragraph.breaks()[1].is_mandatory());
    assert_eq!(compose_ok!(&paragraph, &Style::default()).lines().len(), 2);
}

#[test]
fn table_two_prohibits_a_closing_bracket_at_every_kinsoku_level() {
    let text = shaped("日）日", Frame::FullEm, 1_000).expect("valid kinsoku fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_000))
        .breaks([Break::allowed(3), Break::allowed(6)])
        .alignment(Alignment::Start)
        .build()
        .expect("valid break opportunities");

    let layout = compose_ok!(&paragraph, &Style::newspaper_2020());
    assert_eq!(layout.lines()[0].range(), 0..6);
}

fn lines_at_only_boundary(text: ShapedText, offset: usize, style: &Style) -> Option<usize> {
    let paragraph = match Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_000))
        .breaks([Break::allowed(offset)])
        .alignment(Alignment::Start)
        .build()
    {
        Ok(paragraph) => paragraph,
        Err(_) => return None,
    };
    Some(compose_ok!(&paragraph, style).lines().len())
}

#[test]
fn table_two_note_five_only_keeps_the_five_named_pairs_together() {
    let same = shaped("——", Frame::FullEm, 1_000).expect("valid em-dash pair");
    assert_eq!(lines_at_only_boundary(same, 3, &Style::default()), Some(1));

    let different = shaped("—…", Frame::FullEm, 1_000).expect("valid mixed marks");
    assert_eq!(
        lines_at_only_boundary(different, 3, &Style::default()),
        Some(2)
    );

    let kunojiten = shaped("〳〵", Frame::FullEm, 1_000).expect("valid kunojiten pair");
    assert_eq!(
        lines_at_only_boundary(kunojiten, 3, &Style::default()),
        Some(1)
    );
}

#[test]
fn table_two_note_ten_reads_the_grouped_numeral_choice() {
    let make_text = || {
        ShapedText::new(
            "1A",
            Size::square(1_000).expect("positive size"),
            Frame::Proportional,
            [
                Cluster::new(0..1, jlreq_core::InlineExtent::from_units(1_000))
                    .with_frame(Frame::HalfEm)
                    .with_role(ClusterRole::GroupedNumeral),
                Cluster::new(1..2, jlreq_core::InlineExtent::from_units(1_000)),
            ],
        )
        .expect("valid grouped numeral fixture")
    };

    assert_eq!(
        lines_at_only_boundary(make_text(), 1, &Style::default()),
        Some(2)
    );
    let unbreakable = Style::builder()
        .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
        .build()
        .expect("consistent grouped-numeral style");
    assert_eq!(
        lines_at_only_boundary(make_text(), 1, &unbreakable),
        Some(1)
    );
}

#[test]
fn table_two_note_eleven_distinguishes_text_quantity_symbols_and_digits() {
    let with_first = |source: &str, role: Option<ClusterRole>| {
        ShapedText::new(
            source,
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                role.map_or_else(
                    || {
                        Cluster::new(0..1, jlreq_core::InlineExtent::from_units(1_000))
                            .with_frame(Frame::Proportional)
                    },
                    |role| {
                        Cluster::new(0..1, jlreq_core::InlineExtent::from_units(1_000))
                            .with_frame(Frame::Proportional)
                            .with_role(role)
                    },
                ),
                Cluster::new(1..4, jlreq_core::InlineExtent::from_units(1_000)),
            ],
        )
        .expect("valid postfixed-abbreviation fixture")
    };

    assert_eq!(
        lines_at_only_boundary(with_first("A％", None), 1, &Style::default()),
        Some(2)
    );
    assert_eq!(
        lines_at_only_boundary(
            with_first("A％", Some(ClusterRole::QuantitySymbol)),
            1,
            &Style::default(),
        ),
        Some(1)
    );
    assert_eq!(
        lines_at_only_boundary(with_first("5％", None), 1, &Style::default()),
        Some(1)
    );
}

#[test]
fn c_three_relaxes_only_the_boundaries_named_at_each_level() {
    let before_hyphen = shaped("日‐", Frame::FullEm, 1_000).expect("valid hyphen fixture");
    assert_eq!(
        lines_at_only_boundary(before_hyphen, 3, &Style::newspaper_2020()),
        Some(2)
    );

    let before_middle_dot = shaped("日・", Frame::FullEm, 1_000).expect("valid middle-dot fixture");
    assert_eq!(
        lines_at_only_boundary(before_middle_dot.clone(), 3, &Style::magazine_2020()),
        Some(2)
    );
    assert_eq!(
        lines_at_only_boundary(before_middle_dot, 3, &Style::jlreq_2020()),
        Some(1)
    );
}

#[test]
fn both_relaxation_mechanisms_allow_kana_but_very_strict_does_not() {
    let make_text = || shaped("日ー", Frame::FullEm, 1_000).expect("valid prolonged-mark fixture");
    assert_eq!(
        lines_at_only_boundary(make_text(), 3, &Style::jlreq_2020()),
        Some(2)
    );
    let matrix = Style::builder()
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect("consistent matrix style");
    assert_eq!(lines_at_only_boundary(make_text(), 3, &matrix), Some(2));

    let very_strict = Style::builder()
        .kinsoku_level(KinsokuLevel::VeryStrict)
        .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
        .relaxation_mechanism(RelaxationMechanism::Matrix)
        .build()
        .expect("consistent very-strict style");
    assert_eq!(
        lines_at_only_boundary(make_text(), 3, &very_strict),
        Some(1)
    );
}

#[test]
fn reduction_tables_apply_their_distinct_floor_to_an_overfull_boundary() {
    let compose_with = |table| {
        let text = shaped("、日", Frame::FullEm, 1_000).expect("valid reduction fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_000))
            .alignment(Alignment::Start)
            .build()
            .expect("valid overfull paragraph");
        let style = Style::builder()
            .reduction_table(table)
            .build()
            .expect("consistent reduction style");
        compose_ok!(&paragraph, &style)
    };

    for table in [ReductionTable::Table3, ReductionTable::Table4] {
        let layout = compose_with(table);
        assert_eq!(layout.lines()[0].clusters()[1].inline().units(), 1_000);
        assert_eq!(layout.lines()[0].inline_extent().units(), 2_000);
    }

    let book = compose_with(ReductionTable::Table5);
    assert_eq!(book.lines()[0].clusters()[1].inline().units(), 1_000);
    assert_eq!(book.lines()[0].inline_extent().units(), 2_000);
}

#[test]
fn reduction_uses_lower_priority_stages_only_after_earlier_ones() {
    let text = shaped("・日、日", Frame::FullEm, 1_000).expect("valid staged fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_400))
        .alignment(Alignment::Start)
        .build()
        .expect("valid staged paragraph");
    let layout = compose_ok!(&paragraph, &Style::jlreq_2020());
    let positions: Vec<_> = layout.lines()[0]
        .clusters()
        .iter()
        .map(|placement| placement.inline().units())
        .collect();

    assert_eq!(positions, [0, 750, 1_750, 2_750]);
    assert_eq!(layout.lines()[0].inline_extent().units(), 3_750);
}

#[test]
fn western_word_space_reduces_first_and_keeps_a_quarter_em() {
    let text = ShapedText::new(
        "A B",
        Size::square(1_000).expect("positive size"),
        Frame::Proportional,
        [
            Cluster::new(0..1, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(1..2, jlreq_core::InlineExtent::from_units(500)),
            Cluster::new(2..3, jlreq_core::InlineExtent::from_units(1_000)),
        ],
    )
    .expect("valid Western-space fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_250))
        .alignment(Alignment::Start)
        .build()
        .expect("valid Western-space paragraph");
    let layout = compose_ok!(&paragraph, &Style::jlreq_2020());

    assert_eq!(layout.lines()[0].clusters()[2].inline().units(), 1_250);
    assert_eq!(layout.lines()[0].inline_extent().units(), 2_250);
}

#[test]
fn generated_reduction_tables_include_the_line_end_axis() {
    let compose_with = |table| {
        let text = ShapedText::new(
            "亜。",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..6, jlreq_core::InlineExtent::from_units(500))
                    .with_frame(Frame::HalfEm),
            ],
        )
        .expect("valid line-end reduction fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_700))
            .build()
            .expect("valid line-end reduction paragraph");
        let style = Style::builder()
            .reduction_table(table)
            .build()
            .expect("consistent reduction style");
        compose_ok!(&paragraph, &style)
    };

    assert_eq!(
        compose_with(ReductionTable::Table3).lines()[0]
            .inline_extent()
            .units(),
        1_500,
        "Table 3 drains the full stop's discrete trailing half em"
    );
    assert_eq!(
        compose_with(ReductionTable::Table4).lines()[0]
            .inline_extent()
            .units(),
        2_000,
        "Table 4 leaves this line-end cell rigid"
    );
    assert_eq!(
        compose_with(ReductionTable::Table5).lines()[0]
            .inline_extent()
            .units(),
        1_500,
        "Table 5 carries the same discrete line-end reduction as Table 3"
    );
}

#[test]
fn opening_bracket_line_head_patterns_cover_first_and_wrapped_lines() {
    let compose_first = |pattern| {
        let text = shaped("「日", Frame::FullEm, 1_000).expect("valid first-line fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .first_line_indent(jlreq_core::InlineExtent::from_units(1_000))
            .build()
            .expect("valid indented paragraph");
        let style = Style::builder()
            .line_head_opening_bracket(pattern)
            .build()
            .expect("consistent line-head style");
        compose_ok!(&paragraph, &style).lines()[0].clusters()[0]
            .inline()
            .units()
    };
    assert_eq!(compose_first(LineHeadOpeningBracket::Pattern1), 1_000);
    assert_eq!(compose_first(LineHeadOpeningBracket::Pattern2), 1_500);
    assert_eq!(compose_first(LineHeadOpeningBracket::Pattern3), 500);

    let compose_wrapped = |pattern| {
        let text = shaped("日「日", Frame::FullEm, 1_000).expect("valid wrapped fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .breaks([Break::mandatory(3)])
            .build()
            .expect("valid wrapped paragraph");
        let style = Style::builder()
            .line_head_opening_bracket(pattern)
            .build()
            .expect("consistent line-head style");
        compose_ok!(&paragraph, &style).lines()[1].clusters()[0]
            .inline()
            .units()
    };
    assert_eq!(compose_wrapped(LineHeadOpeningBracket::Pattern1), 0);
    assert_eq!(compose_wrapped(LineHeadOpeningBracket::Pattern2), 500);
    assert_eq!(compose_wrapped(LineHeadOpeningBracket::Pattern3), 0);
}

/// Pattern 3 takes half the bracket's em from the first-line indent and no more than the indent holds.
///
/// Figure 71 assumes a first-line indent of one em, and pattern ③ sets the bracket half an em in against it.
/// A first-line indent below half the bracket's em leaves the bracket at the line's origin, which is tentsuki for a first line, and never before it: the bracket of `「日` under no indent had been set at −500 in every engine (`docs/decisions/nothing-before-the-line-head.md`).
#[test]
fn pattern_three_never_sets_a_first_line_bracket_before_its_origin() {
    let first_line_head = |indent| {
        let text = shaped("「日", Frame::FullEm, 1_000).expect("valid first-line fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .first_line_indent(jlreq_core::InlineExtent::from_units(indent))
            .build()
            .expect("valid indented paragraph");
        let style = Style::builder()
            .line_head_opening_bracket(LineHeadOpeningBracket::Pattern3)
            .build()
            .expect("consistent pattern-3 style");
        let layout = compose_ok!(&paragraph, &style);
        (
            layout.lines()[0].clusters()[0].inline().units(),
            layout.lines()[0].inline_extent().units(),
        )
    };
    assert_eq!(first_line_head(0), (0, 1_500));
    assert_eq!(first_line_head(250), (0, 1_500));
    assert_eq!(first_line_head(500), (0, 1_500));
    assert_eq!(first_line_head(750), (250, 1_750));
    assert_eq!(first_line_head(1_000), (500, 2_000));
}

/// The paragraph `source` on `measure`, broken at `breaks` and aligned by `alignment`, one cluster per character at 1,000 units to the em on the full-em frame, each 1,000 wide except that `A` is 500 and a space 250, both on the proportional frame, and `？` a sentence terminator, so that a `　` after it is its one em.
fn line_head_paragraph(
    source: &str,
    measure: i32,
    breaks: impl IntoIterator<Item = Break>,
    alignment: Alignment,
) -> Result<Paragraph, jlreq_core::InputError> {
    let ends = source
        .char_indices()
        .skip(1)
        .map(|(start, _)| start)
        .chain(core::iter::once(source.len()));
    let clusters =
        source
            .char_indices()
            .zip(ends)
            .map(|((start, character), end)| match character {
                'A' => Cluster::new(start..end, jlreq_core::InlineExtent::from_units(500))
                    .with_frame(Frame::Proportional),
                ' ' => Cluster::new(start..end, jlreq_core::InlineExtent::from_units(250))
                    .with_frame(Frame::Proportional),
                '？' => Cluster::new(start..end, jlreq_core::InlineExtent::from_units(1_000))
                    .with_role(ClusterRole::SentenceTerminator),
                _ => Cluster::new(start..end, jlreq_core::InlineExtent::from_units(1_000)),
            });
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    Paragraph::builder(text, jlreq_core::InlineExtent::from_units(measure))
        .breaks(breaks)
        .alignment(alignment)
        .build()
}

/// The inline positions of a line's clusters.
fn line_positions(line: &jlreq_core::Line) -> Vec<i32> {
    line.clusters()
        .iter()
        .map(|placement| placement.inline().units())
        .collect()
}

/// A line that opens at a cluster set with no width gives nothing back at the boundary after it, so the character after it stands at the line's origin.
///
/// `A 「ああ` on a measure 100 short of its second line's 2,500: Table 3 states `1/2-0` before an opening bracket after a Western word space, a line-head space takes that half em with it, and every engine had taken it back anyway and set the bracket at −100 with no diagnostic.
/// There is nothing to give back, so the line runs past the measure and `layout.overfull` says so.
/// A middle dot's quarter em after the space, and after the one em a sentence-final mark carries at a line head, are the same shape, and there the line still fits by the quarter em after the dot, which it did set (`docs/decisions/nothing-before-the-line-head.md`).
#[test]
fn a_line_head_cluster_that_sets_nothing_gives_nothing_back_after_it() {
    let reducing = |table| {
        Style::builder()
            .reduction_table(table)
            .build()
            .expect("consistent reduction style")
    };
    let bracket_paragraph =
        line_head_paragraph("A 「ああ", 2_400, [Break::mandatory(1)], Alignment::Justify)
            .expect("valid bracket fixture");
    for table in [
        ReductionTable::Table3,
        ReductionTable::Table4,
        ReductionTable::Table5,
    ] {
        let bracket = compose_ok!(&bracket_paragraph, &reducing(table));
        assert_eq!(
            line_positions(&bracket.lines()[1]),
            [0, 0, 500, 1_500],
            "{table:?}: the bracket stands at the line's origin"
        );
        assert_eq!(bracket.lines()[1].inline_extent().units(), 2_500);
        assert_eq!(bracket.diagnostics().len(), 1);
        assert_eq!(bracket.diagnostics()[0].code(), "layout.overfull");
        assert_eq!(bracket.diagnostics()[0].range(), Some(1..11));
    }

    let dot_paragraph =
        line_head_paragraph("A ・ああ", 2_600, [Break::mandatory(1)], Alignment::Justify)
            .expect("valid middle-dot fixture");
    let dot = compose_ok!(&dot_paragraph, &reducing(ReductionTable::Table3));
    assert_eq!(
        line_positions(&dot.lines()[1]),
        [0, 0, 600, 1_600],
        "the quarter em after the dot gives back 150; the quarter em before it was never set"
    );
    assert_eq!(dot.lines()[1].inline_extent().units(), 2_600);
    assert_eq!(dot.diagnostics(), []);

    let em_paragraph = line_head_paragraph(
        "日？　・日日",
        2_600,
        [Break::mandatory(6)],
        Alignment::Justify,
    )
    .expect("valid one-em fixture");
    for table in [ReductionTable::Table3, ReductionTable::Table4] {
        let em = compose_ok!(&em_paragraph, &reducing(table));
        assert_eq!(
            line_positions(&em.lines()[1]),
            [0, 0, 600, 1_600],
            "{table:?}: the dot after the line-head one em stands at the line's origin"
        );
        assert_eq!(em.lines()[1].inline_extent().units(), 2_600);
        assert_eq!(em.diagnostics(), []);
    }
}

/// Justification opens no space after the one em a sentence-final mark carries to a line head.
///
/// §3.1.6 sets that line tentsuki, and the em is set with no width, so the first character after it stands at the line head and the whole shortfall goes to the boundaries after that character.
/// It had opened the boundary after the em like any other and set the first ideograph 1,375 units in, in every engine, while a line-head Western word space was already read that way (`docs/decisions/nothing-before-the-line-head.md`).
#[test]
fn justification_opens_no_space_after_a_line_head_one_em() {
    let paragraph = line_head_paragraph(
        "日？　日日日",
        5_000,
        [Break::mandatory(6), Break::mandatory(15)],
        Alignment::Justify,
    )
    .expect("valid one-em fixture");
    let layout = compose_ok!(&paragraph, &Style::default());
    assert_eq!(layout.lines().len(), 3);
    assert_eq!(layout.lines()[1].range(), 6..15);
    assert_eq!(line_positions(&layout.lines()[1]), [0, 0, 4_000]);
    assert_eq!(layout.lines()[1].inline_extent().units(), 5_000);
}

/// The search costs a line that opens with the one em a sentence-final mark carries at the width it is set at.
///
/// `日日？　日日日` on a measure of 3,500, breakable after `？` and after the second ideograph of the rest: the em sets nothing at the head of the second line, so `　日日日` is 3,000 wide and fits, and the paragraph is two lines.
/// The Rust search had counted the em's natural width at that head, measured the line 4,000 wide, and set three lines, where the OCaml and Racket engines, which measure every line as it is set, set two.
#[test]
fn a_line_that_opens_with_the_one_em_is_measured_without_it() {
    let paragraph = line_head_paragraph(
        "日日？　日日日",
        3_500,
        [Break::allowed(9), Break::allowed(18)],
        Alignment::Start,
    )
    .expect("valid one-em search paragraph");
    let layout = compose_ok!(&paragraph, &Style::default());
    assert_eq!(
        layout
            .lines()
            .iter()
            .map(jlreq_core::Line::range)
            .collect::<Vec<_>>(),
        [0..9, 9..21]
    );
    assert_eq!(line_positions(&layout.lines()[1]), [0, 0, 1_000, 2_000]);
    assert_eq!(layout.lines()[1].inline_extent().units(), 3_000);
}

#[test]
fn hanging_punctuation_closes_only_the_shortfall_reduction_leaves() {
    let compose_with = |hanging| {
        let text = ShapedText::new(
            "亜。",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..6, jlreq_core::InlineExtent::from_units(500))
                    .with_frame(Frame::HalfEm),
            ],
        )
        .expect("valid hanging fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_300))
            .build()
            .expect("valid hanging paragraph");
        let style = Style::builder()
            .hanging_punctuation(hanging)
            .build()
            .expect("consistent hanging style");
        compose_ok!(&paragraph, &style)
    };

    let none = compose_with(HangingPunctuation::None);
    assert_eq!(none.lines()[0].inline_extent().units(), 1_500);
    assert_eq!(none.diagnostics()[0].code(), "layout.overfull");

    let hanging = compose_with(HangingPunctuation::Hanging);
    assert_eq!(
        hanging.lines()[0]
            .clusters()
            .iter()
            .map(|placement| placement.inline().units())
            .collect::<Vec<_>>(),
        [0, 1_000],
        "hanging changes line accounting, not the shaped placements"
    );
    assert_eq!(hanging.lines()[0].inline_extent().units(), 1_300);
    assert_eq!(hanging.diagnostics(), []);
}

#[test]
fn optimal_search_counts_reducible_space_before_choosing_a_break() {
    let text = shaped("、日本", Frame::FullEm, 1_000).expect("valid reducible search fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(3_000))
        .breaks([Break::allowed(3)])
        .alignment(Alignment::Start)
        .build()
        .expect("valid reducible search paragraph");
    let layout = compose_ok!(&paragraph, &Style::jlreq_2020());

    assert_eq!(layout.lines().len(), 1);
    assert_eq!(layout.lines()[0].inline_extent().units(), 3_000);
}

#[test]
fn table_six_does_not_expand_a_boundary_it_marks_closed() {
    let text = shaped("「日末", Frame::FullEm, 1_000).expect("valid closed-expansion fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_500))
        .breaks([Break::mandatory(6)])
        .alignment(Alignment::Justify)
        .build()
        .expect("valid closed-expansion paragraph");
    let layout = compose_ok!(&paragraph, &Style::jlreq_2020());

    assert_eq!(layout.lines()[0].inline_extent().units(), 1_500);
}

#[test]
fn japanese_latin_expansion_ceiling_changes_the_stage_distribution() {
    let compose_with = |ceiling| {
        let text = ShapedText::new(
            "日A日日末",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..4, jlreq_core::InlineExtent::from_units(400))
                    .with_size(Size::square(400).expect("positive Western size"))
                    .with_frame(Frame::Proportional),
                Cluster::new(4..7, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(7..10, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(10..13, jlreq_core::InlineExtent::from_units(1_000)),
            ],
        )
        .expect("valid mixed-size expansion fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_100))
            .breaks([Break::mandatory(10)])
            .alignment(Alignment::Justify)
            .build()
            .expect("valid mixed-size expansion paragraph");
        let style = Style::builder()
            .japanese_latin_expansion_ceiling(ceiling)
            .build()
            .expect("consistent expansion style");
        compose_ok!(&paragraph, &style)
    };

    let half = compose_with(JapaneseLatinExpansionCeiling::HalfEm);
    assert_eq!(half.lines()[0].clusters()[1].inline().units(), 1_350);

    let third = compose_with(JapaneseLatinExpansionCeiling::ThirdEm);
    assert_eq!(third.lines()[0].clusters()[1].inline().units(), 1_334);

    let rigid = compose_with(JapaneseLatinExpansionCeiling::Rigid);
    assert_eq!(rigid.lines()[0].clusters()[1].inline().units(), 1_250);
}

#[test]
fn expansion_order_opens_the_space_between_two_western_characters_or_leaves_it() {
    let fixture = || {
        let text = ShapedText::new(
            "日AB末",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [
                Cluster::new(0..3, jlreq_core::InlineExtent::from_units(1_000)),
                Cluster::new(3..4, jlreq_core::InlineExtent::from_units(500))
                    .with_size(Size::square(1_000).expect("positive Western size"))
                    .with_frame(Frame::Proportional),
                Cluster::new(4..5, jlreq_core::InlineExtent::from_units(500))
                    .with_size(Size::square(1_000).expect("positive Western size"))
                    .with_frame(Frame::Proportional),
                Cluster::new(5..8, jlreq_core::InlineExtent::from_units(1_000))
                    .with_frame(Frame::FullEm),
            ],
        )
        .expect("valid Western pair fixture");
        Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .breaks([Break::mandatory(5)])
            .alignment(Alignment::Justify)
            .build()
            .expect("valid Western pair paragraph")
    };
    let places = |style: &Style| {
        let paragraph = fixture();
        let layout = compose_ok!(&paragraph, style);
        let line = &layout.lines()[0];
        (
            line.clusters()
                .iter()
                .map(|placement| placement.inline().units())
                .collect::<Vec<_>>(),
            line.inline_extent().units(),
        )
    };

    let jis = places(
        &Style::builder()
            .expansion_order(ExpansionOrder::Jis)
            .build()
            .expect("consistent expansion style"),
    );

    assert_eq!(jis, places(&Style::default()));

    let implementation = places(
        &Style::builder()
            .expansion_order(ExpansionOrder::Implementation)
            .build()
            .expect("consistent expansion style"),
    );
    assert_ne!(
        jis.0, implementation.0,
        "the two answers of `adjustment.expansion_order` must not be the same answer"
    );

    assert_eq!(jis, (vec![0, 3_000, 3_500], 4_000));

    assert_eq!(implementation, (vec![0, 2_250, 3_500], 4_000));
}

#[test]
fn western_word_space_expands_to_half_an_em_at_the_first_stage() {
    let text = ShapedText::new(
        "A B末",
        Size::square(1_000).expect("positive size"),
        Frame::Proportional,
        [
            Cluster::new(0..1, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(1..2, jlreq_core::InlineExtent::from_units(333)),
            Cluster::new(2..3, jlreq_core::InlineExtent::from_units(1_000)),
            Cluster::new(3..6, jlreq_core::InlineExtent::from_units(1_000))
                .with_frame(Frame::FullEm),
        ],
    )
    .expect("valid Western expansion fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(2_500))
        .breaks([Break::mandatory(3)])
        .alignment(Alignment::Justify)
        .build()
        .expect("valid Western expansion paragraph");
    let layout = compose_ok!(&paragraph, &Style::jlreq_2020());

    assert_eq!(layout.lines()[0].clusters()[1].inline().units(), 1_000);
    assert_eq!(layout.lines()[0].clusters()[2].inline().units(), 1_500);
}

#[test]
fn page_search_composes_for_the_available_strip_and_can_leave_a_column_early() {
    use jlreq_core::{InlineExtent, PageGrid, PagePlan};
    let cell = InlineExtent::from_units;
    let grid = PageGrid::of_cells(1_000, 4, 3, 1).expect("one column");
    let plan = PagePlan::new(grid)
        .with_measure(0, 1..3, cell(2_000))
        .expect("two half lines");
    let text = shaped("あいうえおかきく", Frame::FullEm, 1_000).expect("eight clusters");
    let paragraph = Paragraph::builder(text, cell(4_000))
        .breaks((3..24).step_by(3).map(Break::allowed))
        .build()
        .expect("every seam");
    let mut composer = Composer::new();
    let laid = composer
        .compose_pages(&paragraph, &Style::default(), &plan)
        .expect("wrap both lines");
    let ranges = laid
        .layout()
        .lines()
        .iter()
        .map(jlreq_core::Line::range)
        .collect::<Vec<_>>();
    assert_eq!(ranges, [0..12, 12..18, 18..24]);
    assert_eq!(laid.measures(), [cell(4_000), cell(2_000), cell(2_000)]);
    let cells = laid
        .positions()
        .iter()
        .map(|p| (p.page(), p.origin().coordinates()))
        .collect::<Vec<_>>();
    assert_eq!(cells, [(1, (0, 0)), (1, (0, 1_000)), (1, (0, 2_000))]);
    assert_eq!(laid.layout().diagnostics(), []);
    let restricted = Paragraph::builder(paragraph.text().clone(), cell(4_000))
        .breaks([Break::allowed(12)])
        .build()
        .expect("one seam");
    let early = composer
        .compose_pages(&restricted, &Style::default(), &plan)
        .expect("early column break");
    assert_eq!(early.layout().lines().len(), 2);
    assert_eq!(early.measures(), [cell(4_000); 2]);
    assert_eq!(early.positions()[1].page(), 2);
    assert_eq!(early.positions()[1].origin().coordinates(), (0, 0));
    assert_eq!(early.layout().diagnostics(), []);
}

#[test]
fn page_search_pays_for_widows_only_after_comparing_the_line_cost() {
    use jlreq_core::{InlineExtent, PageGrid, PagePlan};
    let plan = PagePlan::new(PageGrid::of_cells(1_000, 2, 3, 2).expect("two columns"))
        .with_orphan(2)
        .with_widow(2);
    let text = shaped("あいうえおかきく", Frame::FullEm, 1_000).expect("eight");
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(2_000))
        .breaks((3..24).step_by(3).map(Break::allowed))
        .build()
        .expect("paragraph");
    let mut composer = Composer::new();
    let laid = composer
        .compose_pages(&paragraph, &Style::default(), &plan)
        .expect("two rows per column");
    let origin = laid
        .positions()
        .iter()
        .map(|p| p.origin().coordinates())
        .collect::<Vec<_>>();
    assert_eq!(origin, [(0, 0), (0, 1_000), (2_000, 0), (2_000, 1_000)]);
    let work = composer.search_transitions();
    assert!(work > 1);
    composer.set_limits(
        CompositionLimits::default()
            .with_max_search_transitions(work.checked_sub(1).expect("nonzero")),
    );
    let err = composer
        .compose_pages(&paragraph, &Style::default(), &plan)
        .expect_err("no truncated output");
    assert_eq!(err.code(), "compose.transition-limit");
    composer.set_limits(CompositionLimits::default().with_max_search_transitions(work));
    assert_eq!(
        composer
            .compose_pages(&paragraph, &Style::default(), &plan)
            .expect("reusable"),
        laid
    );
}

#[test]
fn page_search_finishes_an_exact_fit_before_more_expensive_prefixes() {
    use jlreq_core::{InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 3, 1).expect("grid");
    let plan = PagePlan::new(grid)
        .with_measure(0, 1..3, InlineExtent::from_units(2_000))
        .expect("wrap");
    let text = shaped(&"あ".repeat(24), Frame::FullEm, 1_000).expect("twenty-four clusters");
    let paragraph = Paragraph::builder(text, grid.line_extent())
        .breaks((3..72).step_by(3).map(Break::allowed))
        .build()
        .expect("legal breaks");
    let limits = CompositionLimits::default().with_max_search_transitions(500);
    let mut composer = Composer::with_limits(limits);
    let result = composer
        .compose_pages(&paragraph, &Style::default(), &plan)
        .expect("an exact path costs fewer than 500 transitions");
    let ranges = result
        .layout()
        .lines()
        .iter()
        .map(jlreq_core::Line::range)
        .collect::<Vec<_>>();
    assert_eq!(
        ranges,
        [0..12, 12..18, 18..24, 24..36, 36..48, 48..60, 60..72]
    );
    assert_eq!(result.positions().last().expect("last").page(), 3);
    assert_eq!(result.layout().diagnostics(), []);
}

#[test]
fn page_search_releases_illustrations_at_their_cluster_and_frees_the_strip() {
    use jlreq_core::{
        BlockExtent, Illustration, IllustrationSide, InlineExtent, PageGrid, PagePlan,
        WrappedIllustration,
    };
    let cell = InlineExtent::from_units;
    let pic =
        Illustration::new(Size::new(cell(1_000), BlockExtent::from_units(2_000)).expect("figure"));
    let grid = PageGrid::of_cells(1_000, 4, 4, 1).expect("four rows");
    for (mode, side, origins, graphic) in [
        (
            WritingMode::HorizontalTb,
            IllustrationSide::InlineStart,
            [(0, 0), (2_000, 1_000), (2_000, 2_000), (0, 3_000)],
            (0, 1_000),
        ),
        (
            WritingMode::HorizontalTb,
            IllustrationSide::InlineEnd,
            [(0, 0), (0, 1_000), (0, 2_000), (0, 3_000)],
            (3_000, 1_000),
        ),
        (
            WritingMode::VerticalRl,
            IllustrationSide::InlineStart,
            [(3_000, 0), (2_000, 2_000), (1_000, 2_000), (0, 0)],
            (1_000, 0),
        ),
        (
            WritingMode::VerticalRl,
            IllustrationSide::InlineEnd,
            [(3_000, 0), (2_000, 0), (1_000, 0), (0, 0)],
            (1_000, 3_000),
        ),
    ] {
        let item = WrappedIllustration::new(pic, side)
            .with_clearance(cell(1_000), 2)
            .expect("half a line");
        let plan = PagePlan::new(grid).with_illustration(12, item);
        let text =
            shaped("あいうえおかきくけこさし", Frame::FullEm, 1_000).expect("twelve clusters");
        let paragraph = Paragraph::builder(text, cell(4_000))
            .breaks((3..36).step_by(3).map(Break::allowed))
            .writing_mode(mode)
            .build()
            .expect("every seam");
        let mut composer = Composer::new();
        let laid = composer
            .compose_pages(&paragraph, &Style::default(), &plan)
            .expect("strip released at byte twelve");
        assert_eq!(
            laid.layout()
                .lines()
                .iter()
                .map(jlreq_core::Line::range)
                .collect::<Vec<_>>(),
            [0..12, 12..18, 18..24, 24..36]
        );
        assert_eq!(
            laid.measures(),
            [cell(4_000), cell(2_000), cell(2_000), cell(4_000)]
        );
        assert_eq!(
            laid.positions()
                .iter()
                .map(|p| p.origin().coordinates())
                .collect::<Vec<_>>(),
            origins
        );
        assert_eq!(
            laid.illustrations()
                .iter()
                .map(|entry| {
                    let at = entry.item;
                    (entry.index, at.page(), at.origin().coordinates())
                })
                .collect::<Vec<_>>(),
            [(0, 1, graphic)]
        );
        assert_eq!(laid.layout().diagnostics(), []);
    }
}

#[test]
fn page_search_stacks_simultaneous_illustrations_and_clears_short_strips() {
    use jlreq_core::{
        Illustration, IllustrationSide, InlineExtent, PageGrid, PagePlan, WrappedIllustration,
    };
    let cell = InlineExtent::from_units;
    let pic = Illustration::new(Size::square(1_000).expect("image"));
    let start = WrappedIllustration::new(pic, IllustrationSide::InlineStart);
    let end = WrappedIllustration::new(pic, IllustrationSide::InlineEnd);
    let grid = PageGrid::of_cells(1_000, 4, 3, 1).expect("grid");
    let plan = PagePlan::new(grid)
        .with_illustration(0, start)
        .with_illustration(0, end);
    let text = shaped("あいうえ", Frame::FullEm, 1_000).expect("text");
    let paragraph = Paragraph::builder(text, cell(4_000))
        .build()
        .expect("one line");
    let mut composer = Composer::new();
    let laid = composer
        .compose_pages(&paragraph, &Style::default(), &plan)
        .expect("two image rows then one text row");
    assert_eq!(
        laid.illustrations()
            .iter()
            .map(|entry| (entry.index, entry.item.origin().coordinates()))
            .collect::<Vec<_>>(),
        [(0, (0, 0)), (1, (3_000, 1_000))]
    );
    assert_eq!(laid.positions()[0].origin().coordinates(), (0, 2_000));
    let wrong = PagePlan::new(grid).with_illustration(1, start);
    let invalid = composer
        .compose_pages(&paragraph, &Style::default(), &wrong)
        .expect_err("inside the first cluster");
    assert_eq!(invalid.code(), "input.invalid-illustration-anchor");
    let crowded = plan.with_illustration(0, end);
    let err = composer
        .compose_pages(&paragraph, &Style::default(), &crowded)
        .expect_err("no room for the reference");
    assert_eq!(err.code(), "layout.line-does-not-fit");
}

#[test]
fn page_sequence_saves_a_better_slot_for_the_following_paragraph() {
    use jlreq_core::{InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1000, 4, 2, 1).expect("two slots");
    let cell = InlineExtent::from_units;
    let plan = PagePlan::new(grid)
        .with_measure(1, 0..1, cell(3_000))
        .expect("narrow start");
    let paragraphs = ["あいうえ", "かきく", "さし"].map(|source| {
        let text = shaped(source, Frame::FullEm, 1_000).expect("text");
        Paragraph::builder(text, cell(4_000))
            .build()
            .expect("one line")
    });
    let style = Style::default();
    let input = paragraphs.each_ref().map(|p| (p, &style));
    let mut composer = Composer::new();
    let pair = composer
        .compose_page_sequence(&input[..2], &plan)
        .expect("two paragraphs");
    assert_eq!(pair[1].positions()[0].page(), 2);
    assert_eq!(pair[1].measures(), [cell(3_000)]);
    let whole = composer
        .compose_page_sequence(&input, &plan)
        .expect("all paragraphs");
    assert_eq!(whole.len(), 3);
    assert_eq!(whole[1].positions()[0].page(), 1);
    assert_eq!(whole[1].positions()[0].origin().coordinates(), (0, 1_000));
    assert_eq!(whole[1].measures(), [cell(4_000)]);
    assert_eq!(whole[2].positions()[0].page(), 2);
    assert_eq!(whole[2].measures(), [cell(3_000)]);
    for (paragraph, n) in whole.iter().zip([12, 9, 6]) {
        assert_eq!(paragraph.layout().lines()[0].range(), 0..n);
        assert_eq!(paragraph.layout().lines()[0].block_origin().units(), 0);
    }
}

#[test]
fn page_sequence_carries_illustrations_across_paragraphs_and_preserves_source_identity() {
    use jlreq_core::{
        BlockExtent, Illustration, IllustrationSide, InlineExtent, PageGrid, PagePlan,
        WrappedIllustration,
    };
    let grid = PageGrid::of_cells(1_000, 4, 4, 2).expect("columns");
    let cell = InlineExtent::from_units;
    let style = Style::default();
    let image = Illustration::new(
        Size::new(cell(1000), BlockExtent::from_units(2_000)).expect("two slots"),
    );
    let wrapped = |side| {
        WrappedIllustration::new(image, side)
            .with_clearance(cell(1_000), 2)
            .expect("two cells")
    };
    let plan = PagePlan::new(grid)
        .with_block_illustration(3, 0, wrapped(IllustrationSide::InlineEnd))
        .with_block_illustration(0, 0, wrapped(IllustrationSide::InlineStart));
    let paragraphs = ["あい", "", "うえ", "かきくけ", "さしすせ"].map(|source| {
        let text = shaped(source, Frame::FullEm, 1_000).expect("text");
        Paragraph::builder(text, cell(4_000))
            .breaks((3..source.len()).step_by(3).map(Break::allowed))
            .build()
            .expect("paragraph")
    });
    let input = paragraphs.each_ref().map(|p| (p, &style));
    let mut composer = Composer::new();
    let laid = composer
        .compose_page_sequence(&input, &plan)
        .expect("illustrations at separate source starts");
    assert_eq!(laid.len(), 5);
    assert_eq!(laid[0].illustrations()[0].index, 1);
    assert_eq!(laid[0].positions()[0].origin().coordinates(), (2_000, 0));
    assert_eq!(laid[1].layout().lines(), []);
    assert_eq!(laid[2].measures(), [cell(2_000)]);
    assert_eq!(
        laid[2].positions()[0].origin().coordinates(),
        (2_000, 1_000)
    );
    assert_eq!(laid[2].illustrations(), []);
    assert_eq!(laid[3].illustrations()[0].index, 0);
    assert_eq!(
        laid[3].illustrations()[0].item.origin().coordinates(),
        (3_000, 2_000)
    );
    assert_eq!(laid[3].measures(), [cell(2_000); 2]);
    assert_eq!(laid[4].positions()[0].column(), 1);
    let err = composer
        .compose_page_sequence(&input[..3], &plan)
        .expect_err("unknown block");
    assert_eq!(err.code(), "input.invalid-illustration-anchor");
}

#[test]
fn page_sequence_reserves_one_heading_span_for_every_candidate_in_the_group() {
    use jlreq_core::{BlockHeading, HeadingStart, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 4, 1).expect("one column");
    let heading = BlockHeading::new(3).expect("three lines");
    let style = Style::default();
    let mut composer = Composer::new();
    for mode in WritingMode::ALL {
        let [one, title] = ["日", "一二三四"].map(|s| {
            Paragraph::builder(
                shaped(s, Frame::FullEm, 1_000).expect("text"),
                InlineExtent::from_units(4_000),
            )
            .writing_mode(mode)
            .breaks((s.len() > 3).then_some(Break::mandatory(6)))
            .build()
            .expect("lines")
        });
        let plan = PagePlan::new(grid)
            .with_heading(1, heading)
            .expect("heading");
        let blocks = [(&one, &style), (&title, &style), (&one, &style)];
        let pages = composer
            .compose_page_sequence(&blocks, &plan)
            .expect("complete");
        let positions = pages[1].positions();
        assert_eq!(positions.len(), 2);
        assert_eq!(positions[0].page(), 2);
        assert_eq!(positions[1].page(), 2);
        assert_eq!(pages[2].positions()[0].page(), 2);
        let coords = positions
            .iter()
            .map(|p| p.origin().coordinates())
            .collect::<Vec<_>>();
        if mode == WritingMode::VerticalRl {
            assert_eq!(coords, [(2_500, 0), (1_500, 0)]);
        } else {
            assert_eq!(coords, [(0, 500), (0, 1_500)]);
        }
        let forced = PagePlan::new(grid)
            .with_heading(1, heading.with_start(HeadingStart::Recto))
            .expect("recto");
        assert_eq!(
            composer
                .compose_page_sequence(&blocks, &forced)
                .expect("blank verso")[1]
                .positions()[0]
                .page(),
            3
        );
        let small = PagePlan::new(grid)
            .with_heading(1, BlockHeading::new(1).expect("short"))
            .expect("plan");
        assert_eq!(
            composer
                .compose_page_sequence(&blocks, &small)
                .expect_err("no split"),
            jlreq_core::PageError::NoPlacement
        );
        assert_eq!(
            plan.clone()
                .with_heading(1, heading)
                .expect_err("duplicate span")
                .code(),
            InputErrorCode::CrossingConstructs
        );
        assert_eq!(
            composer
                .compose_page_sequence(&blocks[..1], &plan)
                .expect_err("unknown paragraph"),
            jlreq_core::PageError::NoPlacement
        );
    }
}

#[test]
fn page_sequence_considers_line_breaks_before_dismissing_a_heading() {
    use jlreq_core::{BlockHeading, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 4, 1).expect("one column");
    let measure = InlineExtent::from_units;
    let body = Paragraph::builder(
        shaped("日", Frame::FullEm, 1_000).expect("text"),
        measure(4_000),
    )
    .build()
    .expect("line");
    let title = Paragraph::builder(
        shaped("あいうえ", Frame::FullEm, 1_000).expect("text"),
        measure(4_000),
    )
    .breaks([Break::allowed(6)])
    .build()
    .expect("two choices");
    let plan = PagePlan::new(grid)
        .with_heading(1, BlockHeading::new(1).expect("one slot"))
        .expect("heading")
        .with_measure(0, 1..2, measure(2_000))
        .expect("occupied margin");
    let style = Style::default();
    let laid = Composer::new()
        .compose_page_sequence(&[(&body, &style), (&title, &style), (&body, &style)], &plan)
        .expect("heading moves as a unit");
    assert_eq!(laid[1].positions().len(), 1);
    assert_eq!(laid[1].positions()[0].page(), 2);
    assert_eq!(laid[1].measures(), [measure(4_000)]);
    assert_eq!(laid[2].positions()[0].origin().coordinates(), (0, 1_000));
}

#[test]
fn page_sequence_reserves_a_note_before_choosing_the_next_paragraph_measure() {
    use jlreq_core::{BlockExtent, FootnotePlacement, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 4, 2).expect("grid");
    let em = InlineExtent::from_units;
    let style = Style::default();
    let line = Paragraph::builder(shaped("日", Frame::FullEm, 1_000).expect("text"), em(4_000))
        .build()
        .expect("line");
    let paragraphs = [(&line, &style); 3];
    let mut missing = (0..paragraphs.len())
        .flat_map(|mark| (664..=666).map(move |depth| (mark, depth)))
        .collect::<std::collections::BTreeSet<_>>();
    for (mark, depth) in [664, 665, 666]
        .into_iter()
        .flat_map(|d| [(0, d), (1, d), (2, d)])
    {
        let plan = PagePlan::new(grid)
            .with_footnote(mark, 0, &[(em(700), BlockExtent::from_units(depth))])
            .expect("one footnote");
        let pages = Composer::new()
            .compose_page_sequence(&paragraphs, &plan)
            .expect("which column");
        let rule_top = 4_000 - depth - (depth + 1) / 2 - 2;
        let overflows = rule_top < 3_000;
        let body_column = i32::from(overflows && mark < 2);
        let note_column = i32::from(overflows && mark == 2);
        assert_eq!(
            pages[2].positions()[0].column(),
            body_column,
            "{mark} {depth}"
        );
        let [
            Registered {
                index: 0,
                item:
                    FootnotePlacement::Note {
                        index: 0,
                        position,
                        rule: Some(rule),
                    },
            },
        ] = pages[mark].footnotes()
        else {
            panic!("one note and its rule")
        };
        assert_eq!(
            (position.page(), position.column()),
            (1, note_column),
            "{mark} {depth}"
        );
        let left = note_column * 4_000;
        assert_eq!(position.origin().coordinates(), (left + 500, 4_000 - depth));
        assert_eq!(rule.coordinates(), (left, rule_top));
        assert_eq!(
            pages
                .iter()
                .flat_map(jlreq_core::PageLayout::footnotes)
                .count(),
            1
        );
        let (_, top) = position.origin().coordinates();
        let key = (mark, 4_000_i32.checked_sub(top).expect("inside column"));
        assert!(missing.remove(&key), "unexpected footnote {key:?}");
    }
    assert!(missing.is_empty(), "unchecked footnotes {missing:?}");
}

#[test]
fn page_sequence_places_continuations_before_later_marks_and_assigns_one_rule() {
    use jlreq_core::{BlockExtent, FootnotePlacement, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 4, 1).expect("grid");
    let em = InlineExtent::from_units;
    let style = Style::default();
    let note = (em(500), BlockExtent::from_units(666));
    let line = Paragraph::builder(shaped("日", Frame::FullEm, 1_000).expect("text"), em(4_000))
        .build()
        .expect("one");
    let plan = PagePlan::new(grid)
        .with_footnote(1, 0, &[note])
        .expect("later note")
        .with_footnote(0, 0, &[note; 4])
        .expect("four rows");
    let docs = Composer::new()
        .compose_page_sequence(&[(&line, &style); 2], &plan)
        .expect("two pages");
    assert_eq!(docs[1].positions()[0].page(), 2);
    let notes = docs
        .iter()
        .flat_map(jlreq_core::PageLayout::footnotes)
        .map(|entry| {
            let FootnotePlacement::Note {
                position,
                index,
                rule,
            } = entry.item
            else {
                panic!("note row")
            };
            (
                entry.index,
                index,
                position.page(),
                position.origin().coordinates().1,
                rule.is_some(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        notes,
        [
            (1, 0, 1, 1336, true),
            (1, 1, 1, 2335, false),
            (1, 2, 1, 3334, false),
            (1, 3, 2, 2335, true),
            (0, 0, 2, 3334, false)
        ]
    );
    let bad = PagePlan::new(grid)
        .with_footnote(0, 1, &[note])
        .expect("defer the anchor check");
    assert_eq!(
        Composer::new()
            .compose_pages(&line, &style, &bad)
            .expect_err("partial cluster")
            .code(),
        "input.invalid-footnote-anchor"
    );
}

#[test]
fn page_sequence_prices_the_body_break_forced_by_a_continuing_footnote() {
    use jlreq_core::{BlockExtent, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 4, 1).expect("grid");
    let em = InlineExtent::from_units;
    let style = Style::default();
    let first = Paragraph::builder(shaped("日", Frame::FullEm, 1_000).expect("text"), em(4_000))
        .build()
        .expect("one line");
    let pair = Paragraph::builder(
        shaped("月火", Frame::FullEm, 1_000).expect("text"),
        em(4_000),
    )
    .breaks([Break::mandatory(3)])
    .build()
    .expect("two lines");
    let input = [
        (&first, &style),
        (&first, &style),
        (&first, &style),
        (&pair, &style),
    ];
    for (head, tail, expected) in [
        (1, 1, [1, 2]),
        (2, 1, [2, 2]),
        (1, 2, [2, 2]),
        (2, 2, [2, 2]),
    ] {
        let plan = PagePlan::new(grid)
            .with_orphan(head)
            .with_widow(tail)
            .with_footnote(3, 0, &[(em(500), BlockExtent::from_units(500))])
            .expect("note");
        let docs = Composer::new()
            .compose_page_sequence(&input, &plan)
            .expect("body pages");
        assert_eq!(
            docs[3]
                .positions()
                .iter()
                .map(|p| p.page())
                .collect::<Vec<_>>(),
            expected,
            "minima {head} and {tail}"
        );
    }
}

#[test]
fn page_sequence_reserves_the_table_caption_header_and_first_row_after_notes() {
    use jlreq_core::{BlockExtent, DividableTable, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 3, 1).expect("grid");
    let inline = InlineExtent::from_units;
    let depth = BlockExtent::from_units;
    let style = Style::default();
    let line = Paragraph::builder(
        shaped("本", Frame::FullEm, 1_000).expect("text"),
        inline(4_000),
    )
    .build()
    .expect("body");
    let rows = [depth(800); 4];
    let title = [depth(200)];
    let table = DividableTable::new(inline(2_000), &rows)
        .with_caption(&title)
        .with_header(&title);
    for (note, expected) in [
        (None, [(1, 0..2, true, 2_000), (2, 2..4, false, 1_800)]),
        (Some(532), [(1, 0..1, true, 1_200), (2, 1..4, false, 2_600)]),
        (Some(533), [(2, 0..3, true, 2_800), (3, 3..4, false, 1_000)]),
    ] {
        let mut plan = PagePlan::new(grid).with_table(0, 0, table);
        if let Some(d) = note {
            plan = plan
                .with_footnote(0, 0, &[(inline(500), depth(d))])
                .expect("note");
        }
        let result = Composer::new()
            .compose_pages(&line, &style, &plan)
            .expect("whole table");
        let parts = result
            .tables()
            .iter()
            .map(|entry| {
                let part = &entry.item;
                assert_eq!(entry.index, 0);
                assert!(part.has_header());
                (
                    part.position().page(),
                    part.rows(),
                    part.has_caption(),
                    part.depth().units(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(parts, expected);
    }
    let invalid = PagePlan::new(grid).with_table(0, 3, table);
    assert_eq!(
        Composer::new()
            .compose_pages(&line, &style, &invalid)
            .expect_err("outside")
            .code(),
        "input.invalid-table-anchor"
    );
    let huge =
        PagePlan::new(grid).with_table(0, 0, DividableTable::new(inline(500), &[depth(3001)]));
    assert_eq!(
        Composer::new()
            .compose_pages(&line, &style, &huge)
            .expect_err("no progress")
            .code(),
        "layout.table-does-not-fit"
    );
}

#[test]
fn page_sequence_reports_a_blocked_continuation_as_a_table_failure() {
    use jlreq_core::{BlockExtent, DividableTable, InlineExtent, PageError, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 4, 1).expect("grid");
    let width = InlineExtent::from_units(4_000);
    let depth = BlockExtent::from_units;
    let line = Paragraph::builder(shaped("本", Frame::FullEm, 1_000).expect("text"), width)
        .build()
        .expect("body");
    let rows = [depth(500), depth(3_700)];
    let header = [depth(500)];
    let table = DividableTable::new(width, &rows).with_header(&header);
    let plan = PagePlan::new(grid).with_table(0, 0, table);
    let style = Style::default();
    let mut composer = Composer::new();
    let failure = composer
        .compose_pages(&line, &style, &plan)
        .expect_err("no room for the second row with a header");
    assert_eq!(failure, PageError::TableDoesNotFit);
    assert_eq!(composer.unplaced_paragraph(), Some(0));
    composer
        .compose_pages(&line, &style, &PagePlan::new(grid))
        .expect("fresh search");
    assert_eq!(composer.unplaced_paragraph(), None);
}

#[test]
fn page_sequence_preserves_the_anchor_when_a_relative_picture_moves_text() {
    use jlreq_core::{
        BlockExtent, Illustration, IllustrationPosition, InlineExtent, PageGrid, PagePlan,
    };
    let cell = InlineExtent::from_units;
    let grid = PageGrid::of_cells(1_000, 4, 10, 2).expect("grid");
    let style = Style::default();
    for mode in WritingMode::ALL {
        let line = Paragraph::builder(
            shaped("語", Frame::FullEm, 1_000).expect("text"),
            cell(4_000),
        )
        .writing_mode(mode)
        .build()
        .expect("paragraph");
        let input = [(&line, &style); 12];
        for (depth, kind, first_after, horizontal, vertical, edge_y, edge_x) in [
            (
                2_000,
                IllustrationPosition::AfterReference,
                8,
                (1_000, 6_000),
                (2_000, 1_000),
                0,
                9_000,
            ),
            (
                6_000,
                IllustrationPosition::ColumnFoot,
                4,
                (1_000, 4_000),
                (0, 1_000),
                0,
                9_000,
            ),
            (
                6_001,
                IllustrationPosition::NextColumn,
                10,
                (5_000, 0),
                (3_999, 5_000),
                7_000,
                2_000,
            ),
        ] {
            let image = Illustration::new(
                Size::new(cell(2_000), BlockExtent::from_units(depth)).expect("plate"),
            );
            let plan = PagePlan::new(grid).with_relative_illustration(5, 0, image);
            let out = Composer::new()
                .compose_page_sequence(&input, &plan)
                .expect("illustrated sequence");
            let Registered {
                index,
                item: jlreq_core::RelativeIllustration { position, rule },
            } = out[5].relative_illustrations()[0];
            assert_eq!((index, rule), (0, kind));
            let expected = if mode == WritingMode::VerticalRl {
                vertical
            } else {
                horizontal
            };
            assert_eq!(position.origin().coordinates(), expected);
            for (i, block) in out.iter().enumerate() {
                assert_eq!(block.positions().len(), 1);
                assert_eq!(block.relative_illustrations().len(), usize::from(i == 5));
                let at = block.positions()[0];
                assert_eq!(at.page(), 1, "{mode:?} {depth} {i}");
                assert_eq!(at.column(), i32::from(i >= first_after));
            }
            let edge = out[first_after].positions()[0].origin().coordinates();
            let end = if mode == WritingMode::VerticalRl {
                (edge_x, 4_000)
            } else {
                (4_000, edge_y)
            };
            assert_eq!(edge, end);
        }
    }
}

#[test]
fn page_sequence_skips_a_booked_column_for_a_forced_heading() {
    use jlreq_core::{
        BlockExtent, BlockHeading, HeadingStart, Illustration, IllustrationPosition, InlineExtent,
        PageGrid, PagePlan,
    };
    let cell = InlineExtent::from_units;
    let text = |s: &str, breaks: Vec<Break>| {
        Paragraph::builder(shaped(s, Frame::FullEm, 1_000).expect("text"), cell(4_000))
            .writing_mode(WritingMode::HorizontalTb)
            .breaks(breaks)
            .build()
            .expect("paragraph")
    };
    let lines = text(
        "一二三四",
        vec![
            Break::mandatory(3),
            Break::mandatory(6),
            Break::mandatory(9),
        ],
    );
    let title = text("題", vec![]);
    let style = Style::default();
    let grid = PageGrid::of_cells(1_000, 4, 6, 1).expect("grid");
    let picture =
        Illustration::new(Size::new(cell(2_000), BlockExtent::from_units(6_000)).expect("plate"));
    for (boundary, leaf) in [
        (HeadingStart::Page, 3),
        (HeadingStart::Column, 3),
        (HeadingStart::Verso, 4),
    ] {
        let heading = BlockHeading::new(2)
            .expect("two lines")
            .with_start(boundary);
        let plan = PagePlan::new(grid)
            .with_heading(1, heading)
            .expect("heading")
            .with_relative_illustration(0, 9, picture);
        let pages = Composer::new()
            .compose_page_sequence(
                &[(&lines, &style), (&title, &style), (&title, &style)],
                &plan,
            )
            .expect("skip occupied pages");
        assert!(pages[0].positions().iter().all(|p| p.page() == 1));
        let reserved = pages[0].relative_illustrations()[0];
        assert_eq!(reserved.index, 0);
        assert_eq!(reserved.item.rule, IllustrationPosition::NextColumn);
        assert_eq!(reserved.item.position.page(), 2);
        assert_eq!(reserved.item.position.column(), 0);
        assert_eq!(pages[1].positions()[0].page(), leaf);
        assert_eq!(pages[2].positions()[0].page(), leaf);
    }
}

#[test]
fn page_sequence_reports_the_reachable_failure_before_an_unpaired_heading() {
    use jlreq_core::{
        BlockExtent, DividableTable, InlineExtent, InlineHeading, PageError, PageGrid, PagePlan,
    };
    let grid = PageGrid::of_cells(1_000, 4, 4, 1).expect("grid");
    let width = InlineExtent::from_units(4_000);
    let line = Paragraph::builder(shaped("本", Frame::FullEm, 1_000).expect("text"), width)
        .build()
        .expect("body");
    let style = Style::default();
    let blocks = [(&line, &style), (&line, &style)];
    let depth = BlockExtent::from_units;
    let rows = [depth(500), depth(3_700)];
    let header = [depth(500)];
    let table = DividableTable::new(width, &rows).with_header(&header);
    let mut composer = Composer::new();
    for title in [InlineHeading::run_in(), InlineHeading::cut_in()] {
        let plan = PagePlan::new(grid)
            .with_inline_heading(1, title)
            .expect("title");
        let blocked = plan.clone().with_table(0, 0, table);
        assert_eq!(
            composer
                .compose_page_sequence(&blocks, &blocked)
                .expect_err("blocked row"),
            PageError::TableDoesNotFit
        );
        assert_eq!(composer.unplaced_paragraph(), Some(0));
        assert_eq!(composer.unplaced_table(), Some(0));
        for sources in [&blocks[..], &blocks[..1], &blocks[..0]] {
            assert_eq!(
                composer
                    .compose_page_sequence(sources, &plan)
                    .expect_err("missing body"),
                PageError::NoPlacement
            );
            assert_eq!(composer.unplaced_paragraph(), Some(1));
            assert_eq!(composer.unplaced_table(), None);
        }
    }
}

#[test]
fn page_sequence_keeps_run_in_headings_with_text_at_the_column_foot() {
    use jlreq_core::{BlockHeading, InlineExtent, InlineHeading, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 2, 1).expect("two lines");
    let style = Style::default();
    let mut composer = Composer::new();
    let default = InlineHeading::run_in();
    let plan = PagePlan::new(grid)
        .with_inline_heading(1, default)
        .expect("heading");
    for mode in WritingMode::ALL {
        let extent = InlineExtent::from_units;
        let [one, title, body, wide] = ["日", "題目", "一二三四五", "第一章"].map(|s| {
            Paragraph::builder(
                shaped(s, Frame::FullEm, 1_000).expect("text"),
                extent(4_000),
            )
            .writing_mode(mode)
            .breaks((s.len() > 9).then_some(Break::mandatory(3)))
            .build()
            .expect("paragraph")
        });
        let blocks = [(&one, &style), (&title, &style), (&body, &style)];
        let pages = composer
            .compose_page_sequence(&blocks, &plan)
            .expect("last slot");
        assert_eq!(pages[1].positions()[0].page(), 1);
        assert_eq!(pages[2].positions()[0].page(), 1);
        assert_eq!(pages[2].positions()[1].page(), 2);
        assert_eq!(pages[2].measures(), [extent(1_000), extent(4_000)]);
        let start = pages[1].positions()[0].origin().coordinates();
        let after = pages[2].positions()[0].origin().coordinates();
        let pair = if mode == WritingMode::VerticalRl {
            ((0, 0), (0, 3_000))
        } else {
            ((0, 1_000), (3_000, 1_000))
        };
        assert_eq!((start, after), pair);
        composer
            .compose_page_sequence(&blocks[..2], &plan)
            .expect_err("missing body");
        let long = [(&one, &style), (&wide, &style), (&one, &style)];
        composer
            .compose_page_sequence(&long, &plan)
            .expect_err("no room for text");
        let flush = default.with_gap(extent(0)).expect("no gap");
        let compact = PagePlan::new(grid)
            .with_inline_heading(1, flush)
            .expect("flush");
        assert_eq!(
            composer
                .compose_page_sequence(&long, &compact)
                .expect("four cells")[2]
                .measures(),
            [extent(1_000)]
        );
    }
    default
        .with_gap(InlineExtent::from_units(-1))
        .expect_err("negative gap");
    plan.clone()
        .with_heading(1, BlockHeading::new(2).expect("two slots"))
        .expect_err("block heading collision");
    plan.with_inline_heading(1, default)
        .expect_err("duplicate heading");
}

#[test]
fn page_sequence_centers_cut_in_rows_and_restores_the_full_measure() {
    use jlreq_core::{BlockExtent, InlineExtent, InlineHeading, PageGrid, PagePlan};
    let cell = InlineExtent::from_units;
    let grid = PageGrid::of_cells(18, 14, 4, 1)
        .expect("four lines")
        .with_gaps(BlockExtent::from_units(8), cell(0))
        .expect("spacing");
    let plan = PagePlan::new(grid)
        .with_inline_heading(0, InlineHeading::cut_in())
        .expect("cut-in");
    let style = Style::default();
    for mode in WritingMode::ALL {
        let paragraph = |count, em, title| {
            let s = "文".repeat(count);
            let clusters = text_support::characters(&s).map(|(r, _)| Cluster::new(r, cell(em)));
            let text =
                ShapedText::new(&s, Size::square(em).expect("type"), Frame::FullEm, clusters)
                    .expect("text");
            Paragraph::builder(text, cell(252))
                .writing_mode(mode)
                .breaks(s.char_indices().skip(1).map(|(i, _)| {
                    if title {
                        Break::allowed(i)
                    } else {
                        Break::mandatory(i)
                    }
                }))
                .build()
                .expect("paragraph")
        };
        let body = paragraph(4, 18, false);
        for (n, ends, starts, occupied, slots) in [
            (5, vec![15], vec![14], 108, 2),
            (6, vec![18], vec![14], 126, 2),
            (7, vec![12, 21], vec![17, 37], 108, 3),
            (11, vec![18, 33], vec![17, 37], 126, 3),
            (20, vec![30, 60], vec![17, 37], 198, 3),
            (21, vec![21, 42, 63], vec![7, 27, 47], 144, 3),
            (22, vec![24, 48, 66], vec![7, 27, 47], 162, 3),
        ] {
            let head = paragraph(n, 16, true);
            let pages = Composer::new()
                .compose_page_sequence(&[(&head, &style), (&body, &style)], &plan)
                .expect("body shares the occupied rows");
            assert_eq!(
                pages[0]
                    .layout()
                    .lines()
                    .iter()
                    .map(|line| line.range().end)
                    .collect::<Vec<_>>(),
                ends
            );
            let vertical = mode == WritingMode::VerticalRl;
            let origins = pages[0]
                .positions()
                .iter()
                .map(|p| p.origin().coordinates())
                .collect::<Vec<_>>();
            let expected = starts
                .into_iter()
                .map(|start| {
                    if vertical {
                        (80 - start, 9)
                    } else {
                        (9, start)
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(origins, expected);
            for (i, p) in pages[1].positions().iter().enumerate() {
                let inset = if i < slots { occupied } else { 0 };
                let (x, y) = p.origin().coordinates();
                assert_eq!(p.page(), 1);
                assert_eq!(if vertical { y } else { x }, inset);
                assert_eq!(pages[1].measures()[i], cell(252 - inset));
            }
        }
    }
}

#[test]
fn page_sequence_keeps_the_cut_in_on_one_page_and_allows_a_compact_foot() {
    use jlreq_core::{BlockExtent, InlineExtent, InlineHeading, PageGrid, PagePlan};
    let cell = InlineExtent::from_units;
    let grid = PageGrid::of_cells(1_000, 14, 4, 1)
        .expect("page")
        .with_gaps(BlockExtent::from_units(500), cell(0))
        .expect("spacing");
    let text = |s: &str| {
        Paragraph::builder(shaped(s, Frame::FullEm, 1_000).expect("text"), cell(14_000))
            .writing_mode(WritingMode::HorizontalTb)
    };
    let head = text("一二三四五六七")
        .breaks([Break::allowed(12)])
        .build()
        .expect("two lines");
    let body = text("甲乙")
        .breaks([Break::mandatory(3)])
        .build()
        .expect("two body lines");
    let style = Style::default();
    let blocks = [(&body, &style), (&head, &style), (&body, &style)];
    let cut = InlineHeading::cut_in();
    let plan = |title| {
        PagePlan::new(grid)
            .with_inline_heading(1, title)
            .expect("cut-in")
    };
    let mut composer = Composer::new();
    let standard = composer
        .compose_page_sequence(&blocks, &plan(cut))
        .expect("next page");
    assert_eq!(standard[1].positions()[0].page(), 2);
    assert_eq!(standard[1].positions()[1].page(), 2);
    assert_eq!(standard[2].positions()[0].page(), 2);
    let compact = cut.with_compact_foot().expect("two rows at the foot");
    let tight = composer
        .compose_page_sequence(&blocks, &plan(compact))
        .expect("same page");
    assert_eq!(tight[1].positions()[0].page(), 1);
    assert_eq!(tight[1].positions()[1].page(), 1);
    assert_eq!(tight[1].positions()[0].origin().coordinates(), (500, 3_125));
    assert_eq!(tight[1].positions()[1].origin().coordinates(), (500, 4_375));
    assert_eq!(tight[2].measures(), [cell(8_000), cell(8_000)]);
    assert_eq!(
        tight[2].positions()[1].origin().coordinates(),
        (6_000, 4_500)
    );
    let loose = compact
        .with_cut_in_spacing(cell(0), BlockExtent::from_units(501))
        .expect("explicit spacing");
    let next = composer
        .compose_page_sequence(&blocks, &plan(loose))
        .expect("too tall for two");
    assert_eq!(next[1].positions()[0].page(), 2);
    assert_eq!(next[1].positions()[0].origin().coordinates(), (0, 749));
    assert_eq!(next[2].measures(), [cell(9_000), cell(9_000)]);
    cut.with_cut_in_spacing(cell(-1), BlockExtent::zero())
        .expect_err("negative indent");
    cut.with_cut_in_spacing(cell(0), BlockExtent::from_units(-1))
        .expect_err("negative line gap");
    InlineHeading::run_in()
        .with_compact_foot()
        .expect_err("run-in");
}

fn spanning_sample(
    mode: WritingMode,
    n: usize,
    boundary: fn(usize) -> Break,
) -> Result<Paragraph, jlreq_core::InputError> {
    let text = "日".repeat(n);
    Paragraph::builder(
        shaped(&text, Frame::FullEm, 1_000)?,
        jlreq_core::InlineExtent::from_units(4_000),
    )
    .writing_mode(mode)
    .breaks(text.char_indices().skip(1).map(|(i, _)| boundary(i)))
    .build()
}

#[test]
fn a_forced_heading_clears_the_whole_spanning_heading() {
    use jlreq_core::{BlockHeading, HeadingStart, PageGrid, PagePlan, SpanningHeading};
    let grid = PageGrid::of_cells(1_000, 4, 6, 4).expect("four columns");
    let style = Style::default();
    let heading = BlockHeading::new(2).expect("two slots");
    for mode in WritingMode::ALL {
        let title = spanning_sample(mode, 2, Break::allowed).expect("title");
        let body = spanning_sample(mode, 1, Break::allowed).expect("text");
        for (width, page, column) in [(2, 1, 2), (3, 1, 3), (4, 2, 0)] {
            let span = SpanningHeading::new(heading, width).expect("span");
            let plan = PagePlan::new(grid)
                .with_spanning_heading(0, span)
                .expect("spanning heading")
                .with_heading(1, heading.with_start(HeadingStart::Column))
                .expect("column heading");
            let pages = Composer::new()
                .compose_page_sequence(
                    &[(&title, &style), (&title, &style), (&body, &style)],
                    &plan,
                )
                .expect("first unreserved column");
            assert_eq!(pages.len(), 3);
            let start = pages[0].positions()[0];
            assert_eq!((start.page(), start.column()), (1, 0));
            for block in &pages[1..] {
                let at = block.positions()[0];
                assert_eq!((at.page(), at.column()), (page, column), "{mode:?} {width}");
            }
        }
    }
}

/// Figure 228 leaves the missing lines in the last column before the heading.
#[test]
fn page_sequence_turns_text_before_a_spanning_heading_and_resumes_below_it() {
    use jlreq_core::{BlockHeading, InlineExtent, PageGrid, PagePlan, SpanningHeading};
    let grid = PageGrid::of_cells(1_000, 4, 8, 3)
        .expect("three columns")
        .with_gaps(
            jlreq_core::BlockExtent::zero(),
            InlineExtent::from_units(1_000),
        )
        .expect("gutter");
    let title =
        SpanningHeading::new(BlockHeading::new(2).expect("two slots"), 3).expect("all columns");
    let plan = PagePlan::new(grid)
        .with_spanning_heading(1, title)
        .expect("spanning heading");
    let style = Style::default();
    for mode in WritingMode::ALL {
        let front = spanning_sample(mode, 7, Break::mandatory).expect("preceding text");
        let label = spanning_sample(mode, 12, Break::allowed).expect("title");
        let body = spanning_sample(mode, 10, Break::mandatory).expect("body");
        let pages = Composer::new()
            .compose_page_sequence(
                &[(&front, &style), (&label, &style), (&body, &style)],
                &plan,
            )
            .expect("turn back before heading");
        let at = |block: usize| {
            pages[block]
                .positions()
                .iter()
                .map(|p| {
                    let (x, y) = p.origin().coordinates();
                    let slots = if mode == WritingMode::HorizontalTb {
                        y
                    } else {
                        7_000 - x
                    };
                    (p.page(), p.column(), slots)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            at(0),
            [
                (1, 0, 0),
                (1, 0, 1_000),
                (1, 0, 2_000),
                (1, 1, 0),
                (1, 1, 1_000),
                (1, 1, 2_000),
                (1, 2, 0)
            ]
        );
        assert_eq!(at(1), [(1, 0, 3_500)]);
        assert_eq!(pages[1].measures(), [InlineExtent::from_units(14_000)]);
        assert_eq!(
            at(2),
            [
                (1, 0, 5_000),
                (1, 0, 6_000),
                (1, 0, 7_000),
                (1, 1, 5_000),
                (1, 1, 6_000),
                (1, 1, 7_000),
                (1, 2, 5_000),
                (1, 2, 6_000),
                (1, 2, 7_000),
                (2, 0, 0)
            ]
        );
    }
}

#[test]
fn page_sequence_balances_the_previous_page_when_a_full_span_would_end_at_the_foot() {
    use jlreq_core::{BlockHeading, HeadingStart, PageGrid, PagePlan, SpanningHeading};
    let grid = PageGrid::of_cells(1_000, 4, 6, 3).expect("three columns");
    let style = Style::default();
    for mode in WritingMode::ALL {
        let front = spanning_sample(mode, 10, Break::mandatory).expect("body");
        let label = spanning_sample(mode, 2, Break::allowed).expect("label");
        let body = spanning_sample(mode, 1, Break::mandatory).expect("text");
        let blocks = [(&front, &style), (&label, &style), (&body, &style)];
        let balanced_columns = if mode == WritingMode::HorizontalTb {
            [0, 0, 0, 0, 1, 1, 1, 1, 2, 2]
        } else {
            [0, 0, 0, 0, 0, 0, 1, 1, 1, 1]
        };
        let mut checked = std::collections::BTreeSet::new();
        for (width, first, start, page, column) in [
            (3, None, HeadingStart::Auto, 2, 0),
            (3, None, HeadingStart::Page, 2, 0),
            (3, None, HeadingStart::Recto, 3, 0),
            (2, None, HeadingStart::Auto, 1, 1),
            (2, Some(0), HeadingStart::Auto, 2, 0),
            (2, Some(1), HeadingStart::Auto, 1, 1),
            (3, Some(0), HeadingStart::Auto, 2, 0),
        ] {
            let block = BlockHeading::new(2).expect("two slots").with_start(start);
            let mut title = SpanningHeading::new(block, width).expect("spanning heading");
            if let Some(index) = first {
                title = title.with_first_column(index).expect("valid start");
            }
            let plan = PagePlan::new(grid)
                .with_spanning_heading(1, title)
                .expect("title");
            let pages = Composer::new()
                .compose_page_sequence(&blocks, &plan)
                .expect("turn");
            let position = pages[1].positions()[0];
            assert_eq!(
                (position.page(), position.column()),
                (page, column),
                "{mode:?} {title:?}"
            );
            let (x, y) = position.origin().coordinates();
            let offset = if mode == WritingMode::HorizontalTb {
                y
            } else {
                5_000 - x
            };
            assert_eq!(
                offset,
                if page == 1 { 2_500 } else { 500 },
                "{mode:?} {title:?}"
            );
            assert_eq!(
                pages[1].measures(),
                [jlreq_core::InlineExtent::from_units(width * 4_000)]
            );
            assert_eq!(pages[2].positions()[0].page(), page);
            if start == HeadingStart::Auto {
                assert!(checked.insert((title.columns(), title.requested_column())));
            }
            if width == 3 {
                let columns = pages[0]
                    .positions()
                    .iter()
                    .map(|p| p.column())
                    .collect::<Vec<_>>();
                assert_eq!(columns, balanced_columns);
            }
        }
        require_span_starts(checked);
    }
}

fn require_span_starts(mut checked: std::collections::BTreeSet<(i32, Option<i32>)>) {
    for (span, last) in [(2, 1), (3, 0)] {
        for first in std::iter::once(None).chain((0..=last).map(Some)) {
            assert!(
                checked.remove(&(span, first)),
                "unchecked span {span} at {first:?}"
            );
        }
    }
    assert!(checked.is_empty());
}

/// Columns before every possible start cannot affect the next turn.
#[test]
fn page_sequence_forgets_column_breaks_before_the_earliest_possible_span() {
    use jlreq_core::{
        BlockExtent, BlockHeading, InlineExtent, PageGrid, PagePlan, SpanningHeading,
    };
    let grid = PageGrid::of_cells(1_000, 4, 8, 5)
        .expect("five columns")
        .with_gaps(BlockExtent::zero(), InlineExtent::from_units(500))
        .expect("gutter");
    let label =
        SpanningHeading::new(BlockHeading::new(3).expect("three slots"), 3).expect("three columns");
    let plan = PagePlan::new(grid)
        .with_spanning_heading(32, label)
        .expect("title");
    let mode = WritingMode::HorizontalTb;
    let single = spanning_sample(mode, 1, Break::mandatory).expect("body");
    let title = spanning_sample(mode, 15, Break::allowed).expect("label");
    let style = Style::default();
    let mut paragraphs = vec![(&single, &style); 32];
    paragraphs.push((&title, &style));
    paragraphs.push((&single, &style));
    let limits = CompositionLimits::default().with_max_search_transitions(100_000);
    let pages = Composer::with_limits(limits)
        .compose_page_sequence(&paragraphs, &plan)
        .expect("share the occupied columns");
    assert_eq!(pages[32].positions().len(), 2);
    assert_eq!(pages[32].positions()[0].page(), 2);
    assert_eq!(pages[33].positions()[0].origin().coordinates(), (0, 3_000));
}

#[test]
fn page_sequence_aligns_reference_marks_with_the_end_of_their_base() {
    use jlreq_core::{InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 5, 4, 1).expect("one column");
    let style = Style::default();
    let mut composer = Composer::new();
    for mode in WritingMode::ALL {
        for (base, cells, expected, centered) in [
            (0..6, 1, vec![1_600], 800),
            (3..6, 3, vec![800, 1_200, 1_600], 900),
            (0..3, 3, vec![0, 400, 800], -100),
        ] {
            let mark = shaped(&"※".repeat(cells), Frame::FullEm, 400).expect("mark");
            let build = |construct| {
                Paragraph::builder(
                    shaped("日本語", Frame::FullEm, 1_000).expect("word"),
                    InlineExtent::from_units(5_000),
                )
                .constructs([construct])
                .writing_mode(mode)
                .build()
                .expect("marked text")
            };
            let paragraph = build(Construct::reference_mark(base.clone(), mark.clone()));
            let plan = PagePlan::new(grid);
            let page = composer
                .compose_pages(&paragraph, &style, &plan)
                .expect("page");
            assert_eq!(
                page.layout().lines()[0]
                    .attachments()
                    .iter()
                    .map(|part| part.inline().units())
                    .collect::<Vec<_>>(),
                expected
            );
            let text = composer.compose(&paragraph, &style).expect("continuous");
            assert_eq!(text.lines()[0].attachments()[0].inline().units(), centered);
            let script = build(Construct::script(base, mark));
            let script_page = composer
                .compose_pages(&script, &style, &plan)
                .expect("script");
            let script_text = composer
                .compose(&script, &style)
                .expect("continuous script");
            assert_eq!(
                script_page.layout().lines()[0].attachments(),
                script_text.lines()[0].attachments()
            );
        }
    }
}

#[test]
fn page_sequence_keeps_interlinear_annotations_out_of_the_cell_advance() {
    use jlreq_core::{BlockExtent, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 5, 2, 1)
        .expect("two lines")
        .with_gaps(BlockExtent::from_units(500), InlineExtent::zero())
        .expect("line gap");
    let style = Style::default();
    let plan = PagePlan::new(grid);
    let mut composer = Composer::new();
    for mode in WritingMode::ALL {
        let mark = ShapedText::new(
            "※",
            Size::square(400).expect("size"),
            Frame::FullEm,
            [Cluster::new(0..3, InlineExtent::from_units(400))],
        )
        .expect("mark");
        let ruby = Ruby::new(
            RubyKind::Group,
            0..3,
            mark.clone(),
            [RubyRun::new(0..3, 0..3)],
        )
        .expect("group");
        for (construct, depth) in [
            (Construct::reference_mark(0..3, mark.clone()), 400),
            (Construct::emphasis_dots(0..3, '•'), 500),
            (Construct::ruby(ruby), 400),
            (Construct::script(0..3, mark), 400),
        ] {
            let paragraph = Paragraph::builder(
                shaped("日本語", Frame::FullEm, 1_000).expect("body"),
                InlineExtent::from_units(5_000),
            )
            .constructs([construct])
            .writing_mode(mode)
            .build()
            .expect("marked body");
            let blocks = composer
                .compose_page_sequence(&[(&paragraph, &style); 2], &plan)
                .expect("page");
            let position = blocks[1].positions()[0];
            assert_eq!(position.page(), 1);
            assert_eq!(position.interlinear_before().units(), depth);
            assert_eq!(
                position.origin(),
                grid.position(mode, 0, 1).expect("cell").origin()
            );
            let line = &blocks[0].layout().lines()[0];
            assert_eq!(line.block_extent().units(), 1_000 + depth);
            assert_eq!(line.attachments()[0].block().units(), 0);
        }
    }
}

#[test]
fn a_single_page_cell_keeps_both_script_bands_outside_the_body() {
    use jlreq_core::{InlineExtent, PageGrid, PagePlan, ScriptPosition};
    let grid = PageGrid::of_cells(1_000, 5, 1, 1).expect("single line");
    let style = Style::default();
    let mut composer = Composer::new();
    for (mode, direction) in [
        (WritingMode::HorizontalTb, 1),
        (WritingMode::VerticalRl, -1),
    ] {
        let make = |position, range, depth| {
            Construct::script_at(
                range,
                ShapedText::new(
                    "※",
                    Size::square(depth).expect("size"),
                    Frame::FullEm,
                    [Cluster::new(0..3, InlineExtent::from_units(depth))],
                )
                .expect("script"),
                position,
            )
        };
        let paragraph = Paragraph::builder(
            shaped("日本語", Frame::FullEm, 1_000).expect("bases"),
            InlineExtent::from_units(5_000),
        )
        .constructs([
            make(ScriptPosition::Superscript, 0..3, 400),
            make(ScriptPosition::Subscript, 3..6, 300),
        ])
        .writing_mode(mode)
        .build()
        .expect("scripts");
        let continuous = composer.compose(&paragraph, &style).expect("continuous");
        let page = composer
            .compose_pages(&paragraph, &style, &PagePlan::new(grid))
            .expect("one cell");
        let row = page.positions()[0];
        assert_eq!(row.interlinear_before().units(), 400);
        assert_eq!(
            row.origin(),
            grid.position(mode, 0, 0).expect("slot").origin()
        );
        let line = &page.layout().lines()[0];
        assert_eq!(line.block_extent().units(), 1_700);
        assert_eq!(line.attachments(), continuous.lines()[0].attachments());
        assert_eq!(line.attachments()[0].block().units(), 0);
        assert_eq!(line.clusters()[0].block().units(), 400 * direction);
        assert_eq!(line.attachments()[1].block().units(), 1_400 * direction);
    }
}

#[test]
fn page_sequence_sets_a_marked_heading_on_the_body_grid() {
    use jlreq_core::{BlockHeading, InlineExtent, InlineHeading, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 6, 4, 1).expect("page");
    let style = Style::default();
    let mut composer = Composer::new();
    for mode in WritingMode::ALL {
        let build = |text: &str| {
            Paragraph::builder(
                shaped(text, Frame::FullEm, 1_000).expect("text"),
                InlineExtent::from_units(6_000),
            )
            .writing_mode(mode)
        };
        let title = build("章題")
            .constructs([Construct::emphasis_dots(0..6, '・')])
            .build()
            .expect("heading");
        let body = build("本文").build().expect("body");
        for (plan, kind) in [
            PagePlan::new(grid)
                .with_heading(0, BlockHeading::new(1).expect("one slot"))
                .expect("block"),
            PagePlan::new(grid)
                .with_inline_heading(0, InlineHeading::run_in())
                .expect("run-in"),
        ]
        .into_iter()
        .zip(["block heading", "run-in heading"])
        {
            let pages = composer
                .compose_page_sequence(&[(&title, &style), (&body, &style)], &plan)
                .expect(kind);
            let mark = pages[0].positions()[0];
            assert_eq!(
                mark.origin(),
                grid.position(mode, 0, 0).expect("first").origin()
            );
            assert_eq!(mark.interlinear_before().units(), 500);
        }
    }
}

fn endnote_text(
    mode: WritingMode,
    cells: usize,
    size: i32,
) -> Result<Paragraph, jlreq_core::InputError> {
    let text = "注".repeat(cells);
    let clusters = text_support::characters(&text)
        .map(|(r, _)| Cluster::new(r, jlreq_core::InlineExtent::from_units(size)));
    let shaped = ShapedText::new(&text, Size::square(size)?, Frame::FullEm, clusters)?;
    Paragraph::builder(shaped, jlreq_core::InlineExtent::from_units(387))
        .writing_mode(mode)
        .breaks(
            text_support::characters(&text)
                .skip(1)
                .map(|(range, _)| Break::mandatory(range.start)),
        )
        .build()
}

#[test]
fn page_sequence_packs_endnote_lines_and_preserves_the_body_pitch() {
    use jlreq_core::{BlockExtent, Endnote, InlineExtent, PageGrid, PagePlan};
    let style = Style::default();
    let mut composer = Composer::new();
    for mode in WritingMode::ALL {
        let body = endnote_text(mode, 1, 9).expect("body");
        let note = endnote_text(mode, 2, 7).expect("note");
        let blocks = [(&body, &style), (&note, &style), (&body, &style)];
        for (lines, shift) in [(4, 0), (3, 8)] {
            let grid = PageGrid::of_cells(9, 43, lines, 1)
                .expect("grid")
                .with_gaps(BlockExtent::from_units(8), InlineExtent::zero())
                .expect("gap");
            let layout = PagePlan::new(grid)
                .with_endnote(1, Endnote::new())
                .expect("note");
            let pages = composer
                .compose_page_sequence(&blocks, &layout)
                .expect("composed");
            assert_eq!(
                pages[1].measures(),
                [InlineExtent::from_units(371), InlineExtent::from_units(357)]
            );
            let rows = pages[1].positions();
            assert_eq!(rows.len(), 2);
            for (position, (start, indent)) in rows.iter().zip([(17 + shift, 16), (28 + shift, 30)])
            {
                let expected = if mode == WritingMode::HorizontalTb {
                    (indent, start)
                } else {
                    (17 * lines - 8 - 7 - start, indent)
                };
                assert_eq!(position.page(), 1);
                assert_eq!(position.origin().coordinates(), expected);
            }
            let after = pages[2].positions()[0];
            let (page, slot) = if lines == 3 { (2, 0) } else { (1, 3) };
            assert_eq!(after.page(), page);
            assert_eq!(
                after.origin(),
                grid.position(mode, page - 1, slot)
                    .expect("body slot")
                    .origin()
            );
        }
    }
}

#[test]
fn page_sequence_collects_sidenotes_before_filling_the_last_column() {
    use jlreq_core::{BlockExtent, FootnotePlacement, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 3, 2).expect("grid");
    let cell = InlineExtent::from_units;
    let style = Style::default();
    let line = Paragraph::builder(
        shaped("日", Frame::FullEm, 1_000).expect("text"),
        cell(4_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("one line");
    let row = (cell(700), BlockExtent::from_units(600));
    let plan = PagePlan::new(grid)
        .with_sidenote(12, 0, &[row])
        .expect("odd page")
        .with_sidenote(6, 0, &[row])
        .expect("even page");
    let input = [(&line, &style); 17];
    let layout = Composer::new()
        .compose_page_sequence(&input, &plan)
        .expect("spread");
    for (block, id, x, rule_x) in [(6, 1, 900, Some(1_801)), (12, 0, 0, None)] {
        let [
            Registered {
                index: name,
                item:
                    FootnotePlacement::Note {
                        index: 0,
                        position,
                        rule,
                    },
            },
        ] = layout[block].sidenotes()
        else {
            panic!("each mark has a line on the odd page")
        };
        assert_eq!(*name, id);
        assert_eq!((position.page(), position.column()), (3, 1));
        assert_eq!(position.origin().coordinates(), (x, 4_500));
        assert_eq!(position.line_depth(), row.1);
        assert_eq!(
            rule.map(jlreq_core::PagePoint::coordinates),
            rule_x.map(|v| (v, 4_000))
        );
        assert_eq!(layout[block].footnotes(), []);
    }
    assert_eq!(layout[6].positions()[0].page(), 2);
    assert_eq!(layout[12].positions()[0].page(), 3);
    assert_eq!(layout[15].positions()[0].column(), 1);
    assert_eq!(layout[16].positions()[0].page(), 4);
}

#[test]
fn page_sequence_carries_sidenotes_ahead_of_marks_on_the_following_spread() {
    use jlreq_core::{BlockExtent, FootnotePlacement, InlineExtent, PageGrid, PagePlan};
    let grid = PageGrid::of_cells(1_000, 4, 3, 1).expect("grid");
    let cell = InlineExtent::from_units;
    let style = Style::default();
    let line = Paragraph::builder(
        shaped("日", Frame::FullEm, 1_000).expect("text"),
        cell(4_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("one line");
    let row = (cell(700), BlockExtent::from_units(700));
    let plan = PagePlan::new(grid)
        .with_sidenote(0, 0, &[row; 4])
        .expect("long")
        .with_sidenote(1, 0, &[row])
        .expect("later");
    let body = (&line, &style);
    let layout = Composer::new()
        .compose_page_sequence(&[body; 2], &plan)
        .expect("successive spreads");
    let notes = layout
        .iter()
        .flat_map(jlreq_core::PageLayout::sidenotes)
        .map(|entry| {
            let FootnotePlacement::Note {
                index,
                position,
                rule,
            } = entry.item
            else {
                panic!("only note lines here")
            };
            (
                entry.index,
                index,
                position.page(),
                position.origin().coordinates(),
                rule.is_some(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        notes,
        vec![
            (0, 0, 1, (0, 500), true),
            (0, 1, 3, (1_050, 500), true),
            (0, 2, 3, (0, 500), false),
            (0, 3, 5, (1_050, 500), true),
            (1, 0, 5, (0, 500), false),
        ]
    );
    assert_eq!(layout[1].positions()[0].page(), 2);
    let mut depths = layout
        .iter()
        .flat_map(jlreq_core::PageLayout::sidenotes)
        .map(|entry| entry.item.position().line_depth().units())
        .collect::<std::collections::BTreeSet<_>>();
    for (depth, first, later) in SIDENOTE_CAPACITIES {
        check_sidenote_capacity(grid, body, depth, (first, later)).expect("checked spreads");
        assert!(depths.insert(depth), "duplicate depth {depth}");
    }
    let oversized = (cell(4_000), BlockExtent::from_units(1_999));
    for rows in [vec![oversized], vec![row, oversized], vec![oversized, row]] {
        let invalid = PagePlan::new(grid)
            .with_sidenote(0, 0, &rows)
            .expect("positive note sizes");
        assert_eq!(
            Composer::new()
                .compose_page_sequence(&[body], &invalid)
                .expect_err("each row must fit an empty column"),
            jlreq_core::PageError::NoPlacement
        );
    }
    let boundaries = [665..=667, 998..=1_000, 1_331..=1_333, 1_997..=1_998];
    for depth in boundaries.into_iter().flatten() {
        assert!(depths.remove(&depth), "unchecked sidenote depth {depth}");
    }
    assert_eq!(depths, std::collections::BTreeSet::from([700]));
}

const SIDENOTE_CAPACITIES: [(i32, usize, usize); 11] = [
    (665, 2, 3),
    (666, 2, 3),
    (667, 1, 2),
    (998, 1, 2),
    (999, 1, 2),
    (1_000, 1, 1),
    (1_331, 1, 1),
    (1_332, 1, 1),
    (1_333, 0, 1),
    (1_997, 0, 1),
    (1_998, 0, 1),
];

fn check_sidenote_capacity(
    grid: jlreq_core::PageGrid,
    input: (&Paragraph, &Style),
    depth: i32,
    (first, later): (usize, usize),
) -> Result<(), FixtureError> {
    use FixtureError::Mismatch;
    use jlreq_core::{BlockExtent, FootnotePlacement, InlineExtent, PagePlan};
    let row = (
        InlineExtent::from_units(4_000),
        BlockExtent::from_units(depth),
    );
    let mut counts = std::collections::BTreeSet::new();
    for count in 1..=7 {
        let case = format!(
            "JLReq 4.2.6 depth={depth} rows={count}, rerun cargo test -p jlreq-core --test public_api page_sequence_carries_sidenotes"
        );
        let plan = PagePlan::new(grid)
            .with_sidenote(0, 0, &vec![row; count])
            .map_err(|error| Mismatch(format!("{case}, invalid note {error:?}")))?;
        let pages = Composer::new()
            .compose_page_sequence(&[input], &plan)
            .map_err(|error| Mismatch(format!("{case}, placement failed {error:?}")))?;
        let [body] = pages.as_slice() else {
            return Err(Mismatch(format!("{case}, expected a single paragraph")));
        };
        let mut expected = (1..=15_usize).step_by(2).flat_map(|page| {
            let capacity = if page == 1 { first } else { later };
            (0..capacity).map(move |index| (page, index == 0))
        });
        let actual = body.sidenotes();
        if actual.len() != count {
            return Err(Mismatch(format!(
                "{case}, expected {count} rows, got {}",
                actual.len()
            )));
        }
        for (index, entry) in actual.iter().enumerate() {
            let (page, separator) = expected
                .next()
                .ok_or_else(|| Mismatch(format!("{case}, no slot for row {index}")))?;
            let FootnotePlacement::Note {
                index: number,
                position,
                rule,
            } = entry.item
            else {
                return Err(Mismatch(format!("{case}, expected note row {index}")));
            };
            let observed = (
                (entry.index, number),
                position.page(),
                position.column(),
                position.line_depth(),
                rule.is_some(),
            );
            let required = ((0, index), page, 0, row.1, separator);
            if observed != required {
                return Err(Mismatch(format!(
                    "{case}, expected {required:?}, got {observed:?}"
                )));
            }
        }
        if !counts.insert(actual.len()) {
            return Err(Mismatch(format!("repeated {case}")));
        }
    }
    if counts != (1..=7).collect() {
        return Err(Mismatch(format!(
            "depth={depth}, expected 1..=7, got {counts:?}"
        )));
    }
    Ok(())
}

#[test]
fn page_sequence_finishes_sidenotes_before_a_forced_page_or_recto() {
    use jlreq_core::{
        BlockExtent, BlockHeading, FootnotePlacement, HeadingStart, InlineExtent, PageGrid,
        PagePlan,
    };
    let grid = PageGrid::of_cells(1_000, 4, 2, 1).expect("grid");
    let cell = InlineExtent::from_units;
    let style = Style::default();
    let line = Paragraph::builder(
        shaped("日", Frame::FullEm, 1_000).expect("text"),
        cell(4_000),
    )
    .writing_mode(WritingMode::VerticalRl)
    .build()
    .expect("one line");
    let row = (cell(700), BlockExtent::from_units(600));
    for (boundary, count, leaf) in [
        (HeadingStart::Page, 1, 3),
        (HeadingStart::Page, 2, 4),
        (HeadingStart::Recto, 2, 5),
        (HeadingStart::Verso, 2, 4),
    ] {
        let heading = BlockHeading::new(1).expect("one line").with_start(boundary);
        let plan = PagePlan::new(grid)
            .with_heading(0, BlockHeading::new(1).expect("opening line"))
            .expect("keep the first two lines together")
            .with_heading(3, heading)
            .expect("heading")
            .with_sidenote(2, 0, &vec![row; count])
            .expect("last mark");
        let layout = Composer::new()
            .compose_page_sequence(&[(&line, &style); 5], &plan)
            .expect("section");
        let notes = layout[2].sidenotes();
        assert_eq!(notes.len(), count);
        for (i, entry) in notes.iter().enumerate() {
            let FootnotePlacement::Note {
                index,
                position,
                rule,
            } = entry.item
            else {
                panic!("expected a note line")
            };
            let (page, x, edge) = if i == 0 {
                (2, 98, 999)
            } else {
                (3, 1_098, 1_999)
            };
            assert_eq!(
                (entry.index, index, position.page(), position.column()),
                (0, i, page, 0)
            );
            assert_eq!(position.origin().coordinates(), (x, 500));
            assert_eq!(
                rule.map(jlreq_core::PagePoint::coordinates),
                Some((edge, 0))
            );
        }
        assert_eq!(
            layout
                .iter()
                .map(|p| p.positions()[0].page())
                .collect::<Vec<_>>(),
            [1, 1, 2, leaf, leaf],
            "{boundary:?} {count}"
        );
    }
}

#[test]
fn composer_reuses_scratch_without_borrowing_the_returned_layout() {
    let text = shaped("日本", Frame::FullEm, 1_000).expect("valid reuse fixture");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(1_000))
        .breaks([Break::allowed(3)])
        .build()
        .expect("valid paragraph");
    let mut composer = Composer::new();
    let first = composer
        .compose(&paragraph, &Style::default())
        .expect("composition succeeds");
    let second = composer
        .compose(&paragraph, &Style::book_2020())
        .expect("composition succeeds");
    assert_eq!(first.lines().len(), 2);
    assert_eq!(second.lines().len(), 2);
}

#[test]
fn composition_limits_are_typed_atomic_and_reusable() {
    fn assert_error<T: core::error::Error>() {}
    assert_error::<jlreq_core::InputError>();
    assert_error::<jlreq_core::style::StyleError>();
    assert_error::<jlreq_core::ComposeError>();

    let defaults = CompositionLimits::default();
    assert_eq!(defaults.max_clusters(), 65_536);
    assert_eq!(defaults.max_break_candidates(), 65_536);
    assert_eq!(defaults.max_constructs(), 4_096);
    assert_eq!(defaults.max_tab_stops(), 4_096);
    assert_eq!(defaults.max_search_transitions(), 8_000_000);

    let paragraph = Paragraph::builder(
        shaped("日本語", Frame::FullEm, 0).expect("valid zero-width fixture"),
        jlreq_core::InlineExtent::from_units(1_000),
    )
    .breaks([Break::allowed(3), Break::allowed(6)])
    .build()
    .expect("valid pathological paragraph");
    let limits = defaults.with_max_search_transitions(1);
    let mut composer = Composer::with_limits(limits);
    assert_eq!(composer.limits(), limits);
    let error = composer
        .compose(&paragraph, &Style::default())
        .expect_err("the exact search must stop at its declared budget");
    assert_eq!(error.code(), "compose.transition-limit");
    assert_eq!(
        error.resource_limit(),
        Some((CompositionResource::SearchTransitions, 1, 2))
    );

    composer.set_limits(defaults);
    let recovered = composer
        .compose(&paragraph, &Style::default())
        .expect("the composer is reusable after an error");
    assert_ne!(recovered.lines(), []);

    let static_error = Composer::with_limits(defaults.with_max_clusters(2))
        .compose(&paragraph, &Style::default())
        .expect_err("three clusters exceed the configured limit");
    assert_eq!(static_error.code(), "compose.cluster-limit");
    assert_eq!(
        static_error.resource_limit(),
        Some((CompositionResource::Clusters, 2, 3))
    );

    let empty = Paragraph::builder(
        ShapedText::new(
            "",
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            [],
        )
        .expect("valid empty text"),
        jlreq_core::InlineExtent::from_units(1_000),
    )
    .build()
    .expect("valid empty paragraph");
    let zero = CompositionLimits::default()
        .with_max_clusters(0)
        .with_max_break_candidates(0)
        .with_max_constructs(0)
        .with_max_tab_stops(0)
        .with_max_search_transitions(0);
    let layout = Composer::with_limits(zero)
        .compose(&empty, &Style::default())
        .expect("an empty paragraph always succeeds");
    assert_eq!(layout.lines(), []);
}

#[test]
fn line_extent_is_occupied_width_not_the_shifted_end_coordinate() {
    for (alignment, origin) in [
        (Alignment::Start, 0),
        (Alignment::Center, 1_500),
        (Alignment::End, 3_000),
    ] {
        let text = shaped("日", Frame::FullEm, 1_000).expect("valid alignment fixture");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000))
            .alignment(alignment)
            .build()
            .expect("valid aligned paragraph");
        let layout = compose_ok!(&paragraph, &Style::default());
        assert_eq!(layout.lines()[0].inline_origin().units(), origin);
        assert_eq!(layout.lines()[0].inline_extent().units(), 1_000);
    }
}
