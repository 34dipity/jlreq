// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the signs of formulas in section 3.7.4.

mod text_support;

use jlreq_core::{
    Alignment, Break, Cluster, Construct, Frame, InlineExtent, InputError, Line, Paragraph,
    ParagraphBuilder, ShapedText, Size, Style, StyleError, compose, style::AmbiguousContext,
};

/// Lines of `extent` units that hold half-em letters and signs.
fn letters(source: &str, extent: i32) -> Result<ParagraphBuilder, InputError> {
    let clusters = text_support::characters(source)
        .map(|(range, _)| Cluster::new(range, InlineExtent::from_units(500)));
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::Proportional, clusters)?;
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
            let paragraph = letters("x=y", 2_000).expect("three letters");
            let paragraph = paragraph.constructs([Construct::formula(0..3)]);
            let paragraph = paragraph.breaks([Break::allowed(offset)]).build();
            let layout = compose(&paragraph.expect("a formula"), &style).expect("two lines");
            let lines: Vec<_> = layout.lines().iter().map(Line::range).collect();
            assert_eq!(lines, [0..offset, offset..3]);
        }
    }
}
