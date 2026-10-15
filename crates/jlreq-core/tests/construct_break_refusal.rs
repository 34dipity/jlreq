// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Construct break refusal tests.

use core::ops::Range;

use jlreq_core::{
    Break, Cluster, Construct, Frame, InputError, Paragraph, Ruby, RubyKind, RubyRun, ShapedText,
    Size, Style, WritingMode, compose,
    style::{GroupedNumeralBeforeWestern, KinsokuLevel, RelaxationMechanism},
};

const EM: i32 = 1_000;

const HALF_EM: i32 = 500;

const REFUSAL: &str = "input.break-inside-construct";

type Refusal = (&'static str, Option<Range<usize>>);

type MathRow = (
    &'static str,
    &'static [Range<usize>],
    usize,
    Option<Refusal>,
    &'static str,
);

fn scalar_ranges(source: &str) -> Vec<Range<usize>> {
    let starts = source.char_indices().map(|(start, _)| start);
    let ends = starts.clone().skip(1).chain(core::iter::once(source.len()));
    starts.zip(ends).map(|(start, end)| start..end).collect()
}

fn full_width(source: &str) -> Result<ShapedText, InputError> {
    let clusters = scalar_ranges(source)
        .into_iter()
        .map(|range| Cluster::new(range, jlreq_core::InlineExtent::from_units(EM)));
    ShapedText::new(source, Size::square(EM)?, Frame::FullEm, clusters)
}

fn proportional(source: &str, ranges: &[Range<usize>]) -> Result<ShapedText, InputError> {
    let clusters = ranges
        .iter()
        .map(|range| Cluster::new(range.clone(), jlreq_core::InlineExtent::from_units(HALF_EM)));
    ShapedText::new(source, Size::square(EM)?, Frame::Proportional, clusters)
}

fn ruby(
    kind: RubyKind,
    base: Range<usize>,
    runs: &[(usize, usize)],
) -> Result<Construct, InputError> {
    let reading: String = runs.iter().map(|_| 'か').collect();
    let paired: Vec<RubyRun> = runs
        .iter()
        .zip(scalar_ranges(&reading))
        .map(|(&(start, end), annotation)| RubyRun::new(start..end, annotation))
        .collect();
    Ok(Construct::ruby(Ruby::new(
        kind,
        base,
        full_width(&reading)?,
        paired,
    )?))
}

fn build(
    text: ShapedText,
    constructs: Vec<Construct>,
    breaks: &[Break],
) -> Result<Paragraph, InputError> {
    Paragraph::builder(text, jlreq_core::InlineExtent::from_units(8_000))
        .constructs(constructs)
        .breaks(breaks.iter().copied())
        .build()
}

fn refusal(answer: Result<Paragraph, InputError>) -> Option<Refusal> {
    match answer {
        Ok(_) => None,
        Err(error) => Some((error.code().as_str(), error.range())),
    }
}

const fn refused_at(offset: usize) -> Refusal {
    (REFUSAL, Some(offset..offset))
}

#[test]
fn each_construct_refuses_or_answers_a_break_strictly_inside_it_as_its_row_says() {
    let note = full_width("注").expect("a note");
    let rows = [
        (Construct::tate_chu_yoko(0..6), true),
        (Construct::jidori(0..6, 4), true),
        (Construct::script(0..6, note.clone()), true),
        (Construct::reference_mark(0..6, note), true),
        (Construct::formula(0..6), true),
        (
            ruby(RubyKind::Group, 0..6, &[(0, 6)]).expect("a group ruby"),
            true,
        ),
        (
            ruby(RubyKind::Mono, 0..6, &[(0, 3), (3, 6)]).expect("a mono ruby"),
            false,
        ),
        (
            ruby(RubyKind::Jukugo, 0..6, &[(0, 3), (3, 6)]).expect("a jukugo ruby"),
            false,
        ),
        (Construct::emphasis_dots(0..6, '・'), false),
        (Construct::warichu(0..6), false),
        (
            Construct::furiwake(0..6, 2, jlreq_core::BlockExtent::zero()),
            false,
        ),
    ];
    for (construct, refuses) in rows {
        for opportunity in [
            Break::allowed(3),
            Break::mandatory(3),
            Break::discretionary(3),
        ] {
            for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
                let answer = Paragraph::builder(
                    full_width("日本").expect("the base"),
                    jlreq_core::InlineExtent::from_units(8_000),
                )
                .constructs([construct.clone()])
                .breaks([opportunity])
                .writing_mode(mode)
                .build();
                assert_eq!(
                    refusal(answer),
                    refuses.then_some(refused_at(3)),
                    "a {} construct, {opportunity:?}, {mode:?}",
                    construct.kind()
                );
            }
        }
    }
}

