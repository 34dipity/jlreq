// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the signs of formulas in section 3.7.4.

mod composition_support;
mod text_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, Construct, Frame, InlineExtent, Line, Paragraph, ShapedText, Size,
    Style, compose, style::AmbiguousContext,
};

/// A paragraph that is one formula of half-em letters and signs.
fn formula(source: &str, breaks: &[Break]) -> Result<Paragraph, FixtureError> {
    let clusters = text_support::characters(source)
        .map(|(range, _)| Cluster::new(range, InlineExtent::from_units(500)));
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::Proportional, clusters)?;
    Ok(Paragraph::builder(text, InlineExtent::from_units(2_000))
        .alignment(Alignment::Start)
        .constructs([Construct::formula(0..source.len())])
        .breaks(breaks.iter().copied())
        .build()?)
}

/// Section 3.7.4 offers a break beside a sign, and no reading of ambiguous characters takes it away.
#[test]
fn a_formula_breaks_beside_a_sign_that_a_style_reads_as_a_letter() {
    let letters = Style::builder()
        .ambiguous_context(AmbiguousContext::HighestClass)
        .build()
        .expect("a valid style");
    for style in [Style::default(), letters] {
        for offset in [1, 2] {
            let paragraph = formula("x=y", &[Break::allowed(offset)]).expect("a formula");
            let layout = compose(&paragraph, &style).expect("two lines");
            let lines: Vec<_> = layout.lines().iter().map(Line::range).collect();
            assert_eq!(lines, [0..offset, offset..3]);
        }
    }
}
