// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Western ruby preserves word spacing and annotation orientation.

use jlreq_core::{
    Alignment, Cluster, ClusterRole, Construct, CoordinateTransform, Frame, InlineExtent,
    Paragraph, Ruby, RubyKind, RubyRun, ShapedText, Size, Style, WritingMode,
    style::GroupRubyDistribution,
};

#[derive(Debug)]
enum FixtureError {
    Input(jlreq_core::InputError),
    Style(jlreq_core::StyleError),
    Compose(jlreq_core::ComposeError),
}

impl core::fmt::Display for FixtureError {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(out),
            Self::Style(error) => error.fmt(out),
            Self::Compose(error) => error.fmt(out),
        }
    }
}

impl From<jlreq_core::InputError> for FixtureError {
    fn from(error: jlreq_core::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<jlreq_core::StyleError> for FixtureError {
    fn from(error: jlreq_core::StyleError) -> Self {
        Self::Style(error)
    }
}

impl From<jlreq_core::ComposeError> for FixtureError {
    fn from(error: jlreq_core::ComposeError) -> Self {
        Self::Compose(error)
    }
}

fn shape(
    source: &str,
    frame: Frame,
    advance: i32,
    em: i32,
) -> Result<ShapedText, jlreq_core::InputError> {
    ShapedText::new(
        source,
        Size::square(em)?,
        frame,
        source
            .char_indices()
            .map(|(start, _)| start)
            .zip(
                source
                    .char_indices()
                    .map(|(start, _)| start)
                    .skip(1)
                    .chain([source.len()]),
            )
            .map(|(start, end)| Cluster::new(start..end, InlineExtent::from_units(advance))),
    )
}

fn group(
    base: ShapedText,
    reading: ShapedText,
    mode: WritingMode,
    distribution: GroupRubyDistribution,
) -> Result<jlreq_core::Layout, FixtureError> {
    let range = 0..base.source().len();
    let annotation = 0..reading.source().len();
    let ruby = Ruby::new(
        RubyKind::Group,
        range.clone(),
        reading,
        [RubyRun::new(range, annotation)],
    )?;
    let paragraph = Paragraph::builder(base, InlineExtent::from_units(20_000))
        .constructs([Construct::ruby(ruby)])
        .writing_mode(mode)
        .alignment(Alignment::Start)
        .build()?;
    let style = Style::builder()
        .group_ruby_distribution(distribution)
        .build()?;
    Ok(jlreq_core::compose(&paragraph, &style)?)
}

macro_rules! shape {
    ($source:expr, $frame:expr, $advance:expr, $em:expr) => {
        shape($source, $frame, $advance, $em).expect("valid fixture shape")
    };
}

macro_rules! group {
    ($base:expr, $reading:expr, $mode:expr, $distribution:expr $(,)?) => {
        group($base, $reading, $mode, $distribution).expect("fixture fits composition limits")
    };
}

#[test]
fn western_group_readings_keep_their_supplied_word_spacing() {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for distribution in [GroupRubyDistribution::Jis, GroupRubyDistribution::Flush] {
            for word in ["ab", "12", "cm", "éa", "café", "a'b", "a‐b"] {
                let reading = shape!(word, Frame::Proportional, 500, 500);
                let width = i32::try_from(reading.clusters().len()).expect("short word") * 500;
                let layout = group!(
                    shape!("日本語", Frame::FullEm, 1_000, 1_000),
                    reading,
                    mode,
                    distribution,
                );
                let placements = layout.lines()[0].attachments();
                assert_eq!(
                    placements[0].inline().units(),
                    (3_000 - width) / 2,
                    "{word} {mode:?} {distribution:?}"
                );
                assert!(
                    placements
                        .windows(2)
                        .all(|pair| pair[1].inline().units() - pair[0].inline().units()
                            == pair[0].advance().units()),
                    "{word} keeps every internal glyph advance"
                );
            }
        }
    }
}

#[test]
fn western_base_words_reserve_outer_room_without_opening_letters() {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for distribution in [GroupRubyDistribution::Jis, GroupRubyDistribution::Flush] {
            let layout = group!(
                shape!("ab", Frame::Proportional, 500, 1_000),
                shape!("にほんご", Frame::FullEm, 500, 500),
                mode,
                distribution,
            );
            let line = &layout.lines()[0];
            assert_eq!(
                line.clusters()
                    .iter()
                    .map(|one| one.inline().units())
                    .collect::<Vec<_>>(),
                [500, 1_000]
            );
            assert_eq!(
                line.attachments()
                    .iter()
                    .map(|one| one.inline().units())
                    .collect::<Vec<_>>(),
                [0, 500, 1_000, 1_500]
            );
            assert_eq!(line.inline_extent().units(), 2_000);
        }
    }
}

