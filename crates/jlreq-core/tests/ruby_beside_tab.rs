// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A ruby and a tab on one line: the clearance of the reading, the reduction of the line, and the reported advances.

mod composition_support;
mod text_support;

use composition_support::FixtureError;
use jlreq_core::{
    Alignment, Cluster, Composer, CompositionLimits, Construct, Frame, InlineExtent, Paragraph,
    Ruby, RubyKind, RubyRun, ShapedText, Size, Style, TabAlignment, TabStop, WritingMode,
    style::Remainder,
};

/// Em-square ideographs and half-em letters with a reading over each `漢`.
#[derive(Clone, Copy)]
struct Text<'a> {
    source: &'a str,
    /// The advance of each of the two characters of the reading.
    reading: i32,
    stops: &'a [i32],
    measure: i32,
}

fn shaped(source: &str, em: i32, advance: i32) -> Result<ShapedText, FixtureError> {
    let clusters = text_support::characters(source).map(|(range, character)| {
        if character.is_ascii_alphabetic() {
            Cluster::new(range, InlineExtent::from_units(500)).with_frame(Frame::Proportional)
        } else {
            Cluster::new(range, InlineExtent::from_units(advance))
        }
    });
    let size = Size::square(em)?;
    Ok(ShapedText::new(source, size, Frame::FullEm, clusters)?)
}

impl Text<'_> {
    fn paragraph(self, cells: Option<u16>) -> Result<Paragraph, FixtureError> {
        let readings = text_support::characters(self.source)
            .filter(|(_, character)| *character == '漢')
            .map(|(base, _)| {
                let run = RubyRun::new(base.clone(), 0..6);
                let reading = shaped("かな", 500, self.reading)?;
                Ruby::new(RubyKind::Mono, base, reading, [run]).map_err(FixtureError::from)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let jidori = cells.map(|cells| Construct::jidori(0..self.source.len(), cells));
        let stops = self
            .stops
            .iter()
            .map(|stop| TabStop::new(InlineExtent::from_units(*stop), TabAlignment::Start))
            .collect::<Result<Vec<_>, _>>()?;
        let text = shaped(self.source, 1_000, 1_000)?;
        Ok(
            Paragraph::builder(text, InlineExtent::from_units(self.measure))
                .alignment(Alignment::Start)
                .constructs(readings.into_iter().map(Construct::ruby).chain(jidori))
                .tab_stops(stops)
                .build()?,
        )
    }

    /// The inline offset and the advance of each cluster, in the order of the text.
    fn placements(self) -> Result<Vec<(i32, i32)>, FixtureError> {
        self.placements_in(None)
    }

    /// The placements of the text inside a jidori of `cells`.
    fn placements_in(self, cells: Option<u16>) -> Result<Vec<(i32, i32)>, FixtureError> {
        let limits = CompositionLimits::DEFAULT.with_max_search_transitions(100);
        let layout =
            Composer::with_limits(limits).compose(&self.paragraph(cells)?, &Style::jlreq_2020())?;
        Ok(layout
            .lines()
            .iter()
            .flat_map(jlreq_core::Line::clusters)
            .map(|cluster| (cluster.inline().units(), cluster.advance().units()))
            .collect())
    }
}

#[test]
fn a_cluster_reports_its_clearance_on_a_line_with_a_tab() {
    let tabbed = Text {
        source: "\t始漢終",
        reading: 750,
        stops: &[4_000],
        measure: 20_000,
    };
    assert_eq!(
        tabbed.placements(),
        Ok(vec![
            (0, 4_000),
            (4_000, 1_250),
            (5_250, 1_250),
            (6_500, 1_000)
        ]),
    );
}

/// Each reading needs 1,000 units on both sides of a base that stands alone between the tabs and the edges of its line.
#[test]
fn a_base_alone_in_its_field_reports_its_own_advance() {
    let alone = |source: &str, stops: &[i32], cells| {
        Text {
            source,
            reading: 1_500,
            stops,
            measure: 20_000,
        }
        .placements_in(cells)
    };
    assert_eq!(
        alone("始\t漢", &[1_500], None),
        Ok(vec![(0, 1_000), (1_000, 0), (2_000, 1_000)])
    );
    for (stop, distance) in [(4_000, 1_000), (9_000, 6_000)] {
        assert_eq!(
            alone("漢\t漢", &[1_500, stop], None),
            Ok(vec![(1_000, 1_000), (3_000, distance), (stop, 1_000)])
        );
    }
    assert_eq!(
        alone("漢\t終", &[5_000], Some(9)),
        Ok(vec![(1_000, 1_000), (3_000, 2_000), (5_000, 4_000)])
    );
    assert_eq!(
        alone("漢\t", &[5_000], Some(2)),
        Ok(vec![(1_000, 1_000), (3_000, 2_000)])
    );
}

/// The reading keeps clear of the quarter em before `A`, so the clearance and the reduced quarter em both stand there.
#[test]
fn a_line_with_a_tab_keeps_its_reduction_beside_a_reading() {
    let tabbed = Text {
        source: "\t漢A字字字",
        reading: 750,
        stops: &[2_000],
        measure: 7_000,
    };
    assert_eq!(
        tabbed.placements(),
        Ok(vec![
            (0, 2_000),
            (2_000, 1_500),
            (3_375, 750),
            (4_000, 1_000),
            (5_000, 1_000),
            (6_000, 1_000)
        ]),
    );
}

/// Each reading reaches one unit past the head of a line that begins with the tab.
#[test]
fn a_reading_moves_its_base_past_a_tab_stop_in_one_repair() {
    for (stop, base) in [(999, 1_000), (4_999, 5_000), (499_999, 500_000)] {
        let tabbed = Text {
            source: "\t漢終",
            reading: base + 500,
            stops: &[stop],
            measure: 4_000_000,
        };
        assert_eq!(
            tabbed.placements(),
            Ok(vec![
                (0, base),
                (base, base + 1_000),
                (base + base + 1_000, 1_000)
            ]),
        );
    }
}

fn reading_before_a_stop(
    mode: WritingMode,
    remainder: Remainder,
    stops: &[i32],
) -> Result<Vec<(std::ops::Range<usize>, i32)>, FixtureError> {
    let annotation = ShapedText::new(
        "かんじ",
        Size::square(335)?,
        Frame::FullEm,
        [
            Cluster::new(0..3, InlineExtent::from_units(335)),
            Cluster::new(3..6, InlineExtent::from_units(335)),
            Cluster::new(6..9, InlineExtent::from_units(331)),
        ],
    )?;
    let ruby = Ruby::new(RubyKind::Mono, 3..6, annotation, [RubyRun::new(3..6, 0..9)])?;
    let stops = stops
        .iter()
        .map(|stop| TabStop::new(InlineExtent::from_units(*stop), TabAlignment::Start))
        .collect::<Result<Vec<_>, _>>()?;
    let text = shaped("始漢あ\t終字", 1_000, 1_000)?;
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(24_000))
        .alignment(Alignment::Start)
        .writing_mode(mode)
        .constructs([Construct::ruby(ruby)])
        .tab_stops(stops)
        .build()?;
    let style = Style::builder()
        .remainder(remainder)
        .build()
        .map_err(|error| error.to_string())?;
    let layout = jlreq_core::compose(&paragraph, &style)?;
    Ok(layout
        .lines()
        .iter()
        .map(|line| (line.range(), line.inline_extent().units()))
        .collect())
}

