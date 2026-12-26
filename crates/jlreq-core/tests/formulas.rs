// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the signs, the letters, and the edges of formulas in section 3.7.4.

mod text_support;

use jlreq_core::{
    Alignment, Break, Cluster, Construct, Frame, InlineExtent, InputError, Line, Paragraph,
    ParagraphBuilder, ShapedText, Size, Style, StyleError,
    WritingMode::{HorizontalTb, VerticalRl},
    compose, compose_traced,
    style::AmbiguousContext,
    trace::{Categories, Fact, Trace},
};

/// Lines of `extent` units with half-em letters and signs and full-em Japanese characters.
fn mixed_text(source: &str, extent: i32) -> Result<ParagraphBuilder, InputError> {
    let clusters = text_support::characters(source).map(|(range, character)| {
        if character.is_ascii() {
            Cluster::new(range, InlineExtent::from_units(500)).with_frame(Frame::Proportional)
        } else {
            Cluster::new(range, InlineExtent::from_units(1_000))
        }
    });
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    Ok(Paragraph::builder(text, InlineExtent::from_units(extent)).alignment(Alignment::Start))
}

/// The style that reads a proportional equals sign as a letter where no construct decides its class.
fn signs_as_letters() -> Result<Style, StyleError> {
    Style::builder()
        .ambiguous_context(AmbiguousContext::HighestClass)
        .build()
}

/// Section 3.7.4 offers a break beside a sign, and no reading of ambiguous characters takes it away.
#[test]
fn a_formula_breaks_beside_a_sign_that_a_style_reads_as_a_letter() {
    for style in [Style::default(), signs_as_letters().expect("a style")] {
        for offset in [1, 2] {
            let paragraph = mixed_text("x=y", 2_000).expect("three letters");
            let paragraph = paragraph.constructs([Construct::formula(0..3)]);
            let paragraph = paragraph.breaks([Break::allowed(offset)]).build();
            let layout = compose(&paragraph.expect("a formula"), &style).expect("two lines");
            let lines: Vec<_> = layout.lines().iter().map(Line::range).collect();
            assert_eq!(lines, [0..offset, offset..3]);
        }
    }
}

/// A vertical tate-chu-yoko run decides before an annotation, and an annotation decides before a formula.
#[test]
fn the_trace_names_the_construct_that_decides_a_class() {
    let [run, sum] = [Construct::tate_chu_yoko, Construct::formula].map(|kind| kind(0..3));
    let all = vec![
        sum.clone(),
        Construct::emphasis_dots(0..3, '・'),
        run.clone(),
    ];
    for (mode, constructs, class, listed, construct) in [
        (HorizontalTb, vec![run], 27, None, None),
        (HorizontalTb, vec![sum], 17, Some(27), Some(0)),
        (HorizontalTb, all.clone(), 21, Some(27), Some(1)),
        (VerticalRl, all, 30, Some(27), Some(2)),
    ] {
        let paragraph = mixed_text("x=y", 9_000).expect("three letters");
        let paragraph = paragraph.writing_mode(mode).constructs(constructs).build();
        let style = signs_as_letters().expect("a style");
        let mut trace = Trace::with_categories(Categories::CLASSIFY);
        compose_traced(&paragraph.expect("one line"), &style, &mut trace).expect("a layout");
        let expected = Fact::ClusterClassified {
            ordinal: 1,
            class,
            listed,
            construct,
        };
        assert_eq!(trace.events()[1].fact(), &expected);
    }
}

/// A formula in a line stands solid beside a kanji at a sign, and a quarter em away at a letter.
#[test]
fn a_kanji_beside_a_formula_leaves_a_quarter_em_at_a_letter() {
    for style in [Style::default(), signs_as_letters().expect("a style")] {
        for (source, end, extent) in [
            ("日=日", 4, 3_000),
            ("日x日", 4, 3_000),
            ("日x=日", 5, 3_750),
        ] {
            let paragraph = mixed_text(source, 9_000).expect("a line");
            let paragraph = paragraph.constructs([Construct::formula(3..end)]).build();
            let layout = compose(&paragraph.expect("a formula"), &style).expect("one line");
            let reach = layout.lines()[0].inline_extent();
            assert_eq!(reach, InlineExtent::from_units(extent));
        }
    }
}

/// The widest formula around two characters spaces them, and text rules space two formulas that meet.
#[test]
fn a_space_belongs_to_the_widest_formula_that_holds_both_sides() {
    for (source, formulas, extent) in [
        ("x=y", [0..2, 0..3], 2_500),
        ("x=y", [0..3, 0..2], 2_500),
        ("x日yz", [0..4, 4..6], 2_750),
    ] {
        let paragraph = mixed_text(source, 9_000).expect("a line");
        let paragraph = paragraph.constructs(formulas.map(Construct::formula));
        let layout = compose(&paragraph.build().expect("two formulas"), &Style::default());
        let reach = layout.expect("one line").lines()[0].inline_extent();
        assert_eq!(reach, InlineExtent::from_units(extent));
    }
}