#[test]
fn mixed_readings_preserve_western_pairs_and_japanese_distribution() {
    let reading = ShapedText::new(
        "abあ",
        Size::square(500).expect("positive fixture size"),
        Frame::Proportional,
        [
            Cluster::new(0..1, InlineExtent::from_units(500)),
            Cluster::new(1..2, InlineExtent::from_units(500)),
            Cluster::new(2..5, InlineExtent::from_units(500)).with_frame(Frame::FullEm),
        ],
    )
    .expect("valid mixed reading");
    let layout = group!(
        shape!("日本語", Frame::FullEm, 1_000, 1_000),
        reading,
        WritingMode::HorizontalTb,
        GroupRubyDistribution::Jis,
    );
    assert_eq!(
        layout.lines()[0]
            .attachments()
            .iter()
            .map(|one| one.inline().units())
            .collect::<Vec<_>>(),
        [375, 875, 2_125]
    );
    let japanese = group!(
        shape!("日本", Frame::FullEm, 1_000, 1_000),
        shape!("にほ", Frame::Proportional, 500, 500),
        WritingMode::HorizontalTb,
        GroupRubyDistribution::Jis,
    );
    assert_eq!(
        japanese.lines()[0]
            .attachments()
            .iter()
            .map(|one| one.inline().units())
            .collect::<Vec<_>>(),
        [250, 1_250]
    );
    let units = ShapedText::new(
        "cm",
        Size::square(500).expect("positive fixture size"),
        Frame::Proportional,
        [
            Cluster::new(0..1, InlineExtent::from_units(500)).with_role(ClusterRole::UnitSymbol),
            Cluster::new(1..2, InlineExtent::from_units(500)).with_role(ClusterRole::UnitSymbol),
        ],
    )
    .expect("valid unit-symbol reading");
    let units = group!(
        shape!("日本", Frame::FullEm, 1_000, 1_000),
        units,
        WritingMode::HorizontalTb,
        GroupRubyDistribution::Jis,
    );
    assert_eq!(
        units.lines()[0]
            .attachments()
            .iter()
            .map(|one| one.inline().units())
            .collect::<Vec<_>>(),
        [500, 1_000]
    );
}

#[test]
fn word_spaces_keep_distribution_available_between_preserved_words() {
    for distribution in [GroupRubyDistribution::Jis, GroupRubyDistribution::Flush] {
        let layout = group!(
            shape!("日本語字", Frame::FullEm, 1_000, 1_000),
            shape!("ab cd", Frame::Proportional, 500, 500),
            WritingMode::HorizontalTb,
            distribution,
        );
        let reading = layout.lines()[0].attachments();
        assert_eq!(
            reading[1].inline().units() - reading[0].inline().units(),
            500
        );
        assert_eq!(
            reading[4].inline().units() - reading[3].inline().units(),
            500
        );
        assert!(reading[3].inline().units() - reading[1].inline().units() > 1_000);
    }
}

#[test]
fn phonetic_readings_rotate_while_emphasis_marks_stay_upright() {
    let annotation = shape!("ab", Frame::Proportional, 500, 500);
    let ruby = Ruby::new(
        RubyKind::Jukugo,
        0..6,
        annotation,
        [RubyRun::new(0..3, 0..1), RubyRun::new(3..6, 1..2)],
    )
    .expect("valid phonetic fixture");
    let paragraph = Paragraph::builder(
        shape!("日本", Frame::FullEm, 1_000, 1_000),
        InlineExtent::from_units(10_000),
    )
    .constructs([Construct::ruby(ruby), Construct::emphasis_dots(0..6, '•')])
    .writing_mode(WritingMode::VerticalRl)
    .alignment(Alignment::Start)
    .build()
    .expect("valid paragraph fixture");
    let style = Style::builder()
        .jukugo_ruby_layout(jlreq_core::style::JukugoRubyLayout::Phonetic)
        .build()
        .expect("valid style fixture");
    let layout = jlreq_core::compose(&paragraph, &style).expect("fixture fits composition limits");
    assert!(
        layout.lines()[0]
            .attachments()
            .iter()
            .all(|one| one.transform()
                == if one.symbol().is_some() {
                    CoordinateTransform::Identity
                } else {
                    CoordinateTransform::RotateClockwise
                })
    );
}

#[test]
fn shaped_annotations_follow_their_frame_or_the_turn_of_the_script_complex() {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let annotation = ShapedText::new(
            "abc",
            Size::square(500).expect("positive fixture size"),
            Frame::FullEm,
            [
                Cluster::new(0..1, InlineExtent::from_units(500)).with_frame(Frame::Proportional),
                Cluster::new(1..2, InlineExtent::from_units(500)),
                Cluster::new(2..3, InlineExtent::from_units(500)).with_frame(Frame::HalfEm),
            ],
        )
        .expect("valid mixed-frame reading");
        let ruby = Ruby::new(
            RubyKind::Mono,
            0..3,
            annotation.clone(),
            [RubyRun::new(0..3, 0..3)],
        )
        .expect("valid mono fixture");
        for construct in [
            Construct::ruby(ruby),
            Construct::script(0..3, annotation.clone()),
            Construct::reference_mark(0..3, annotation),
        ] {
            let script = construct.kind() == "script";
            let paragraph = Paragraph::builder(
                shape!("日", Frame::FullEm, 1_000, 1_000),
                InlineExtent::from_units(5_000),
            )
            .constructs([construct])
            .alignment(Alignment::Start)
            .writing_mode(mode)
            .build()
            .expect("valid paragraph fixture");
            let layout = jlreq_core::compose(&paragraph, &Style::jlreq_2020())
                .expect("fixture fits composition limits");
            let rotated = if mode == WritingMode::VerticalRl {
                CoordinateTransform::RotateClockwise
            } else {
                CoordinateTransform::Identity
            };
            assert_eq!(
                layout.lines()[0]
                    .attachments()
                    .iter()
                    .map(jlreq_core::Attachment::transform)
                    .collect::<Vec<_>>(),
                if script {
                    [rotated; 3]
                } else {
                    [
                        rotated,
                        CoordinateTransform::Identity,
                        CoordinateTransform::Identity,
                    ]
                }
            );
        }
    }
}
