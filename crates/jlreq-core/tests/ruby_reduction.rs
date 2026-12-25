// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A reading that hangs over the space beside a punctuation mark, on a line that a reduction shortens.

mod composition_support;
mod text_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Break, Cluster, Composer, Construct, Frame, InlineExtent, Layout, Paragraph, Ruby,
    RubyKind, RubyRun, ShapedText, Size, Style, style::JukugoRubyLayout, style::ReductionTable,
    style::RubyOverhangKana,
};

fn shaped(source: &str, em: i32) -> Result<ShapedText, FixtureError> {
    let clusters = text_support::characters(source).map(|(range, character)| {
        let frame = if character.is_ascii() {
            Frame::Proportional
        } else {
            Frame::FullEm
        };
        Cluster::new(range, InlineExtent::from_units(em)).with_frame(frame)
    });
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

    fn compose(&self, measure: i32, breaks: &[usize]) -> Result<Layout, FixtureError> {
        let text = shaped(self.source, 1_000)?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(measure))
            .alignment(Alignment::Start)
            .breaks(breaks.iter().copied().map(Break::allowed))
            .constructs([Construct::ruby(self.ruby()?)])
            .build()?;
        Ok(Composer::new().compose(&paragraph, &self.style)?)
    }

    /// The offset of each character, then the offset of the first character of the reading.
    fn offsets(&self, measure: i32) -> Result<(Vec<i32>, Option<i32>), FixtureError> {
        let layout = self.compose(measure, &[])?;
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

/// The search counts only the space that a reduction can take, so a line ends earlier when the reading keeps the rest.
#[test]
fn a_line_ends_before_a_character_that_only_the_room_of_a_reading_would_fit() {
    let paragraph = Fixture {
        source: "始、漢続尾次",
        kind: RubyKind::Mono,
        readings: &[('漢', "かなか")],
        style: Style::jlreq_2020(),
    };
    for (measure, end) in [(5_000, 15), (4_950, 12)] {
        let layout = paragraph.compose(measure, &[12, 15]);
        let first = layout.map(|layout| layout.lines().first().map(jlreq_core::Line::range));
        assert_eq!(first, Ok(Some(0..end)), "a line of {measure}");
    }
}

/// The first reading of a compound needs the space before it, the last reading needs the space after it, and another mark gives the rest.
#[test]
fn a_compound_keeps_the_space_that_its_outer_readings_need() {
    let phonetic = Style::builder().jukugo_ruby_layout(JukugoRubyLayout::Phonetic);
    let phonetic = phonetic.build().expect("a valid style");
    for (source, readings, after_mark, offset) in [
        (
            "始、漢字続、尾",
            [('漢', "かなか"), ('字', "なに")],
            2,
            2_000,
        ),
        ("始漢字「続、尾", [('漢', "な"), ('字', "かなか")], 3, 3_500),
    ] {
        let line = Fixture {
            source,
            kind: RubyKind::Jukugo,
            readings: &readings,
            style: phonetic,
        };
        for (measure, end) in [(7_000, 6_000), (6_750, 5_750), (6_500, 5_500)] {
            let offsets = line.offsets(measure);
            let moved = offsets.map(|(all, _)| (all.get(after_mark).copied(), all.last().copied()));
            assert_eq!(
                moved,
                Ok((Some(offset), Some(end))),
                "{source} at {measure}"
            );
        }
    }
}

/// The two spaces of a middle dot at the end of a line go together or not at all, so a reading that needs the first keeps both.
#[test]
fn a_final_middle_dot_keeps_both_spaces_when_a_reading_needs_one() {
    let style = Style::builder().reduction_table(ReductionTable::Table3);
    let style = style.build().expect("a valid style");
    for (reading, natural, reduced) in [("かなか", 3_250, 2_750), ("かなかな", 3_500, 3_500)]
    {
        let line = Fixture {
            source: "始漢・",
            kind: RubyKind::Mono,
            readings: &[('漢', reading)],
            style,
        };
        for (measure, taken) in [(natural, natural), (natural - 100, reduced)] {
            let layout = line.compose(measure, &[]);
            let first = layout.map(|layout| layout.lines()[0].inline_extent().units());
            assert_eq!(first, Ok(taken), "{reading} on {measure}");
        }
    }
}

/// Half a character of a reading may lie over a middle dot, and the whole reading may lie over a letter if the style allows it.
#[test]
fn a_reading_keeps_only_the_space_that_it_needs() {
    let jlreq = Style::jlreq_2020();
    let over_letters = Style::builder().ruby_overhang_kana(RubyOverhangKana::Any);
    let over_letters = over_letters.build().expect("a valid style");
    for (source, reading, style, measure, base) in [
        ("始A漢続尾", "かなか", over_letters, 5_250, 2_250),
        ("始・漢続尾", "かなか", jlreq, 4_750, 1_500),
        ("始・漢続尾", "かなかな", jlreq, 5_000, 1_750),
    ] {
        let line = Fixture {
            source,
            kind: RubyKind::Mono,
            readings: &[('漢', reading)],
            style,
        };
        let offsets = line.offsets(measure);
        let base_offset = offsets.map(|(characters, _)| characters.get(2).copied());
        assert_eq!(base_offset, Ok(Some(base)), "{reading} in {source}");
    }
}