#[test]
fn mono_ruby_rounding_decides_whether_the_tab_reaches_the_stop() {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let leading = |stops: &[i32]| reading_before_a_stop(mode, Remainder::Leading, stops);
        assert_eq!(leading(&[3_001]), Ok(vec![(0..9, 3_001), (9..16, 5_001)]));
        assert_eq!(leading(&[3_001, 7_500]), Ok(vec![(0..16, 9_500)]));
        assert_eq!(leading(&[3_002]), Ok(vec![(0..16, 5_002)]));
        assert_eq!(leading(&[3_000]), Ok(vec![(0..9, 3_001), (9..16, 5_000)]));
        assert_eq!(
            reading_before_a_stop(mode, Remainder::Trailing, &[3_001]),
            Ok(vec![(0..16, 5_001)])
        );
    }
}

/// `漢A` ends 50 units past the stop, and the line could reduce its spacing by more than that.
#[test]
fn a_tab_starts_a_line_when_the_natural_spacing_has_passed_its_stop() {
    let tabbed = Text {
        source: "漢A\t字A字、字",
        reading: 900,
        stops: &[2_500],
        measure: 7_800,
    };
    assert_eq!(
        tabbed.placements(),
        Ok(vec![
            (400, 1_650),
            (2_050, 500),
            (0, 2_500),
            (2_500, 1_250),
            (3_750, 750),
            (4_500, 1_000),
            (5_500, 1_000),
            (6_500, 1_000)
        ]),
    );
}

/// The measures run from a line that can't hold its text to a line that holds it at the natural spacing.
#[test]
fn a_tab_at_the_head_of_a_line_only_moves_the_rest_of_the_line() {
    const STOP: i32 = 3_000;
    for neighbor in ["", "字", "あ", "A", "、", "。", "「", "」", "・", "…"] {
        let source = format!("始{neighbor}漢{neighbor}終");
        let behind_a_tab = format!("\t{source}");
        for reading in [250, 500, 750, 1_000] {
            for measure in (3_000..=7_000).step_by(125) {
                let plain = Text {
                    source: &source,
                    reading,
                    stops: &[],
                    measure,
                };
                let tabbed = Text {
                    source: &behind_a_tab,
                    stops: &[STOP],
                    measure: measure + STOP,
                    ..plain
                };
                let mut moved = vec![(0, STOP)];
                moved.extend(
                    plain
                        .placements()
                        .expect("a line without a tab")
                        .into_iter()
                        .map(|(inline, advance)| (inline + STOP, advance)),
                );
                assert_eq!(
                    tabbed.placements(),
                    Ok(moved),
                    "{source} with a reading of {reading} on a measure of {measure}"
                );
            }
        }
    }
}