#[test]
fn a_ruby_refuses_inside_one_run_and_answers_between_two() {
    for (offset, expected) in [(3, Some(refused_at(3))), (6, None)] {
        let compound = ruby(RubyKind::Jukugo, 0..9, &[(0, 6), (6, 9)]).expect("a jukugo ruby");
        let answer = build(
            full_width("日本語").expect("the base"),
            vec![compound],
            &[Break::allowed(offset)],
        );
        assert_eq!(refusal(answer), expected, "a break at {offset}");
    }
}

#[test]
fn a_construct_answers_a_boundary_only_for_itself() {
    let per_character = vec![
        Construct::jidori(0..6, 4),
        ruby(RubyKind::Mono, 0..3, &[(0, 3)]).expect("a mono ruby over the first"),
        ruby(RubyKind::Mono, 3..6, &[(3, 6)]).expect("a mono ruby over the second"),
    ];
    assert_eq!(
        refusal(build(
            full_width("日本").expect("the base"),
            per_character,
            &[Break::mandatory(3)]
        )),
        Some(refused_at(3)),
        "a mono ruby of its own over each character of a jidori"
    );

    let over_the_first = vec![
        Construct::tate_chu_yoko(0..2),
        ruby(RubyKind::Mono, 0..1, &[(0, 1)]).expect("a mono ruby over one digit"),
    ];
    assert_eq!(
        refusal(build(
            proportional("12", &[0..1, 1..2]).expect("two digits"),
            over_the_first,
            &[Break::mandatory(1)]
        )),
        Some(refused_at(1)),
        "a mono ruby over the first digit of a tate-chu-yoko run"
    );

    let compound_in_a_formula = vec![
        Construct::formula(0..6),
        ruby(RubyKind::Jukugo, 0..6, &[(0, 3), (3, 6)]).expect("a jukugo ruby"),
    ];
    assert_eq!(
        refusal(build(
            full_width("日本").expect("the base"),
            compound_in_a_formula,
            &[Break::allowed(3)]
        )),
        Some(refused_at(3)),
        "a jukugo ruby's run boundary inside a formula, with no math token beside it"
    );

    for (offset, expected, why) in [
        (
            1,
            Some(refused_at(1)),
            "a math token inside a tate-chu-yoko run answers the formula and not the run",
        ),
        (
            2,
            None,
            "the run's own end, beside a math token, is answered by both",
        ),
    ] {
        let answer = build(
            proportional("1+2", &[0..1, 1..2, 2..3]).expect("a sum"),
            vec![Construct::formula(0..3), Construct::tate_chu_yoko(0..2)],
            &[Break::allowed(offset)],
        );
        assert_eq!(refusal(answer), expected, "{why}");
    }
}

#[test]
fn a_formula_answers_only_beside_one_scalar_value_listed_as_a_math_token() {
    let rows: [MathRow; 7] = [
        ("a+b", &[0..1, 1..2, 2..3], 1, None, "before PLUS SIGN"),
        ("a+b", &[0..1, 1..2, 2..3], 2, None, "after PLUS SIGN"),
        (
            "a\u{2212}b",
            &[0..1, 1..4, 4..5],
            1,
            None,
            "before MINUS SIGN",
        ),
        (
            "a\u{ff1d}b",
            &[0..1, 1..4, 4..5],
            1,
            None,
            "before FULLWIDTH EQUALS SIGN, which folds onto EQUALS SIGN",
        ),
        (
            "a=\u{338}b",
            &[0..1, 1..4, 4..5],
            1,
            Some(refused_at(1)),
            "before EQUALS SIGN and COMBINING LONG SOLIDUS OVERLAY shaped as one cluster",
        ),
        (
            "ab+c",
            &[0..1, 1..3, 3..4],
            3,
            Some(refused_at(3)),
            "after a proportional cluster of a letter and PLUS SIGN",
        ),
        (
            "ab",
            &[0..1, 1..2],
            1,
            Some(refused_at(1)),
            "between two letters",
        ),
    ];
    for (source, ranges, offset, expected, why) in rows {
        let answer = build(
            proportional(source, ranges).expect("a formula's text"),
            vec![Construct::formula(0..source.len())],
            &[Break::allowed(offset)],
        );
        assert_eq!(refusal(answer), expected, "{why}");
    }
}

#[test]
fn the_refusal_names_the_least_refused_break() {
    let answer = build(
        proportional("x=abc", &[0..1, 1..2, 2..3, 3..4, 4..5]).expect("a formula's text"),
        vec![Construct::formula(0..5)],
        &[Break::allowed(4), Break::allowed(2), Break::allowed(3)],
    );
    assert_eq!(refusal(answer), Some(refused_at(3)));
}

