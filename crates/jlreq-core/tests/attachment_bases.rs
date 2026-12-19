// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Actual attachment producers retain their document-byte base associations.

use jlreq_core::style::JukugoRubyLayout;
use jlreq_core::{
    Cluster, Construct, Frame, InlineExtent, Paragraph, Ruby, RubyKind, RubyRun, ShapedText, Size,
    Style, WritingMode, compose,
};

const BASE: &str = "日本";
const BASE_MID: usize = 3;
const SHORT_READING: &str = "にほん";
const SHORT_MID: usize = 6;
const LONG_READING: &str = "にほんごは";
const LONG_MID: usize = 9;
const BASE_EM: i32 = 1_000;
const READING_EM: i32 = 500;
const MEASURE: i32 = 20_000;

#[derive(Debug)]
enum FixtureError {
    Input(jlreq_core::InputError),
    Style(jlreq_core::StyleError),
    Compose(jlreq_core::ComposeError),
    Mismatch(String),
    MissingAttachment,
}

impl core::fmt::Display for FixtureError {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(out),
            Self::Style(error) => error.fmt(out),
            Self::Compose(error) => error.fmt(out),
            Self::Mismatch(what) => out.write_str(what),
            Self::MissingAttachment => out.write_str("the producer emitted no attachment"),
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

macro_rules! ensure_eq {
    ($actual:expr, $expected:expr, $($context:tt)+) => {{
        let observed = &$actual;
        let required = &$expected;
        if observed != required {
            return Err(FixtureError::Mismatch(format!(
                "{}: observed {observed:?}, expected {required:?}", format_args!($($context)+)
            )));
        }
    }};
}

const RUBY_CASES: [(RubyKind, &str, usize, JukugoRubyLayout, bool); 5] = [
    (
        RubyKind::Group,
        SHORT_READING,
        SHORT_MID,
        JukugoRubyLayout::Group,
        true,
    ),
    (
        RubyKind::Mono,
        SHORT_READING,
        SHORT_MID,
        JukugoRubyLayout::Group,
        false,
    ),
    (
        RubyKind::Jukugo,
        SHORT_READING,
        SHORT_MID,
        JukugoRubyLayout::Group,
        false,
    ),
    (
        RubyKind::Jukugo,
        LONG_READING,
        LONG_MID,
        JukugoRubyLayout::Group,
        true,
    ),
    (
        RubyKind::Jukugo,
        LONG_READING,
        LONG_MID,
        JukugoRubyLayout::Phonetic,
        false,
    ),
];

fn shaped(text: &str, em: i32) -> Result<ShapedText, jlreq_core::InputError> {
    ShapedText::new(
        text,
        Size::square(em)?,
        Frame::FullEm,
        text.char_indices()
            .map(|(start, _)| start)
            .zip(
                text.char_indices()
                    .map(|(start, _)| start)
                    .skip(1)
                    .chain([text.len()]),
            )
            .map(|(start, end)| Cluster::new(start..end, InlineExtent::from_units(em))),
    )
}

#[test]
fn every_ruby_producer_records_its_actual_run_or_group_base() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for (kind, reading, split, layout, grouped) in RUBY_CASES {
            let runs = if kind == RubyKind::Group {
                vec![RubyRun::new(0..BASE.len(), 0..reading.len())]
            } else {
                vec![
                    RubyRun::new(0..BASE_MID, 0..split),
                    RubyRun::new(BASE_MID..BASE.len(), split..reading.len()),
                ]
            };
            let ruby = Ruby::new(kind, 0..BASE.len(), shaped(reading, READING_EM)?, runs)?;
            let paragraph =
                Paragraph::builder(shaped(BASE, BASE_EM)?, InlineExtent::from_units(MEASURE))
                    .writing_mode(mode)
                    .constructs([Construct::ruby(ruby)])
                    .build()?;
            let style = Style::builder().jukugo_ruby_layout(layout).build()?;
            let output = compose(&paragraph, &style)?;
            let attachments: Vec<_> = output
                .lines()
                .iter()
                .flat_map(jlreq_core::Line::attachments)
                .collect();
            ensure_eq!(
                attachments.len(),
                reading.chars().count(),
                "{kind:?} {layout:?} {mode:?}"
            );
            for attachment in attachments {
                let expected = if grouped {
                    0..BASE.len()
                } else if attachment.range().start < split {
                    0..BASE_MID
                } else {
                    BASE_MID..BASE.len()
                };
                ensure_eq!(
                    attachment.base_range(),
                    expected,
                    "{kind:?} {layout:?} {mode:?}: {attachment:?}"
                );
            }
            let report = jlreq_core::verify::inspect(&output, &paragraph);
            if !report.is_sound() {
                return Err(FixtureError::Mismatch(report.to_string()));
            }
        }
    }
    Ok(())
}

#[test]
fn repeated_marks_and_attached_runs_record_their_exact_base() -> Result<(), FixtureError> {
    for construct in [
        Construct::emphasis_dots(0..BASE.len(), '・'),
        Construct::reference_mark(0..BASE.len(), shaped("※", READING_EM)?),
        Construct::script(0..BASE.len(), shaped("2", READING_EM)?),
    ] {
        let repeated = construct.kind() == "emphasis-dots";
        let paragraph =
            Paragraph::builder(shaped(BASE, BASE_EM)?, InlineExtent::from_units(MEASURE))
                .constructs([construct])
                .build()?;
        let output = compose(&paragraph, &Style::default())?;
        let attachments: Vec<_> = output
            .lines()
            .iter()
            .flat_map(jlreq_core::Line::attachments)
            .collect();
        if repeated {
            let bases: Vec<_> = attachments
                .iter()
                .map(|attachment| attachment.base_range())
                .collect();
            ensure_eq!(
                bases,
                [0..BASE_MID, BASE_MID..BASE.len()],
                "each emphasis mark owns one base"
            );
        } else {
            ensure_eq!(
                attachments
                    .first()
                    .ok_or(FixtureError::MissingAttachment)?
                    .base_range(),
                0..BASE.len(),
                "an attached run owns the full base"
            );
        }
        let report = jlreq_core::verify::inspect(&output, &paragraph);
        if !report.is_sound() {
            return Err(FixtureError::Mismatch(report.to_string()));
        }
    }
    Ok(())
}
