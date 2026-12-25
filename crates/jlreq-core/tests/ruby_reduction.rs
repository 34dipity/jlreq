// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A reading that hangs over the space beside a punctuation mark, on a line that a reduction shortens.

mod composition_support;
mod text_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Cluster, Composer, Construct, Frame, InlineExtent, Paragraph, Ruby, RubyKind,
    RubyRun, ShapedText, Size, Style,
};

fn shaped(source: &str, em: i32) -> Result<ShapedText, FixtureError> {
    let clusters = text_support::characters(source)
        .map(|(range, _)| Cluster::new(range, InlineExtent::from_units(em)));
    let size = Size::square(em)?;
    Ok(ShapedText::new(source, size, Frame::FullEm, clusters)?)
}

/// One line whose ruby gives each base character its half-em reading.
struct Fixture<'a> {
    source: &'a str,
    kind: RubyKind,
    readings: &'a [(char, &'a str)],
    style: Style,
}

impl Fixture<'_> {
    fn ruby(&self) -> Result<Ruby, FixtureError> {
        let mut annotation = String::new();
        let mut runs = Vec::new();
        for (range, character) in text_support::characters(self.source) {
            for (_, reading) in self.readings.iter().filter(|(base, _)| *base == character) {
                let start = annotation.len();
                annotation.push_str(reading);
                runs.push(RubyRun::new(range.clone(), start..annotation.len()));
            }
        }
        let bases = runs.iter().map(RubyRun::base);
        let start = bases.clone().map(|base| base.start).min().unwrap_or(0);
        let end = bases.map(|base| base.end).max().unwrap_or(0);
        Ok(Ruby::new(
            self.kind,
            start..end,
            shaped(&annotation, 500)?,
            runs,
        )?)
    }

    /// The offset of each character, then the offset of the first character of the reading.
    fn offsets(&self, measure: i32) -> Result<(Vec<i32>, Option<i32>), FixtureError> {
        let text = shaped(self.source, 1_000)?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(measure))
            .alignment(Alignment::Start)
            .constructs([Construct::ruby(self.ruby()?)])
            .build()?;
        let layout = Composer::new().compose(&paragraph, &self.style)?;
        let lines = layout.lines().iter();
        let characters = lines.clone().flat_map(jlreq_core::Line::clusters);
        let mut reading = lines.flat_map(jlreq_core::Line::attachments);
        Ok((
            characters.map(|placed| placed.inline().units()).collect(),
            reading.next().map(|placed| placed.inline().units()),
        ))
    }
}

/// The reading takes a half em of its own size from the space after the comma, and a reduction takes the rest of the space.
#[test]
fn a_reading_hangs_over_the_space_of_a_mark() {
    let line = Fixture {
        source: "始、漢続尾",
        kind: RubyKind::Mono,
        readings: &[('漢', "かなか")],
        style: Style::jlreq_2020(),
    };
    for (measure, base) in [
        (5_250, 2_000),
        (5_100, 1_850),
        (5_000, 1_750),
        (4_750, 1_750),
    ] {
        assert_eq!(
            line.offsets(measure),
            Ok((
                vec![0, 1_000, base, base + 1_250, base + 2_250],
                Some(base - 250)
            )),
            "a line of {measure}"
        );
    }
}