#[test]
fn every_other_defect_is_refused_before_the_break_inside_a_construct() {
    let cases = [
        (
            "日本語",
            vec![Break::allowed(3), Break::allowed(7)],
            None,
            "input.break-splits-cluster",
        ),
        (
            "日本語",
            vec![Break::allowed(3), Break::allowed(6), Break::mandatory(6)],
            None,
            "input.duplicate-break",
        ),
        (
            "日本語組",
            vec![Break::allowed(3)],
            Some(Construct::furiwake(
                6..12,
                2,
                jlreq_core::BlockExtent::zero(),
            )),
            "input.furiwake-split-count",
        ),
        (
            "日本\t",
            vec![Break::allowed(3)],
            None,
            "input.insufficient-tab-stops",
        ),
    ];
    for (source, breaks, other, code) in cases {
        let constructs = core::iter::once(Construct::tate_chu_yoko(0..6))
            .chain(other)
            .collect();
        let answer = build(full_width(source).expect("the text"), constructs, &breaks);
        assert_eq!(refusal(answer).map(|(found, _)| found), Some(code));
    }
}

#[test]
fn a_construct_that_splits_a_cluster_is_invalid_before_a_break_is_refused() {
    let answer = build(
        proportional("ab12", &[0..2, 2..3, 3..4]).expect("the text"),
        vec![Construct::tate_chu_yoko(2..4), Construct::formula(0..1)],
        &[Break::allowed(3)],
    );
    assert_eq!(
        refusal(answer).map(|(code, _)| code),
        Some("input.construct-splits-cluster")
    );

    let appendix_answer = build(
        full_width("か\u{309a}12").expect("the text"),
        vec![Construct::tate_chu_yoko(6..8)],
        &[Break::allowed(3), Break::allowed(7)],
    );
    assert_eq!(
        refusal(appendix_answer).map(|(code, _)| code),
        Some("input.break-splits-cluster")
    );
}

#[test]
fn paragraph_head_breaks_are_ignored_before_uniqueness() {
    let answer = build(
        full_width("日本").expect("the text"),
        vec![Construct::tate_chu_yoko(0..6)],
        &[
            Break::allowed(0),
            Break::mandatory(0),
            Break::discretionary(0),
            Break::allowed(3),
        ],
    );
    assert_eq!(refusal(answer), Some(refused_at(3)));
}

#[test]
fn a_break_at_a_construct_edge_is_never_refused() {
    let answer = build(
        full_width("日本語").expect("the text"),
        vec![Construct::jidori(0..3, 2), Construct::tate_chu_yoko(3..6)],
        &[
            Break::allowed(0),
            Break::allowed(3),
            Break::allowed(6),
            Break::allowed(9),
        ],
    );
    assert_eq!(refusal(answer), None);
}

#[test]
fn every_kinsoku_level_takes_the_breaks_the_builder_answers() {
    let styles = [
        (KinsokuLevel::VeryLoose, RelaxationMechanism::Reclassify),
        (KinsokuLevel::VeryLoose, RelaxationMechanism::Matrix),
        (KinsokuLevel::Loose, RelaxationMechanism::Reclassify),
        (KinsokuLevel::Loose, RelaxationMechanism::Matrix),
        (KinsokuLevel::Strict, RelaxationMechanism::Reclassify),
        (KinsokuLevel::Strict, RelaxationMechanism::Matrix),
        (KinsokuLevel::VeryStrict, RelaxationMechanism::Matrix),
    ];
    let compound = Paragraph::builder(
        full_width("日本").expect("the base"),
        jlreq_core::InlineExtent::from_units(EM),
    )
    .constructs([ruby(RubyKind::Jukugo, 0..6, &[(0, 3), (3, 6)]).expect("a jukugo ruby")])
    .breaks([Break::allowed(3)])
    .build()
    .expect("a jukugo ruby's run boundary is answered");
    let sum = Paragraph::builder(
        proportional("a+b", &[0..1, 1..2, 2..3]).expect("a sum"),
        jlreq_core::InlineExtent::from_units(EM),
    )
    .constructs([Construct::formula(0..3)])
    .breaks([Break::allowed(2)])
    .build()
    .expect("a boundary beside a math operator is answered");
    for (level, mechanism) in styles {
        let style = Style::builder()
            .kinsoku_level(level)
            .relaxation_mechanism(mechanism)
            .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
            .build()
            .expect("a style the specification permits");
        for (paragraph, first_line) in [(&compound, 0..3), (&sum, 0..2)] {
            let layout = compose(paragraph, &style).expect("an answered paragraph composes");
            assert_eq!(
                layout.lines().first().map(jlreq_core::Line::range),
                Some(first_line),
                "{level:?} under {mechanism:?}"
            );
        }
    }
}
