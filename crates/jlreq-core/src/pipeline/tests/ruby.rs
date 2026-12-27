// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Ruby: span visitation, group-ruby distribution and overhang, neighbor allowances, and phonetic jukugo plans.

use alloc::{format, string::String, vec, vec::Vec};

use crate::construct::{Construct, RubyKind, RubyRun};
use crate::paragraph::Paragraph;
use crate::pipeline::composition::{LineContext, ParagraphInput};
use crate::pipeline::ruby::{
    GroupRubyOnLine, PhoneticEdges, PhoneticJukugoRun, RubySide, apportion_phonetic_expansion,
    build_phonetic_jukugo_plan, group_ruby_base_plan, phonetic_jukugo_plan, ruby_base_width,
    ruby_boundary_separation_after, ruby_neighbor_overhang_allowance, ruby_span_overhang,
    visit_ruby_spans,
};
use crate::style::{Remainder, Style};

use super::{ruby, styled_line, text};

#[derive(Debug)]
enum NestedFixtureError {
    Input(crate::InputError),
    Compose(crate::ComposeError),
    Style(crate::style::StyleError),
    Missing(&'static str),
    Difference { actual: String, expected: String },
}

impl core::fmt::Display for NestedFixtureError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::Style(error) => error.fmt(formatter),
            Self::Missing(message) => formatter.write_str(message),
            Self::Difference { actual, expected } => {
                write!(formatter, "actual {actual}, expected {expected}")
            },
        }
    }
}

impl From<crate::InputError> for NestedFixtureError {
    fn from(error: crate::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<crate::ComposeError> for NestedFixtureError {
    fn from(error: crate::ComposeError) -> Self {
        Self::Compose(error)
    }
}

impl From<crate::style::StyleError> for NestedFixtureError {
    fn from(error: crate::style::StyleError) -> Self {
        Self::Style(error)
    }
}

fn matching<T: core::fmt::Debug + PartialEq + ?Sized>(
    actual: &T,
    expected: &T,
) -> Result<(), NestedFixtureError> {
    if actual == expected {
        Ok(())
    } else {
        Err(NestedFixtureError::Difference {
            actual: format!("{actual:?}"),
            expected: format!("{expected:?}"),
        })
    }
}

/// A JIS reading assigns one share to each edge and two to each interior gap.
#[test]
fn ruby_on_a_furiwake_tail_uses_the_members_body() -> Result<(), NestedFixtureError> {
    use crate::axis::BlockExtent;
    use crate::model::WritingMode;
    use crate::paragraph::Break;

    for mode in WritingMode::ALL {
        assert_nested_ruby_body(
            Construct::furiwake(0..6, 2, BlockExtent::zero()),
            vec![Break::allowed(3)],
            mode,
        )?;
    }
    Ok(())
}

#[test]
fn ruby_on_a_tate_chu_yoko_tail_uses_the_members_projection() -> Result<(), NestedFixtureError> {
    assert_nested_ruby_body(
        Construct::tate_chu_yoko(0..6),
        Vec::new(),
        crate::WritingMode::VerticalRl,
    )
}

fn assert_nested_ruby_body(
    structure: Construct,
    breaks: Vec<crate::Break>,
    mode: crate::WritingMode,
) -> Result<(), NestedFixtureError> {
    let layout = nested_ruby_layout(
        (structure, breaks),
        mode,
        3..6,
        crate::InlineExtent::from_units(500),
    )?;
    matching(&layout.lines().len(), &1_usize)?;
    let line = layout
        .lines()
        .first()
        .ok_or(NestedFixtureError::Missing("one nested line"))?;
    matching(&line.attachments().len(), &1_usize)?;
    let attachment = line
        .attachments()
        .first()
        .ok_or(NestedFixtureError::Missing("one nested attachment"))?;
    matching(&attachment.inline(), &crate::InlineOffset::from_units(250))?;
    matching(
        &line.inline_extent(),
        &crate::InlineExtent::from_units(2_000),
    )?;
    Ok(())
}

fn nested_ruby_layout(
    structure: (Construct, Vec<crate::Break>),
    mode: crate::WritingMode,
    base: core::ops::Range<usize>,
    reading_width: crate::InlineExtent,
) -> Result<crate::Layout, NestedFixtureError> {
    use crate::axis::InlineExtent;
    use crate::construct::Ruby;
    use crate::model::{Cluster, Frame, ShapedText, Size};

    let annotation = ShapedText::new(
        "に",
        Size::square(500)?,
        Frame::FullEm,
        [Cluster::new(0..3, reading_width)],
    )?;
    let reading = Ruby::new(
        RubyKind::Group,
        base.clone(),
        annotation,
        [RubyRun::new(base, 0..3)],
    )?;
    let paragraph = Paragraph::builder(text("日日日")?, InlineExtent::from_units(10_000))
        .writing_mode(mode)
        .breaks(structure.1)
        .constructs([structure.0, Construct::ruby(reading)])
        .build()?;
    Ok(crate::pipeline::composition::Composer::new().compose(&paragraph, &Style::default())?)
}

fn matching_nested_geometry(
    layout: &crate::Layout,
    positions: &[crate::InlineOffset],
    reading: crate::InlineOffset,
    extent: crate::InlineExtent,
) -> Result<(), NestedFixtureError> {
    matching(&layout.lines().len(), &1_usize)?;
    let line = layout
        .lines()
        .first()
        .ok_or(NestedFixtureError::Missing("one nested line"))?;
    matching(&line.inline_extent(), &extent)?;
    matching(&line.attachments().len(), &1_usize)?;
    let attachment = line
        .attachments()
        .first()
        .ok_or(NestedFixtureError::Missing("one reading"))?;
    matching(&attachment.inline(), &reading)?;
    let actual: Vec<_> = line
        .clusters()
        .iter()
        .map(crate::ClusterPlacement::inline)
        .collect();
    matching(actual.as_slice(), positions)
}

#[test]
fn parallel_ruby_tabs_preserve_enclosure_horizontal() -> Result<(), NestedFixtureError> {
    check_parallel_ruby_tabs(crate::WritingMode::HorizontalTb)
}

#[test]
fn parallel_ruby_tabs_preserve_enclosure_vertical() -> Result<(), NestedFixtureError> {
    check_parallel_ruby_tabs(crate::WritingMode::VerticalRl)
}

fn check_parallel_ruby_tabs(mode: crate::WritingMode) -> Result<(), NestedFixtureError> {
    use crate::axis::{InlineExtent, InlineOffset};
    use crate::paragraph::TabAlignment;

    for alignment in [TabAlignment::Start, TabAlignment::End] {
        let layout = parallel_ruby_tab_layout(mode, alignment)?;
        matching(&layout.diagnostics().is_empty(), &true)?;
        let [line] = layout.lines() else {
            return Err(NestedFixtureError::Missing("one parallel ruby tab line"));
        };
        let [first, second, _, tail] = line.clusters() else {
            return Err(NestedFixtureError::Missing(
                "four parallel ruby tab clusters",
            ));
        };
        matching(&first.inline(), &second.inline())?;
        matching(&(first.block() != second.block()), &true)?;
        if alignment == TabAlignment::Start {
            matching(&tail.inline(), &InlineOffset::from_units(4_000))?;
        } else {
            let body_end = tail.inline().advanced_by(InlineExtent::from_units(1_000));
            matching(&body_end, &InlineOffset::from_units(4_000))?;
        }
        let [reading] = line.attachments() else {
            return Err(NestedFixtureError::Missing("one parallel ruby tab reading"));
        };
        let reading_end = reading.inline().advanced_by(reading.advance());
        let line_end = line.inline_origin().advanced_by(line.inline_extent());
        let precedes_line = reading.inline() < line.inline_origin();
        let exceeds_line = reading_end > line_end;
        if precedes_line || exceeds_line {
            return Err(NestedFixtureError::Difference {
                actual: format!(
                    "{mode:?} {alignment:?} reading {:?}..{reading_end:?}",
                    reading.inline()
                ),
                expected: format!(
                    "reading enclosed by line {:?}..{line_end:?}",
                    line.inline_origin()
                ),
            });
        }
    }
    Ok(())
}

fn parallel_ruby_tab_layout(
    mode: crate::WritingMode,
    alignment: crate::TabAlignment,
) -> Result<crate::Layout, NestedFixtureError> {
    ruby_tab_layout(
        (
            "ab\tc",
            0..4,
            Some(Construct::warichu(0..2)),
            crate::InlineExtent::from_units(4_000),
        ),
        mode,
        alignment,
        crate::InlineExtent::from_units(10),
    )
}

type RubyTabFixture = (
    &'static str,
    core::ops::Range<usize>,
    Option<Construct>,
    crate::InlineExtent,
);

fn ruby_tab_fixtures() -> [RubyTabFixture; 4] {
    use crate::InlineExtent;

    [
        ("a\tb", 2..3, None, InlineExtent::from_units(1_500)),
        ("a\t", 0..2, None, InlineExtent::from_units(4_000)),
        ("\t", 0..1, None, InlineExtent::from_units(4_000)),
        (
            "ab\tc",
            0..4,
            Some(Construct::warichu(0..2)),
            InlineExtent::from_units(4_000),
        ),
    ]
}

fn ruby_tab_alignments() -> [crate::TabAlignment; 4] {
    let alignments = [
        crate::TabAlignment::Start,
        crate::TabAlignment::Center,
        crate::TabAlignment::End,
        crate::TabAlignment::Character('b'),
    ];
    for alignment in alignments {
        match alignment {
            crate::TabAlignment::Start
            | crate::TabAlignment::Center
            | crate::TabAlignment::End
            | crate::TabAlignment::Character(_) => {},
        }
    }
    alignments
}

#[test]
fn ruby_tabs_endpoints_keep_readings_inside_the_line() -> Result<(), NestedFixtureError> {
    let mut failures = Vec::new();
    for fixture in ruby_tab_fixtures() {
        for mode in crate::WritingMode::ALL {
            for alignment in ruby_tab_alignments() {
                let layout = ruby_tab_layout(
                    fixture.clone(),
                    mode,
                    alignment,
                    crate::InlineExtent::from_units(10),
                )?;
                matching(&layout.diagnostics().is_empty(), &true)?;
                let [line] = layout.lines() else {
                    return Err(NestedFixtureError::Missing("one tab endpoint line"));
                };
                let [reading] = line.attachments() else {
                    return Err(NestedFixtureError::Missing("one tab endpoint reading"));
                };
                let reading_end = reading.inline().advanced_by(reading.advance());
                let line_end = line.inline_origin().advanced_by(line.inline_extent());
                let precedes_line = reading.inline() < line.inline_origin();
                let exceeds_line = reading_end > line_end;
                if precedes_line || exceeds_line {
                    failures.push(format!(
                        "{:?} {mode:?} {alignment:?}: reading {:?}..{reading_end:?}, line {:?}..{line_end:?}",
                        fixture.0, reading.inline(), line.inline_origin()
                    ));
                }
            }
        }
    }
    matching(failures.as_slice(), &[])
}

#[test]
fn ruby_tabs_ignore_unresolved_shaped_tab_advances() -> Result<(), NestedFixtureError> {
    use crate::InlineExtent;

    let mut failures = Vec::new();
    for fixture in ruby_tab_fixtures() {
        for mode in crate::WritingMode::ALL {
            for alignment in ruby_tab_alignments() {
                let baseline =
                    ruby_tab_layout(fixture.clone(), mode, alignment, InlineExtent::zero())?;
                for shaped in [InlineExtent::from_units(10), InlineExtent::from_units(100)] {
                    let actual = ruby_tab_layout(fixture.clone(), mode, alignment, shaped)?;
                    if actual != baseline {
                        failures.push(format!(
                            "{:?} {mode:?} {alignment:?}: shaped tab {shaped:?} changes layout",
                            fixture.0
                        ));
                    }
                }
            }
        }
    }
    matching(failures.as_slice(), &[])
}

/// The edge, cluster, reading and two tab inspections cost five transitions.
/// Measurement and placement each charge one repair.
#[test]
fn ruby_tabs_charge_each_part_of_the_measurement() -> Result<(), NestedFixtureError> {
    use crate::axis::InlineExtent;
    use crate::limits::CompositionResource;
    use crate::paragraph::TabAlignment;

    for mode in crate::WritingMode::ALL {
        let tab = ("\t", 0..1, None, InlineExtent::from_units(5_000));
        let exact = RubyTabSettings {
            tab_advance: InlineExtent::zero(),
            measure: InlineExtent::from_units(5_001),
            transition_limit: 7,
        };
        for (transition_limit, observed) in [(0, 1), (1, 3), (2, 3), (3, 5), (4, 5), (5, 6), (6, 7)]
        {
            let limits = RubyTabSettings {
                transition_limit,
                ..exact
            };
            let error =
                match ruby_tab_layout_in_measure(tab.clone(), mode, TabAlignment::Start, limits) {
                    Err(NestedFixtureError::Compose(error)) => error,
                    Err(error) => return Err(error),
                    Ok(_) => return Err(NestedFixtureError::Missing("refused tab measurement")),
                };
            matching(
                &error.resource_limit(),
                &Some((
                    CompositionResource::SearchTransitions,
                    limits.transition_limit,
                    observed,
                )),
            )?;
        }
        let layout = ruby_tab_layout_in_measure(tab, mode, TabAlignment::Start, exact)?;
        matching(&layout.lines().len(), &1_usize)?;
    }
    Ok(())
}

#[test]
fn naturally_fitting_tabbed_ruby_adds_no_spurious_clearance() -> Result<(), NestedFixtureError> {
    use crate::axis::{InlineExtent, InlineOffset};
    use crate::paragraph::TabAlignment;

    for mode in crate::WritingMode::ALL {
        let layout = ruby_tab_layout_in_measure(
            (
                "ab\tc",
                0..4,
                Some(Construct::warichu(0..2)),
                InlineExtent::from_units(4_000),
            ),
            mode,
            TabAlignment::Start,
            RubyTabSettings {
                tab_advance: InlineExtent::from_units(10),
                measure: InlineExtent::from_units(5_500),
                transition_limit: JOINT_TRANSITION_LIMIT,
            },
        )?;
        matching(&layout.diagnostics().is_empty(), &true)?;
        let [line] = layout.lines() else {
            return Err(NestedFixtureError::Missing(
                "one naturally fitting tab line",
            ));
        };
        let [reading] = line.attachments() else {
            return Err(NestedFixtureError::Missing("one naturally fitting reading"));
        };
        matching(&line.inline_extent(), &InlineExtent::from_units(5_000))?;
        matching(&reading.inline(), &InlineOffset::zero())?;
    }
    Ok(())
}

#[test]
fn suppressed_spaces_keep_the_reading_clearance_for_each_ruby_kind()
-> Result<(), NestedFixtureError> {
    use crate::axis::InlineExtent;
    use crate::style::{
        GroupRubyDistribution::{Flush, Jis},
        RubyAlignment,
    };
    let cases: [(_, _, _, &[i32]); 5] = [
        (RubyKind::Group, Jis, "かな", &[200, 800]),
        (RubyKind::Group, Flush, "かな", &[0, 1_000]),
        (RubyKind::Mono, Flush, "かな", &[400, 600]),
        (RubyKind::Jukugo, Flush, "かな", &[400, 600]),
        (RubyKind::Jukugo, Flush, "かなた", &[100, 500, 900]),
    ];
    for mode in crate::WritingMode::ALL {
        for (kind, policy, source, positions) in cases {
            let end = positions
                .last()
                .and_then(|start| start.checked_add(200))
                .ok_or(NestedFixtureError::Missing("last reading position"))?;
            let shaped = joint_shaped_text(" ", 1_200, InlineExtent::from_units(1_200))?;
            let annotation = joint_shaped_text(source, 200, InlineExtent::from_units(200))?;
            let reading = crate::Ruby::new(
                kind,
                0..1,
                annotation,
                [RubyRun::new(0..1, 0..source.len())],
            )?;
            let paragraph = Paragraph::builder(shaped, InlineExtent::from_units(2_400))
                .writing_mode(mode)
                .constructs([Construct::ruby(reading.clone())])
                .build()?;
            let style = Style::builder()
                .group_ruby_distribution(policy)
                .ruby_alignment(RubyAlignment::Nakatsuki)
                .build()?;
            let clearance = ruby_span_overhang(
                ParagraphInput {
                    paragraph: &paragraph,
                    style: &style,
                },
                &GroupRubyOnLine {
                    ruby: &reading,
                    base: &(0..1),
                    annotation: &(0..source.len()),
                    line: &(0..1),
                },
            )?
            .ok_or(NestedFixtureError::Missing("space at line end"))?;
            let case = (mode, kind, policy, source);
            matching(
                &(case, clearance.leading, clearance.trailing),
                &(case, 0_i32, end),
            )?;
            let layout =
                crate::pipeline::composition::Composer::new().compose(&paragraph, &style)?;
            let [line] = layout.lines() else {
                return Err(NestedFixtureError::Missing(
                    "one line with a suppressed space",
                ));
            };
            matching(&(case, line.inline_extent().units()), &(case, end))?;
            let actual = line
                .attachments()
                .iter()
                .map(|a| a.inline().units())
                .collect::<Vec<_>>();
            matching(&(case, actual.as_slice()), &(case, positions))?;
        }
    }
    Ok(())
}

#[test]
fn ruby_on_suppressed_word_space_reserves_the_whole_reading() -> Result<(), NestedFixtureError> {
    use crate::axis::{InlineExtent, InlineOffset};
    use crate::construct::Ruby;
    use crate::model::{Cluster, Frame, ShapedText, Size};

    for (em, space, annotation_width, measure) in [
        (1_000_i32, 500_i32, 5_000_i32, 10_000_i32),
        (2_000_i32, 1_000_i32, 10_000_i32, 20_000_i32),
    ] {
        let shaped = ShapedText::new(
            " ",
            Size::square(em)?,
            Frame::Proportional,
            [Cluster::new(0..1, InlineExtent::from_units(space))],
        )?;
        let annotation = ShapedText::new(
            "r",
            Size::square(space)?,
            Frame::Proportional,
            [Cluster::new(
                0..1,
                InlineExtent::from_units(annotation_width),
            )],
        )?;
        let reading = Ruby::new(
            RubyKind::Group,
            0..1,
            annotation,
            [RubyRun::new(0..1, 0..1)],
        )?;
        let paragraph = Paragraph::builder(shaped, InlineExtent::from_units(measure))
            .constructs([Construct::ruby(reading)])
            .build()?;
        let style = Style::builder()
            .ruby_overhang_indent(crate::style::RubyOverhangIndent::Prohibited)
            .build()?;
        let layout = crate::pipeline::composition::Composer::new().compose(&paragraph, &style)?;
        matching(&layout.diagnostics().is_empty(), &true)?;
        let [line] = layout.lines() else {
            return Err(NestedFixtureError::Missing("one space ruby line"));
        };
        let [attachment] = line.attachments() else {
            return Err(NestedFixtureError::Missing("one space ruby reading"));
        };
        matching(&attachment.inline(), &InlineOffset::zero())?;
        matching(
            &attachment.advance(),
            &InlineExtent::from_units(annotation_width),
        )?;
        matching(
            &line.inline_extent(),
            &InlineExtent::from_units(annotation_width),
        )?;
    }
    Ok(())
}

#[test]
fn group_ruby_on_suppressed_edge_spaces_keeps_the_reading_inside_the_line()
-> Result<(), NestedFixtureError> {
    const READING_ADVANCE: i32 = 5_000;

    let style = joint_style(false)?;
    for mode in crate::WritingMode::ALL {
        for source in [" a", "a ", " a "] {
            let paragraph = edge_space_ruby_paragraph(
                source,
                mode,
                (crate::Frame::Proportional, None),
                READING_ADVANCE,
            )?;
            let expected_ranges = paragraph
                .text()
                .clusters()
                .iter()
                .map(crate::Cluster::range)
                .collect::<Vec<_>>();
            let layout =
                crate::pipeline::composition::Composer::new().compose(&paragraph, &style)?;
            matching(&layout.diagnostics().is_empty(), &true)?;
            let [line] = layout.lines() else {
                return Err(NestedFixtureError::Missing("one edge-space ruby line"));
            };
            let [attachment] = line.attachments() else {
                return Err(NestedFixtureError::Missing("one edge-space ruby reading"));
            };
            matching(&line.range(), &(0..source.len()))?;
            matching(
                &line
                    .clusters()
                    .iter()
                    .map(crate::ClusterPlacement::range)
                    .collect::<Vec<_>>(),
                &expected_ranges,
            )?;
            matching(&attachment.base_range(), &(0..source.len()))?;
            matching(&attachment.range(), &(0..1))?;
            matching(&attachment.advance().units(), &READING_ADVANCE)?;
            matching(&line.inline_extent().units(), &READING_ADVANCE)?;
            joint_readings_enclosed(line)?;
        }
    }
    Ok(())
}

#[test]
fn group_ruby_preserves_unsuppressed_spaces_and_underscores() -> Result<(), NestedFixtureError> {
    const SMALL_READING: i32 = 500;
    const INTERIOR_EXTENT: i32 = 2_500;
    const UNSUPPRESSED_EXTENT: i32 = 2_000;
    const SUPPRESSED_EXTENT: i32 = 1_000;

    let style = joint_style(false)?;
    for mode in crate::WritingMode::ALL {
        for (source, frame, role, expected) in [
            ("a b", crate::Frame::Proportional, None, INTERIOR_EXTENT),
            ("_a", crate::Frame::Proportional, None, UNSUPPRESSED_EXTENT),
            ("a_", crate::Frame::Proportional, None, UNSUPPRESSED_EXTENT),
            (" a ", crate::Frame::FullEm, None, UNSUPPRESSED_EXTENT),
            (
                " a ",
                crate::Frame::Proportional,
                Some(crate::ClusterRole::Formula),
                UNSUPPRESSED_EXTENT,
            ),
            (
                " a ",
                crate::Frame::Proportional,
                Some(crate::ClusterRole::Text),
                SUPPRESSED_EXTENT,
            ),
        ] {
            let paragraph = edge_space_ruby_paragraph(source, mode, (frame, role), SMALL_READING)?;
            let layout =
                crate::pipeline::composition::Composer::new().compose(&paragraph, &style)?;
            matching(&layout.diagnostics().is_empty(), &true)?;
            let [line] = layout.lines() else {
                return Err(NestedFixtureError::Missing(
                    "one controlled space ruby line",
                ));
            };
            matching(&line.inline_extent().units(), &expected)?;
            matching(&line.clusters().len(), &paragraph.text().clusters().len())?;
            joint_readings_enclosed(line)?;
        }
    }
    Ok(())
}

fn edge_space_ruby_paragraph(
    source: &str,
    mode: crate::WritingMode,
    (frame, space_role): (crate::Frame, Option<crate::ClusterRole>),
    reading_advance: i32,
) -> Result<Paragraph, NestedFixtureError> {
    const SOURCE_EM: i32 = 1_000;
    const SPACE_ADVANCE: i32 = 500;
    const MEASURE: i32 = 10_000;

    let clusters = source
        .char_indices()
        .map(|(start, character)| {
            let end = start
                .checked_add(character.len_utf8())
                .ok_or(NestedFixtureError::Missing("finite edge-space fixture"))?;
            let advance = if character == ' ' {
                SPACE_ADVANCE
            } else {
                SOURCE_EM
            };
            let cluster = crate::Cluster::new(start..end, crate::InlineExtent::from_units(advance));
            Ok(match space_role {
                Some(role) if character == ' ' => cluster.with_role(role),
                Some(_) | None => cluster,
            })
        })
        .collect::<Result<Vec<_>, NestedFixtureError>>()?;
    let shaped = crate::ShapedText::new(source, crate::Size::square(SOURCE_EM)?, frame, clusters)?;
    let annotation = joint_shaped_text(
        "r",
        SPACE_ADVANCE,
        crate::InlineExtent::from_units(reading_advance),
    )?;
    let reading = crate::Ruby::new(
        RubyKind::Group,
        0..source.len(),
        annotation,
        [RubyRun::new(0..source.len(), 0..1)],
    )?;
    Ok(
        Paragraph::builder(shaped, crate::InlineExtent::from_units(MEASURE))
            .writing_mode(mode)
            .constructs([Construct::ruby(reading)])
            .build()?,
    )
}

#[test]
fn wide_ruby_pressure_advances_the_consumed_unit_once() -> Result<(), NestedFixtureError> {
    use crate::axis::{Inline, InlineExtent, WideExtent, WideOffset};
    use crate::pipeline::composition::{LineBodyInput, render_line_body_with_pressure};
    use crate::trace::Trace;

    let pressure = i64::from(i32::MAX) + 1_000;
    for mode in crate::WritingMode::ALL {
        let paragraph = Paragraph::builder(text("日日日")?, InlineExtent::from_units(10_000))
            .writing_mode(mode)
            .constructs([Construct::warichu(0..6)])
            .build()?;
        let input = LineBodyInput {
            style: &Style::default(),
            paragraph: &paragraph,
            context: LineContext {
                start: 0,
                end: 3,
                index: 0,
            },
            advances: &[1_000_i32, 0_i32, 1_000_i32],
            adjustments: &[],
            initial_origin: WideOffset::zero(),
        };
        let baseline = render_line_body_with_pressure(&input, &[], &mut Trace::off())?;
        let held = [
            WideExtent::from_wide(pressure),
            WideExtent::zero(),
            WideExtent::zero(),
        ];
        let actual = render_line_body_with_pressure(&input, &held, &mut Trace::off())?;
        matching(
            &actual.placed.clusters.len(),
            &baseline.placed.clusters.len(),
        )?;
        matching(
            &actual.placed.clusters.get(..2),
            &baseline.placed.clusters.get(..2),
        )?;
        matching(
            &actual.placed.source_inline(0),
            &baseline.placed.source_inline(0),
        )?;
        matching(
            &actual.placed.source_inline(1),
            &baseline.placed.source_inline(1),
        )?;
        matching(
            &actual.placed.source_inline(2),
            &Some(WideOffset::<Inline>::from_wide(1_000 + pressure)),
        )?;
        matching(&actual.cursor, &WideOffset::from_wide(2_000 + pressure))?;
        let invalid = [
            WideExtent::from_wide(pressure),
            WideExtent::from_wide(1),
            WideExtent::zero(),
        ];
        match render_line_body_with_pressure(&input, &invalid, &mut Trace::off()) {
            Err(error) => matching(
                &error,
                &crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
            )?,
            Ok(_) => return Err(NestedFixtureError::Missing("unconsumed pressure refusal")),
        }
    }
    Ok(())
}

const TRACE_SOURCE_END: usize = 6;
const TRACE_SECOND_BASE: usize = 3;

struct RubyTraceBody {
    line: crate::Line,
    positions: Vec<crate::axis::WideOffset<crate::axis::Inline>>,
    context: LineContext,
}

fn collector_trace_annotation() -> Result<crate::ShapedText, NestedFixtureError> {
    Ok(crate::ShapedText::new(
        "に",
        crate::Size::square(500)?,
        crate::Frame::FullEm,
        [crate::Cluster::new(
            0..TRACE_SECOND_BASE,
            crate::InlineExtent::from_units(500),
        )],
    )?)
}

fn collector_trace_paragraph(mode: crate::WritingMode) -> Result<Paragraph, NestedFixtureError> {
    let source = crate::ShapedText::new(
        "日日",
        crate::Size::square(1_000)?,
        crate::Frame::FullEm,
        [
            crate::Cluster::new(0..TRACE_SECOND_BASE, crate::InlineExtent::from_units(1_000)),
            crate::Cluster::new(
                TRACE_SECOND_BASE..TRACE_SOURCE_END,
                crate::InlineExtent::from_units(1_000),
            ),
        ],
    )?;
    let first = crate::Ruby::new(
        RubyKind::Group,
        0..TRACE_SECOND_BASE,
        collector_trace_annotation()?,
        [RubyRun::new(0..TRACE_SECOND_BASE, 0..TRACE_SECOND_BASE)],
    )?;
    let second = crate::Ruby::new(
        RubyKind::Group,
        TRACE_SECOND_BASE..TRACE_SOURCE_END,
        collector_trace_annotation()?,
        [RubyRun::new(
            TRACE_SECOND_BASE..TRACE_SOURCE_END,
            0..TRACE_SECOND_BASE,
        )],
    )?;
    Ok(
        Paragraph::builder(source, crate::InlineExtent::from_units(8_000))
            .writing_mode(mode)
            .constructs([
                Construct::ruby(first),
                Construct::emphasis_dots(0..TRACE_SECOND_BASE, '﹅'),
                Construct::reference_mark(
                    TRACE_SECOND_BASE..TRACE_SOURCE_END,
                    collector_trace_annotation()?,
                ),
                Construct::ruby(second),
            ])
            .build()?,
    )
}

fn collector_trace_body(paragraph: &Paragraph) -> Result<RubyTraceBody, NestedFixtureError> {
    let context = LineContext {
        start: 0,
        end: paragraph.text().clusters().len(),
        index: 0,
    };
    let advances: Vec<_> = paragraph
        .text()
        .clusters()
        .iter()
        .map(|cluster| cluster.advance().units())
        .collect();
    let rendered = crate::pipeline::composition::render_line_body(
        &crate::pipeline::composition::LineBodyInput {
            style: &Style::default(),
            paragraph,
            context,
            advances: &advances,
            adjustments: &[],
            initial_origin: crate::axis::WideOffset::zero(),
        },
        &mut crate::trace::Trace::off(),
    )?;
    Ok(RubyTraceBody {
        line: crate::Line {
            range: 0..paragraph.text().source().len(),
            inline_origin: crate::InlineOffset::zero(),
            block_origin: crate::BlockOffset::zero(),
            inline_extent: crate::axis::WideOffset::zero()
                .extent_to(rendered.cursor)
                .narrow(),
            block_extent: rendered.block_extent,
            clusters: rendered.placed.clusters,
            attachments: Vec::new(),
            trims: Vec::new(),
        },
        positions: rendered.placed.exact_inline,
        context,
    })
}

fn collector_plan(
    input: ParagraphInput<'_>,
    body: &RubyTraceBody,
    limit: usize,
    overrides: Option<&crate::pipeline::placement::RubyDistributionOverrides>,
) -> Result<crate::pipeline::placement::PlannedRubyAttachments, crate::ComposeError> {
    crate::pipeline::placement::plan_ruby_attachments(
        &crate::pipeline::placement::RubyAttachmentsInput {
            paragraph: input.paragraph,
            style: input.style,
            context: body.context,
            line: crate::pipeline::placement::RubyLineView {
                source_range: body.line.range.clone(),
                clusters: &body.line.clusters,
                exact_inline: &body.positions,
            },
        },
        &crate::pipeline::placement::RubyTraceBudget {
            categories: crate::trace::Categories::RUBY,
            max_events: limit,
        },
        overrides,
    )
}

fn collector_trace_matches_legacy(
    paragraph: &Paragraph,
    body: &RubyTraceBody,
    limit: usize,
) -> Result<(), NestedFixtureError> {
    use crate::trace::{Categories, Trace};

    let style = Style::default();
    let categories = Categories::RUBY.with(Categories::ORNAMENT);
    let planned = collector_plan(
        ParagraphInput {
            paragraph,
            style: &style,
        },
        body,
        limit,
        None,
    )?;
    let mut legacy_line = body.line.clone();
    let mut saved_line = body.line.clone();
    let mut legacy_trace = Trace::with_categories(categories);
    legacy_trace.set_max_events(limit);
    legacy_trace.enter(crate::trace::Phase::Placement);
    let mut saved_trace = Trace::with_categories(categories);
    saved_trace.set_max_events(limit);
    saved_trace.enter(crate::trace::Phase::Placement);
    let legacy_extent = crate::pipeline::placement::place_attachments(
        crate::pipeline::placement::AttachmentInput {
            input: body.context.with_style(paragraph, &style),
            exact: crate::pipeline::placement::ExactLine {
                block_origin: crate::axis::WideOffset::zero(),
                positions: &body.positions,
                ruby: None,
            },
        },
        &mut legacy_line,
        &mut Vec::new(),
        &mut legacy_trace,
    )?;
    let saved_extent = crate::pipeline::placement::place_attachments(
        crate::pipeline::placement::AttachmentInput {
            input: body.context.with_style(paragraph, &style),
            exact: crate::pipeline::placement::ExactLine {
                block_origin: crate::axis::WideOffset::zero(),
                positions: &body.positions,
                ruby: Some(planned),
            },
        },
        &mut saved_line,
        &mut Vec::new(),
        &mut saved_trace,
    )?;
    matching(&saved_line, &legacy_line)?;
    matching(&saved_extent, &legacy_extent)?;
    matching(saved_trace.events(), legacy_trace.events())?;
    matching(&saved_trace.is_truncated(), &legacy_trace.is_truncated())
}

#[test]
fn phonetic_overrides_cannot_hide_a_base_outside_the_line() -> Result<(), NestedFixtureError> {
    use crate::style::JukugoRubyLayout;

    let annotation = ruby(
        RubyKind::Jukugo,
        0..6,
        "にほんごく",
        vec![RubyRun::new(0..3, 0..9), RubyRun::new(3..6, 9..15)],
    )?;
    let paragraph = Paragraph::builder(text("日本")?, crate::InlineExtent::from_units(10_000))
        .constructs([Construct::ruby(annotation)])
        .build()?;
    let phonetic = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .build()?;
    let mut body = collector_trace_body(&paragraph)?;
    let overrides = crate::pipeline::placement::RubyDistributionOverrides::new();
    let collect = |line: &RubyTraceBody| {
        collector_plan(
            ParagraphInput {
                paragraph: &paragraph,
                style: &phonetic,
            },
            line,
            8,
            Some(&overrides),
        )
    };
    let valid = collect(&body)?;
    matching(&valid.spans().count(), &2)?;
    body.context.end = 1;
    let outside = collect(&body);
    matching(
        &outside.map(|plan| plan.spans().count()),
        &Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        )),
    )
}

#[test]
fn checked_ruby_routes_agree_and_propagate_errors() -> Result<(), NestedFixtureError> {
    use crate::pipeline::ruby::visit_ruby_spans_overlapping;
    use crate::style::JukugoRubyLayout;
    for (kind, reading, split) in [
        (RubyKind::Mono, "にほんご", 6),
        (RubyKind::Jukugo, "にほんご", 6),
        (RubyKind::Jukugo, "にほんごく", 9),
    ] {
        let runs = vec![
            RubyRun::new(0..3, 0..split),
            RubyRun::new(3..6, split..reading.len()),
        ];
        let annotation = ruby(kind, 0..6, reading, runs)?;
        let paragraph = Paragraph::builder(text("日本")?, crate::InlineExtent::from_units(10_000))
            .constructs([Construct::ruby(annotation)])
            .build()?;
        let mut body = collector_trace_body(&paragraph)?;
        collector_trace_matches_legacy(&paragraph, &body, 8)?;
        let mut seen = Vec::new();
        let outcome = visit_ruby_spans_overlapping(
            ParagraphInput {
                paragraph: &paragraph,
                style: &Style::default(),
            },
            0,
            2,
            |_, base, range| {
                seen.push((base.clone(), range));
                Err(base)
            },
        );
        if split == 6 {
            matching(&outcome, &Err(0..3))?;
            matching(&seen, &vec![(0..3, 0..6)])?;
        } else {
            matching(&outcome, &Err(0..6))?;
            matching(&seen, &vec![(0..6, 0..reading.len())])?;
            let phonetic = Style::builder()
                .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
                .build()?;
            body.context.end = 1;
            match collector_plan(
                ParagraphInput {
                    paragraph: &paragraph,
                    style: &phonetic,
                },
                &body,
                8,
                None,
            ) {
                Err(error) => matching(
                    &error,
                    &crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
                )?,
                Ok(_) => {
                    return Err(NestedFixtureError::Missing(
                        "refusal for a base outside the line",
                    ));
                },
            }
        }
    }
    Ok(())
}

#[test]
fn saved_ruby_plans_preserve_interleaved_trace_budgets() -> Result<(), NestedFixtureError> {
    for mode in crate::WritingMode::ALL {
        let paragraph = collector_trace_paragraph(mode)?;
        let body = collector_trace_body(&paragraph)?;
        for limit in [0, 1, 3] {
            collector_trace_matches_legacy(&paragraph, &body, limit)?;
        }
    }
    Ok(())
}

fn ruby_tab_layout(
    fixture: RubyTabFixture,
    mode: crate::WritingMode,
    alignment: crate::TabAlignment,
    tab_advance: crate::InlineExtent,
) -> Result<crate::Layout, NestedFixtureError> {
    ruby_tab_layout_in_measure(
        fixture,
        mode,
        alignment,
        RubyTabSettings {
            tab_advance,
            measure: crate::InlineExtent::from_units(10_000),
            transition_limit: JOINT_TRANSITION_LIMIT,
        },
    )
}

#[derive(Clone, Copy)]
struct RubyTabSettings {
    tab_advance: crate::InlineExtent,
    measure: crate::InlineExtent,
    transition_limit: usize,
}

fn ruby_tab_layout_in_measure(
    (source, base, structure, stop): RubyTabFixture,
    mode: crate::WritingMode,
    alignment: crate::TabAlignment,
    settings: RubyTabSettings,
) -> Result<crate::Layout, NestedFixtureError> {
    use crate::axis::InlineExtent;
    use crate::construct::Ruby;
    use crate::model::{Cluster, Frame, ShapedText, Size};
    use crate::paragraph::TabStop;

    let shaped = ShapedText::new(
        source,
        Size::square(1_000)?,
        Frame::Proportional,
        source
            .bytes()
            .enumerate()
            .zip(1..=source.len())
            .map(|((index, byte), end)| {
                Cluster::new(
                    index..end,
                    if byte == b'\t' {
                        settings.tab_advance
                    } else {
                        InlineExtent::from_units(1_000)
                    },
                )
            }),
    )?;
    let annotation = ShapedText::new(
        "r",
        Size::square(500)?,
        Frame::Proportional,
        [Cluster::new(0..1, InlineExtent::from_units(5_000))],
    )?;
    let reading = Ruby::new(
        RubyKind::Group,
        base.clone(),
        annotation,
        [RubyRun::new(base, 0..1)],
    )?;
    let paragraph = Paragraph::builder(shaped, settings.measure)
        .writing_mode(mode)
        .constructs(structure.into_iter().chain([Construct::ruby(reading)]))
        .tab_stops([TabStop::new(stop, alignment)?])
        .build()?;
    let style = Style::builder()
        .ruby_overhang_indent(crate::style::RubyOverhangIndent::Prohibited)
        .hanging_punctuation(crate::style::HangingPunctuation::None)
        .build()?;
    Ok(joint_composer(settings.transition_limit).compose(&paragraph, &style)?)
}

fn joint_composer(transition_limit: usize) -> crate::pipeline::composition::Composer {
    let limits = crate::CompositionLimits::DEFAULT.with_max_search_transitions(transition_limit);
    crate::pipeline::composition::Composer::with_limits(limits)
}

#[test]
fn parallel_ruby_spans_keep_members_fixed_and_charge_outer_clearance()
-> Result<(), NestedFixtureError> {
    use crate::axis::BlockExtent;
    use crate::model::WritingMode;
    use crate::paragraph::Break;

    let cases = [
        (
            Construct::furiwake(0..6, 2, BlockExtent::zero()),
            vec![Break::allowed(3)],
            vec![0..3, 3..6],
            WritingMode::HorizontalTb,
        ),
        (
            Construct::furiwake(0..6, 2, BlockExtent::zero()),
            vec![Break::allowed(3)],
            vec![0..3, 3..6],
            WritingMode::VerticalRl,
        ),
        (
            Construct::warichu(0..6),
            Vec::new(),
            vec![0..3, 3..6, 0..6],
            WritingMode::HorizontalTb,
        ),
        (
            Construct::warichu(0..6),
            Vec::new(),
            vec![0..3, 3..6, 0..6],
            WritingMode::VerticalRl,
        ),
        (
            Construct::tate_chu_yoko(0..6),
            Vec::new(),
            vec![0..3, 3..6, 0..6],
            WritingMode::VerticalRl,
        ),
    ];
    for (structure, breaks, bases, mode) in cases {
        for base in bases {
            for (annotation_extent, ruby_inline, member_inline, next_inline, line_extent) in [
                (
                    crate::InlineExtent::from_units(500),
                    250_i32,
                    0_i32,
                    1_000_i32,
                    2_000_i32,
                ),
                (
                    crate::InlineExtent::from_units(1_500),
                    0_i32,
                    250_i32,
                    1_500_i32,
                    2_500_i32,
                ),
            ] {
                let layout = nested_ruby_layout(
                    (structure.clone(), breaks.clone()),
                    mode,
                    base.clone(),
                    annotation_extent,
                )?;
                matching_nested_geometry(
                    &layout,
                    &[
                        crate::InlineOffset::from_units(member_inline),
                        crate::InlineOffset::from_units(member_inline),
                        crate::InlineOffset::from_units(next_inline),
                    ],
                    crate::InlineOffset::from_units(ruby_inline),
                    crate::InlineExtent::from_units(line_extent),
                )?;
            }
        }
    }
    Ok(())
}

#[test]
fn nested_ruby_uses_the_consumed_outer_unit_and_projects_outlying_members()
-> Result<(), NestedFixtureError> {
    use crate::axis::{BlockExtent, InlineExtent};
    use crate::construct::Ruby;
    use crate::model::{Cluster, Frame, ShapedText, Size, WritingMode};
    use crate::paragraph::Break;

    let cases = [
        (
            vec![
                Construct::warichu(0..12),
                Construct::furiwake(3..9, 2, BlockExtent::zero()),
            ],
            6..9,
            InlineExtent::from_units(1_500),
            0_i32,
            2_250_i32,
            vec![Break::allowed(6)],
        ),
        (
            vec![
                Construct::furiwake(0..9, 2, BlockExtent::zero()),
                Construct::tate_chu_yoko(0..6),
            ],
            3..6,
            InlineExtent::from_units(500),
            1_250_i32,
            2_750_i32,
            vec![Break::allowed(6)],
        ),
        (
            vec![Construct::warichu(0..12)],
            3..9,
            InlineExtent::from_units(500),
            750_i32,
            2_000_i32,
            Vec::new(),
        ),
    ];
    for (mut structures, base, annotation_extent, reading_start, extent, breaks) in cases {
        let annotation = ShapedText::new(
            "に",
            Size::square(500)?,
            Frame::FullEm,
            [Cluster::new(0..3, annotation_extent)],
        )?;
        let reading = Ruby::new(
            RubyKind::Group,
            base.clone(),
            annotation,
            [RubyRun::new(base, 0..3)],
        )?;
        structures.push(Construct::ruby(reading));
        let paragraph = Paragraph::builder(text("日日日日")?, InlineExtent::from_units(10_000))
            .writing_mode(WritingMode::VerticalRl)
            .breaks(breaks)
            .constructs(structures)
            .build()?;
        let layout =
            crate::pipeline::composition::Composer::new().compose(&paragraph, &Style::default())?;
        let line = layout
            .lines()
            .first()
            .ok_or(NestedFixtureError::Missing("one nested line"))?;
        let attachment = line
            .attachments()
            .first()
            .ok_or(NestedFixtureError::Missing("one reading"))?;
        matching(&attachment.inline().units(), &reading_start)?;
        matching(&line.inline_extent().units(), &extent)?;
        matching(&layout.diagnostics().len(), &0_usize)?;
    }
    Ok(())
}

#[test]
fn parallel_phonetic_ruby_materializes_every_existing_run_or_group()
-> Result<(), NestedFixtureError> {
    use crate::axis::InlineExtent;
    use crate::model::WritingMode;
    use crate::style::JukugoRubyLayout;

    let style = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .build()?;
    for (reading, runs, expected_spans) in [
        (
            "にほんご",
            vec![RubyRun::new(0..3, 0..6), RubyRun::new(3..6, 6..12)],
            vec![(0..3, 0..6), (3..6, 6..12)],
        ),
        (
            "にほんごく",
            vec![RubyRun::new(0..3, 0..9), RubyRun::new(3..6, 9..15)],
            vec![(0..6, 0..15)],
        ),
    ] {
        let reading_construct = ruby(RubyKind::Jukugo, 0..6, reading, runs)?;
        let paragraph = Paragraph::builder(text("日本")?, InlineExtent::from_units(10_000))
            .writing_mode(WritingMode::VerticalRl)
            .constructs([
                Construct::tate_chu_yoko(0..6),
                Construct::ruby(reading_construct),
            ])
            .build()?;
        let mut spans = Vec::new();
        visit_ruby_spans(&paragraph, &style, |_, base, annotation| {
            spans.push((base, annotation));
        });
        matching(&spans, &expected_spans)?;
        let layout = crate::pipeline::composition::Composer::new().compose(&paragraph, &style)?;
        let line = layout
            .lines()
            .first()
            .ok_or(NestedFixtureError::Missing("one phonetic parallel line"))?;
        let ranges: Vec<_> = line
            .attachments()
            .iter()
            .map(crate::Attachment::range)
            .collect();
        let expected: Vec<_> = reading
            .char_indices()
            .map(|(start, character)| start..start + character.len_utf8())
            .collect();
        matching(&ranges, &expected)?;
        matching(&layout.diagnostics().len(), &0_usize)?;
    }
    Ok(())
}

const JOINT_FIRST_END: usize = 1;
const JOINT_SECOND_END: usize = 2;
const JOINT_FIELD_END: usize = 3;
const JOINT_BASE_EM: i32 = 1_000;
const JOINT_READING_EM: i32 = 500;
const JOINT_TAB_TARGET: i32 = 4_000;
const JOINT_MEASURE: i32 = 8_000;
const JOINT_TRANSITION_LIMIT: usize = 1_000;
const JOINT_WIDE_READING: i32 = 5_000;
const JOINT_START_FLOOR: i32 = 7_000;
const JOINT_END_FLOOR: i32 = 6_000;
const JOINT_UNIT_CELLS: u16 = 3;
const JOINT_TABBED_CELLS: u16 = 6;
const JOINT_SHARED_READING: i32 = 3_000;
const JOINT_SHARED_EXTENT: i32 = 6_000;
const JOINT_CENTER_DIVISOR: i32 = 2;

fn joint_shaped_text(
    source: &str,
    em: i32,
    advance: crate::InlineExtent,
) -> Result<crate::ShapedText, NestedFixtureError> {
    let clusters = source
        .char_indices()
        .map(|(start, character)| {
            let end = start
                .checked_add(character.len_utf8())
                .ok_or(NestedFixtureError::Missing("finite joint fixture range"))?;
            Ok(crate::Cluster::new(start..end, advance))
        })
        .collect::<Result<Vec<_>, NestedFixtureError>>()?;
    Ok(crate::ShapedText::new(
        source,
        crate::Size::square(em)?,
        crate::Frame::Proportional,
        clusters,
    )?)
}

fn joint_paragraph(
    source: &str,
    mode: crate::WritingMode,
    constructs: Vec<Construct>,
    alignment: crate::TabAlignment,
) -> Result<Paragraph, NestedFixtureError> {
    Ok(Paragraph::builder(
        joint_shaped_text(
            source,
            JOINT_BASE_EM,
            crate::InlineExtent::from_units(JOINT_BASE_EM),
        )?,
        crate::InlineExtent::from_units(JOINT_MEASURE),
    )
    .writing_mode(mode)
    .constructs(constructs)
    .tab_stops([crate::TabStop::new(
        crate::InlineExtent::from_units(JOINT_TAB_TARGET),
        alignment,
    )?])
    .build()?)
}

fn joint_style(phonetic: bool) -> Result<Style, NestedFixtureError> {
    let builder = Style::builder()
        .ruby_overhang_indent(crate::style::RubyOverhangIndent::Prohibited)
        .hanging_punctuation(crate::style::HangingPunctuation::None);
    Ok(if phonetic {
        builder
            .jukugo_ruby_layout(crate::style::JukugoRubyLayout::Phonetic)
            .build()?
    } else {
        builder.build()?
    })
}

fn joint_readings_enclosed(line: &crate::Line) -> Result<(), NestedFixtureError> {
    let end = line.inline_origin().advanced_by(line.inline_extent());
    for reading in line.attachments() {
        matching(&(reading.inline() >= line.inline_origin()), &true)?;
        matching(
            &(reading.inline().advanced_by(reading.advance()) <= end),
            &true,
        )?;
    }
    Ok(())
}

#[test]
fn joint_fixed_parallel_phonetic_keeps_per_run_readings() -> Result<(), NestedFixtureError> {
    let style = joint_style(true)?;
    for mode in crate::WritingMode::ALL {
        let reading = crate::Ruby::new(
            RubyKind::Jukugo,
            0..JOINT_SECOND_END,
            joint_shaped_text(
                "rr",
                JOINT_READING_EM,
                crate::InlineExtent::from_units(JOINT_BASE_EM),
            )?,
            [
                RubyRun::new(0..JOINT_FIRST_END, 0..JOINT_FIRST_END),
                RubyRun::new(
                    JOINT_FIRST_END..JOINT_SECOND_END,
                    JOINT_FIRST_END..JOINT_SECOND_END,
                ),
            ],
        )?;
        let paragraph = joint_paragraph(
            "ab\tc",
            mode,
            vec![
                Construct::warichu(0..JOINT_SECOND_END),
                Construct::ruby(reading),
            ],
            crate::TabAlignment::Start,
        )?;
        let layout = joint_composer(JOINT_TRANSITION_LIMIT).compose(&paragraph, &style)?;
        matching(&layout.diagnostics().is_empty(), &true)?;
        let [line] = layout.lines() else {
            return Err(NestedFixtureError::Missing("one fixed parallel joint line"));
        };
        check_joint_fixed_parallel_line(line)?;
    }
    Ok(())
}

fn check_joint_fixed_parallel_line(line: &crate::Line) -> Result<(), NestedFixtureError> {
    let [first, second, _, _] = line.clusters() else {
        return Err(NestedFixtureError::Missing(
            "complete fixed parallel members",
        ));
    };
    matching(&first.inline(), &second.inline())?;
    matching(&(first.block() != second.block()), &true)?;
    matching(&first.advance().units(), &JOINT_BASE_EM)?;
    matching(&second.advance().units(), &JOINT_BASE_EM)?;
    let [first_reading, second_reading] = line.attachments() else {
        return Err(NestedFixtureError::Missing("two retained per-run readings"));
    };
    matching(&first_reading.base_range(), &(0..JOINT_FIRST_END))?;
    matching(
        &second_reading.base_range(),
        &(JOINT_FIRST_END..JOINT_SECOND_END),
    )?;
    matching(&first_reading.inline(), &first.inline())?;
    matching(&second_reading.inline(), &second.inline())?;
    matching(&first_reading.advance().units(), &JOINT_BASE_EM)?;
    matching(&second_reading.advance().units(), &JOINT_BASE_EM)?;
    joint_readings_enclosed(line)
}

#[test]
fn joint_serial_phonetic_uses_each_tab_separated_body_anchor() -> Result<(), NestedFixtureError> {
    let style = joint_style(true)?;
    for mode in crate::WritingMode::ALL {
        let reading = crate::Ruby::new(
            RubyKind::Jukugo,
            0..JOINT_FIELD_END,
            joint_shaped_text(
                "rr",
                JOINT_READING_EM,
                crate::InlineExtent::from_units(JOINT_READING_EM),
            )?,
            [
                RubyRun::new(0..JOINT_SECOND_END, 0..JOINT_FIRST_END),
                RubyRun::new(
                    JOINT_SECOND_END..JOINT_FIELD_END,
                    JOINT_FIRST_END..JOINT_SECOND_END,
                ),
            ],
        )?;
        let paragraph = joint_paragraph(
            "a\tb",
            mode,
            vec![Construct::ruby(reading)],
            crate::TabAlignment::Start,
        )?;
        let layout = crate::pipeline::composition::Composer::new().compose(&paragraph, &style)?;
        matching(&layout.diagnostics().is_empty(), &true)?;
        let [line] = layout.lines() else {
            return Err(NestedFixtureError::Missing(
                "one serial joint phonetic line",
            ));
        };
        let [first, _, last] = line.clusters() else {
            return Err(NestedFixtureError::Missing("three serial joint members"));
        };
        let [first_reading, last_reading] = line.attachments() else {
            return Err(NestedFixtureError::Missing("two serial joint readings"));
        };
        matching(&first_reading.inline(), &first.inline())?;
        matching(&last_reading.inline(), &last.inline())?;
        matching(&last.inline().units(), &JOINT_TAB_TARGET)?;
        matching(
            &(first_reading.inline().advanced_by(first_reading.advance()) <= last_reading.inline()),
            &true,
        )?;
        joint_readings_enclosed(line)?;
    }
    Ok(())
}

#[test]
fn joint_ruby_keeps_tabbed_parallel_jidori_floors() -> Result<(), NestedFixtureError> {
    let style = joint_style(false)?;
    for mode in crate::WritingMode::ALL {
        for (range, cells, alignment, floor) in [
            (
                JOINT_FIRST_END..JOINT_FIELD_END,
                JOINT_UNIT_CELLS,
                crate::TabAlignment::Start,
                JOINT_START_FLOOR,
            ),
            (
                0..JOINT_FIELD_END,
                JOINT_TABBED_CELLS,
                crate::TabAlignment::End,
                JOINT_END_FLOOR,
            ),
        ] {
            let paragraph = joint_paragraph(
                "\tab",
                mode,
                vec![
                    Construct::warichu(JOINT_FIRST_END..JOINT_FIELD_END),
                    Construct::jidori(range, cells),
                    joint_jidori_reading()?,
                ],
                alignment,
            )?;
            let mut trace = crate::trace::Trace::with_categories(crate::trace::Categories::ALL);
            let layout = crate::pipeline::composition::Composer::new()
                .compose_traced(&paragraph, &style, &mut trace)?;
            let ordinary = crate::compose(&paragraph, &style)?;
            matching(&layout, &ordinary)?;
            let mut runs = trace.events().iter().filter_map(|event| {
                let crate::trace::Fact::Jidori {
                    construct,
                    cells: recorded,
                    ..
                } = event.fact()
                else {
                    return None;
                };
                Some((*construct, *recorded))
            });
            matching(&runs.next(), &Some((1, cells)))?;
            matching(&runs.next(), &None)?;
            matching(&layout.diagnostics().is_empty(), &true)?;
            let [line] = layout.lines() else {
                return Err(NestedFixtureError::Missing("one joint jidori line"));
            };
            let [_, first, second] = line.clusters() else {
                return Err(NestedFixtureError::Missing("retained joint jidori members"));
            };
            matching(&first.inline(), &second.inline())?;
            matching(&(first.block() != second.block()), &true)?;
            matching(&first.advance().units(), &JOINT_BASE_EM)?;
            matching(&second.advance().units(), &JOINT_BASE_EM)?;
            let target = match alignment {
                crate::TabAlignment::Start => first.inline(),
                crate::TabAlignment::End => first.inline().advanced_by(first.advance()),
                crate::TabAlignment::Center | crate::TabAlignment::Character(_) => {
                    return Err(NestedFixtureError::Missing("fixture alignment"));
                },
            };
            joint_target_matches(
                target.units(),
                (mode, alignment),
                &JointObservation {
                    line,
                    trace: &trace,
                    paragraph: &paragraph,
                    style: &style,
                },
            )?;
            matching(&(line.inline_extent().units() >= floor), &true)?;
            joint_readings_enclosed(line)?;
        }
    }
    Ok(())
}

fn joint_jidori_reading() -> Result<Construct, NestedFixtureError> {
    Ok(Construct::ruby(crate::Ruby::new(
        RubyKind::Group,
        JOINT_FIRST_END..JOINT_FIELD_END,
        joint_shaped_text(
            "r",
            JOINT_READING_EM,
            crate::InlineExtent::from_units(JOINT_WIDE_READING),
        )?,
        [RubyRun::new(
            JOINT_FIRST_END..JOINT_FIELD_END,
            0..JOINT_FIRST_END,
        )],
    )?))
}

#[test]
fn joint_duplicate_ruby_shares_clearance_without_losing_attachments()
-> Result<(), NestedFixtureError> {
    let style = joint_style(false)?;
    for mode in crate::WritingMode::ALL {
        for (widths, widest, extent) in [
            (
                [JOINT_SHARED_READING, JOINT_SHARED_READING],
                JOINT_SHARED_READING,
                JOINT_SHARED_EXTENT,
            ),
            (
                [JOINT_SHARED_READING, JOINT_WIDE_READING],
                JOINT_WIDE_READING,
                JOINT_START_FLOOR,
            ),
            (
                [JOINT_WIDE_READING, JOINT_SHARED_READING],
                JOINT_WIDE_READING,
                JOINT_START_FLOOR,
            ),
        ] {
            let control = joint_shared_readings(mode, &[widest], &style)?;
            let actual = joint_shared_readings(mode, &widths, &style)?;
            matching(&actual.diagnostics().is_empty(), &true)?;
            let ([expected], [line]) = (control.lines(), actual.lines()) else {
                return Err(NestedFixtureError::Missing("one shared-clearance line"));
            };
            matching(&line.inline_extent().units(), &extent)?;
            matching(&line.inline_extent(), &expected.inline_extent())?;
            matching(line.clusters(), expected.clusters())?;
            matching(&line.attachments().len(), &widths.len())?;
            for (reading, reading_units) in line.attachments().iter().zip(widths) {
                matching(&reading.base_range(), &(JOINT_FIRST_END..JOINT_FIELD_END))?;
                matching(&reading.range(), &(0..JOINT_FIRST_END))?;
                matching(&reading.advance().units(), &reading_units)?;
                let start = JOINT_TAB_TARGET
                    + (JOINT_BASE_EM - reading_units).div_euclid(JOINT_CENTER_DIVISOR);
                matching(&reading.inline().units(), &start)?;
            }
            joint_readings_enclosed(line)?;
        }
    }
    Ok(())
}

fn joint_shared_readings(
    mode: crate::WritingMode,
    widths: &[i32],
    style: &Style,
) -> Result<crate::Layout, NestedFixtureError> {
    let mut constructs = vec![Construct::warichu(JOINT_FIRST_END..JOINT_FIELD_END)];
    for reading_units in widths {
        constructs.push(Construct::ruby(crate::Ruby::new(
            RubyKind::Group,
            JOINT_FIRST_END..JOINT_FIELD_END,
            joint_shaped_text(
                "r",
                JOINT_READING_EM,
                crate::InlineExtent::from_units(*reading_units),
            )?,
            [RubyRun::new(
                JOINT_FIRST_END..JOINT_FIELD_END,
                0..JOINT_FIRST_END,
            )],
        )?));
    }
    let paragraph = joint_paragraph("\tab", mode, constructs, crate::TabAlignment::Start)?;
    shared_ruby_layout(&paragraph, style, widths.len())
}

/// One candidate, three clusters, the note, and four units for tab measurement cost nine.
/// Each reading adds a construct and each pass charges the shared site once.
fn shared_ruby_layout(
    paragraph: &Paragraph,
    style: &Style,
    readings: usize,
) -> Result<crate::Layout, NestedFixtureError> {
    let mut limit = 9_usize
        .checked_add(readings)
        .ok_or(NestedFixtureError::Missing("measurement budget"))?;
    let mut composer = crate::pipeline::composition::Composer::new();
    for _ in 0_usize..2 {
        let observed = limit
            .checked_add(1)
            .ok_or(NestedFixtureError::Missing("repair budget"))?;
        composer.set_limits(crate::CompositionLimits::DEFAULT.with_max_search_transitions(limit));
        let Err(error) = composer.compose(paragraph, style) else {
            return Err(NestedFixtureError::Missing("refused ruby repair"));
        };
        matching(
            &error.resource_limit(),
            &Some((
                crate::CompositionResource::SearchTransitions,
                limit,
                observed,
            )),
        )?;
        matching(&composer.search_transitions(), &limit)?;
        limit = observed;
    }
    composer.set_limits(crate::CompositionLimits::DEFAULT.with_max_search_transitions(limit));
    let layout = composer.compose(paragraph, style)?;
    matching(&composer.search_transitions(), &limit)?;
    Ok(layout)
}

struct JointObservation<'a> {
    line: &'a crate::Line,
    trace: &'a crate::trace::Trace,
    paragraph: &'a Paragraph,
    style: &'a Style,
}

fn joint_target_matches(
    target: i32,
    context: (crate::WritingMode, crate::TabAlignment),
    observed: &JointObservation<'_>,
) -> Result<(), NestedFixtureError> {
    if target == JOINT_TAB_TARGET {
        Ok(())
    } else {
        let (control, control_trace) = joint_without_ruby(observed)?;
        Err(NestedFixtureError::Difference {
            actual: format!(
                "{context:?} target={target}, line={:?}, events={:?}, NoRuby={control:?}, NoRubyEvents={:?}",
                observed.line,
                observed.trace.events(),
                control_trace.events()
            ),
            expected: format!("reachable tab target {JOINT_TAB_TARGET}"),
        })
    }
}

fn joint_without_ruby(
    observed: &JointObservation<'_>,
) -> Result<(crate::Layout, crate::trace::Trace), NestedFixtureError> {
    let source = observed.paragraph;
    let constructs = source
        .constructs()
        .iter()
        .filter(|construct| {
            !matches!(
                construct.structure(),
                crate::construct::ConstructKind::Ruby(_)
            )
        })
        .cloned();
    let control = Paragraph::builder(source.text().clone(), source.line_extent())
        .breaks(source.breaks().iter().copied())
        .constructs(constructs)
        .tab_stops(source.tab_stops().iter().copied())
        .first_line_indent(source.first_line_indent())
        .alignment(source.alignment())
        .writing_mode(source.writing_mode())
        .build()?;
    let mut trace = crate::trace::Trace::with_categories(crate::trace::Categories::ALL);
    let layout = crate::pipeline::composition::Composer::new().compose_traced(
        &control,
        observed.style,
        &mut trace,
    )?;
    Ok((layout, trace))
}

#[test]
fn ruby_span_visitation_switches_between_runs_groups_and_phonetic_layout() {
    use crate::style::JukugoRubyLayout;

    let per_run = ruby(
        RubyKind::Jukugo,
        0..6,
        "にほんご",
        vec![RubyRun::new(0..3, 0..6), RubyRun::new(3..6, 6..12)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::ruby(per_run)])
    .build()
    .expect("valid jukugo");
    let mut spans = Vec::new();
    visit_ruby_spans(&paragraph, &Style::default(), |_, base, annotation| {
        spans.push((base, annotation));
    });
    assert_eq!(spans, [(0..3, 0..6), (3..6, 6..12)]);

    let grouped = ruby(
        RubyKind::Jukugo,
        0..6,
        "にほんごく",
        vec![RubyRun::new(0..3, 0..9), RubyRun::new(3..6, 9..15)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let grouped_paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::ruby(grouped)])
    .build()
    .expect("valid grouped jukugo");
    spans.clear();
    visit_ruby_spans(
        &grouped_paragraph,
        &Style::default(),
        |_, base, annotation| {
            spans.push((base, annotation));
        },
    );
    assert_eq!(spans, [(0..6, 0..15)]);

    let phonetic = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .build()
        .expect("valid style");
    spans.clear();
    visit_ruby_spans(&grouped_paragraph, &phonetic, |_, base, annotation| {
        spans.push((base, annotation));
    });
    assert_eq!(spans, []);
    visit_ruby_spans(&paragraph, &phonetic, |_, base, annotation| {
        spans.push((base, annotation));
    });
    assert_eq!(spans, [(0..3, 0..6), (3..6, 6..12)]);
}

#[test]
fn group_ruby_distribution_and_overhang_have_exact_integer_geometry() {
    use crate::style::GroupRubyDistribution;

    let group = ruby(
        RubyKind::Group,
        0..6,
        "にほんご",
        vec![RubyRun::new(0..6, 0..12)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .constructs([Construct::ruby(group.clone())])
    .build()
    .expect("valid group ruby");
    let jis = group_ruby_base_plan(
        ParagraphInput {
            paragraph: &paragraph,
            style: &Style::default(),
        },
        &group,
        &(0..6),
        &(0..12),
    )
    .expect("valid group ruby ranges")
    .expect("annotation is wider than the base");
    assert_eq!(jis.base, 0..2);
    assert_eq!(jis.leading, 500_i32);
    assert_eq!(jis.trailing, 500_i32);
    assert_eq!(jis.gap_after(0), 1_000_i32);
    assert_eq!(jis.gap_after(1), 0_i32);

    let flush_style = Style::builder()
        .group_ruby_distribution(GroupRubyDistribution::Flush)
        .build()
        .expect("valid style");
    let flush = group_ruby_base_plan(
        ParagraphInput {
            paragraph: &paragraph,
            style: &flush_style,
        },
        &group,
        &(0..6),
        &(0..12),
    )
    .expect("valid flush group ruby ranges")
    .expect("flush distribution");
    assert_eq!(flush.leading, 0_i32);
    assert_eq!(flush.trailing, 0_i32);
    assert_eq!(flush.gap_after(0), 2_000_i32);
}

#[test]
fn mono_ruby_overhang_respects_the_selected_line() {
    let mono = ruby(RubyKind::Mono, 0..3, "にほ", vec![RubyRun::new(0..3, 0..6)])
        .expect("fixture ruby has valid base and reading associations");
    let mono_paragraph = Paragraph::builder(
        text("日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .constructs([Construct::ruby(mono.clone())])
    .build()
    .expect("valid mono ruby");
    assert!(
        group_ruby_base_plan(
            ParagraphInput {
                paragraph: &mono_paragraph,
                style: &Style::default()
            },
            &mono,
            &(0..3),
            &(0..6)
        )
        .expect("valid mono ruby ranges")
        .is_none()
    );
    let overhang = ruby_span_overhang(
        ParagraphInput {
            paragraph: &mono_paragraph,
            style: &Style::default(),
        },
        &GroupRubyOnLine {
            ruby: &mono,
            base: &(0..3),
            annotation: &(0..6),
            line: &(0..1),
        },
    )
    .expect("valid mono ruby span")
    .expect("mono annotation overhangs");
    assert_eq!(overhang.base, 0..1);
    assert_eq!(overhang.leading, 500_i32);
    assert_eq!(overhang.trailing, 500_i32);
    assert_eq!(overhang.ruby_em, 1_000_i32);
    assert!(
        ruby_span_overhang(
            ParagraphInput {
                paragraph: &mono_paragraph,
                style: &Style::default()
            },
            &GroupRubyOnLine {
                ruby: &mono,
                base: &(0..3),
                annotation: &(0..6),
                line: &(1..2)
            }
        )
        .expect("valid excluded mono ruby span")
        .is_none()
    );
}

#[test]
fn jukugo_base_distribution_requires_a_complete_nonphonetic_group() {
    use crate::style::JukugoRubyLayout;
    let jukugo = ruby(
        RubyKind::Jukugo,
        0..6,
        "にほんご",
        vec![RubyRun::new(0..3, 0..6), RubyRun::new(3..6, 6..12)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let jukugo_paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .constructs([Construct::ruby(jukugo.clone())])
    .build()
    .expect("valid jukugo");
    assert!(
        group_ruby_base_plan(
            ParagraphInput {
                paragraph: &jukugo_paragraph,
                style: &Style::default()
            },
            &jukugo,
            &(0..6),
            &(0..12)
        )
        .expect("valid complete jukugo ranges")
        .is_some()
    );
    assert!(
        group_ruby_base_plan(
            ParagraphInput {
                paragraph: &jukugo_paragraph,
                style: &Style::default()
            },
            &jukugo,
            &(0..3),
            &(0..6)
        )
        .expect("valid partial jukugo ranges")
        .is_none()
    );
    let phonetic = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .build()
        .expect("valid style");
    assert!(
        group_ruby_base_plan(
            ParagraphInput {
                paragraph: &jukugo_paragraph,
                style: &phonetic
            },
            &jukugo,
            &(0..6),
            &(0..12)
        )
        .expect("valid phonetic jukugo ranges")
        .is_none()
    );

    let spaced_base = Paragraph::builder(
        text("〉日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid ruby base spacing fixture");

    assert_eq!(
        ruby_base_width(&spaced_base, &Style::default(), &(0..2), &(0..2)),
        Some(2_000)
    );

    assert_eq!(
        ruby_base_width(&spaced_base, &Style::default(), &(0..1), &(0..2)),
        Some(500)
    );
}

#[test]
fn ruby_boundary_separation_rejects_partial_groups_and_honors_line_end() {
    let group = ruby(
        RubyKind::Group,
        0..6,
        "にほんご",
        vec![RubyRun::new(0..6, 0..12)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let group_paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .constructs([Construct::ruby(group)])
    .build()
    .expect("valid group ruby");
    assert_eq!(
        ruby_boundary_separation_after(
            styled_line(&group_paragraph, &Style::default(), &(1..2)),
            0
        )
        .expect("valid partial group line"),
        0_i32
    );
    assert_eq!(
        ruby_boundary_separation_after(
            styled_line(&group_paragraph, &Style::default(), &(0..1)),
            0
        )
        .expect("valid group line end"),
        0_i32
    );

    let mono = ruby(RubyKind::Mono, 3..4, "にほ", vec![RubyRun::new(3..4, 0..6)])
        .expect("fixture ruby has valid base and reading associations");
    let mono_paragraph = Paragraph::builder(
        text("外A〉").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(8_000),
    )
    .constructs([Construct::ruby(mono)])
    .build()
    .expect("valid middle mono ruby");
    assert_eq!(
        ruby_boundary_separation_after(styled_line(&mono_paragraph, &Style::default(), &(0..3)), 1)
            .expect("valid complete mono line"),
        0_i32
    );
    assert_eq!(
        ruby_boundary_separation_after(styled_line(&mono_paragraph, &Style::default(), &(0..2)), 1)
            .expect("valid mono line end"),
        500_i32
    );
}

#[test]
fn ruby_neighbor_allowance_distinguishes_each_punctuation_side() {
    let leading = Paragraph::builder(
        text("（日A日・日あ").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(20_000),
    )
    .build()
    .expect("valid neighbor text");
    assert_eq!(
        ruby_neighbor_overhang_allowance(
            ParagraphInput {
                paragraph: &leading,
                style: &Style::default()
            },
            0,
            RubySide::Leading,
            333
        ),
        333_i32
    );
    assert_eq!(
        ruby_neighbor_overhang_allowance(
            ParagraphInput {
                paragraph: &leading,
                style: &Style::default()
            },
            2,
            RubySide::Leading,
            333
        ),
        0_i32
    );
    assert_eq!(
        ruby_neighbor_overhang_allowance(
            ParagraphInput {
                paragraph: &leading,
                style: &Style::default()
            },
            4,
            RubySide::Leading,
            333
        ),
        333_i32
    );
    assert_eq!(
        ruby_neighbor_overhang_allowance(
            ParagraphInput {
                paragraph: &leading,
                style: &Style::default()
            },
            6,
            RubySide::Leading,
            333
        ),
        333_i32
    );
}

#[test]
fn ruby_trailing_neighbor_allowance_reads_closing_punctuation() {
    let trailing = Paragraph::builder(
        text("A）A。A、").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(20_000),
    )
    .build()
    .expect("valid trailing neighbors");
    for ordinal in [1, 3, 5] {
        assert_eq!(
            ruby_neighbor_overhang_allowance(
                ParagraphInput {
                    paragraph: &trailing,
                    style: &Style::default()
                },
                ordinal,
                RubySide::Trailing,
                333
            ),
            333_i32
        );
    }
    assert_eq!(
        ruby_neighbor_overhang_allowance(
            ParagraphInput {
                paragraph: &trailing,
                style: &Style::default()
            },
            0,
            RubySide::Trailing,
            333
        ),
        0_i32
    );

    let leading_trailing_marks = Paragraph::builder(
        text("〉日。日、日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(20_000),
    )
    .build()
    .expect("valid leading closing marks");
    for ordinal in [0, 2, 4] {
        assert_eq!(
            ruby_neighbor_overhang_allowance(
                ParagraphInput {
                    paragraph: &leading_trailing_marks,
                    style: &Style::default()
                },
                ordinal,
                RubySide::Leading,
                333
            ),
            333_i32
        );
    }

    let trailing_opening = Paragraph::builder(
        text("日〈").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid trailing opening bracket");
    assert_eq!(
        ruby_neighbor_overhang_allowance(
            ParagraphInput {
                paragraph: &trailing_opening,
                style: &Style::default()
            },
            1,
            RubySide::Trailing,
            333
        ),
        333_i32
    );
}

#[test]
fn phonetic_expansion_apportionment_excludes_short_runs_and_respects_ties() {
    let runs = [
        PhoneticJukugoRun {
            base: 0..1,
            base_source: 0..1,
            annotation: 0..1,
            base_start: 0,
            base_end: 1,
            annotation_start: 0,
            annotation_width: 2,
            ruby_em: 1,
            annotation_count: 3,
        },
        PhoneticJukugoRun {
            base: 1..2,
            base_source: 1..2,
            annotation: 1..2,
            base_start: 1,
            base_end: 2,
            annotation_start: 0,
            annotation_width: 100,
            ruby_em: 1,
            annotation_count: 2,
        },
        PhoneticJukugoRun {
            base: 2..3,
            base_source: 2..3,
            annotation: 2..3,
            base_start: 2,
            base_end: 3,
            annotation_start: 0,
            annotation_width: 1,
            ruby_em: 1,
            annotation_count: 4,
        },
    ];
    assert_eq!(
        apportion_phonetic_expansion(&runs, 5, Remainder::Leading),
        [4, 0, 1]
    );
    assert_eq!(
        apportion_phonetic_expansion(&runs, 5, Remainder::Trailing),
        [3, 0, 2]
    );

    let reordered = [runs[1].clone(), runs[0].clone(), runs[2].clone()];
    assert_eq!(
        apportion_phonetic_expansion(&reordered, 5, Remainder::Leading),
        [0, 4, 1]
    );
}

#[test]
fn phonetic_expansion_apportionment_keeps_large_public_widths_exact() {
    let run = PhoneticJukugoRun {
        base: 0..1,
        base_source: 0..1,
        annotation: 0..1,
        base_start: 0,
        base_end: 0,
        annotation_start: 0,
        annotation_width: i64::from(i32::MAX),
        ruby_em: i32::MAX,
        annotation_count: 3,
    };
    let runs = [run.clone(), run.clone(), run];
    let share = i64::from(i32::MAX);
    let total = share * 3_i64;
    assert_eq!(
        apportion_phonetic_expansion(&runs, total, Remainder::Leading),
        [share; 3]
    );
    assert_eq!(
        apportion_phonetic_expansion(&runs, total, Remainder::Trailing),
        [share; 3]
    );
}

#[test]
fn phonetic_plan_builder_keeps_external_and_internal_boundaries_distinct() {
    let spaced = Paragraph::builder(
        text("〉日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(4_000),
    )
    .build()
    .expect("valid phonetic base spacing fixture");
    let whole = [PhoneticJukugoRun {
        base: 0..2,
        base_source: 0.."〉日".len(),
        annotation: 0..1,
        base_start: 0,
        base_end: 0,
        annotation_start: 0,
        annotation_width: 2_000,
        ruby_em: 1_000,
        annotation_count: 3,
    }];
    let plan = build_phonetic_jukugo_plan(
        ParagraphInput {
            paragraph: &spaced,
            style: &Style::default(),
        },
        &whole,
        0,
        PhoneticEdges {
            line: LineContext {
                start: 0,
                end: 2,
                index: 0,
            },
            leading_allowance: 0,
            trailing_allowance: 0,
        },
    )
    .expect("the annotation fits the spaced base");
    assert_eq!((plan.runs[0].base_start, plan.runs[0].base_end), (0, 2_000));

    let inset = Paragraph::builder(
        text("AAA").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(5_000),
    )
    .build()
    .expect("valid inset phonetic run");
    let raw = [PhoneticJukugoRun {
        base: 1..2,
        base_source: 1..2,
        annotation: 0..1,
        base_start: 0,
        base_end: 0,
        annotation_start: 0,
        annotation_width: 1_000,
        ruby_em: 100,
        annotation_count: 3,
    }];
    let inset_plan = build_phonetic_jukugo_plan(
        ParagraphInput {
            paragraph: &inset,
            style: &Style::default(),
        },
        &raw,
        2,
        PhoneticEdges {
            line: LineContext {
                start: 0,
                end: 3,
                index: 0,
            },
            leading_allowance: 0,
            trailing_allowance: 0,
        },
    )
    .expect("the inset annotation fits after symmetric expansion");
    assert_eq!(
        (inset_plan.runs[0].base_start, inset_plan.runs[0].base_end),
        (1, 1_001)
    );
    assert_eq!(inset_plan.gap_after(0), 1_i32);
    assert_eq!(inset_plan.gap_after(1), 1_i32);
}

#[test]
fn phonetic_jukugo_plan_requires_the_requested_layout() {
    use crate::style::JukugoRubyLayout;

    let wide_ruby = ruby(
        RubyKind::Jukugo,
        0..6,
        "にほんごくご",
        vec![RubyRun::new(0..3, 0..9), RubyRun::new(3..6, 9..18)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(10_000),
    )
    .constructs([Construct::ruby(wide_ruby.clone())])
    .build()
    .expect("valid phonetic jukugo");
    assert!(
        phonetic_jukugo_plan(
            styled_line(&paragraph, &Style::default(), &(0..2)),
            &wide_ruby
        )
        .is_none()
    );
    let phonetic = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .build()
        .expect("valid style");
    let plan = phonetic_jukugo_plan(styled_line(&paragraph, &phonetic, &(0..2)), &wide_ruby)
        .expect("phonetic runs can be placed");
    assert_eq!(plan.runs.len(), 2);
    assert!(plan.runs[0].annotation_start < plan.runs[1].annotation_start);
    assert!(
        i128::from(plan.runs[0].annotation_start) + i128::from(plan.runs[0].annotation_width)
            <= i128::from(plan.runs[1].annotation_start)
    );
    assert_eq!(plan.gap_after(9), 0_i32);
}

#[test]
fn phonetic_jukugo_plan_is_present_only_for_complete_runs() {
    let phonetic = Style::builder()
        .jukugo_ruby_layout(crate::style::JukugoRubyLayout::Phonetic)
        .build()
        .expect("valid phonetic style");

    let compound = ruby(
        RubyKind::Jukugo,
        0..6,
        "にほんごくご",
        vec![RubyRun::new(0..3, 0..9), RubyRun::new(3..6, 9..18)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let paragraph = Paragraph::builder(
        text("日本").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::ruby(compound.clone())])
    .build()
    .expect("valid phonetic jukugo");
    let right = phonetic_jukugo_plan(
        LineContext {
            start: 1,
            end: 2,
            index: 1,
        }
        .with_style(&paragraph, &phonetic),
        &compound,
    )
    .expect("right run is complete");
    assert_eq!(right.runs.len(), 1);
    assert_eq!(right.runs[0].base, 1..2);
    let left = phonetic_jukugo_plan(styled_line(&paragraph, &phonetic, &(0..1)), &compound)
        .expect("left run is complete");
    assert_eq!(left.runs.len(), 1);
    assert_eq!(left.runs[0].base, 0..1);
}

#[test]
fn phonetic_jukugo_plan_respects_first_line_indent_overhang() {
    use crate::style::JukugoRubyLayout;

    let indented_ruby = ruby(
        RubyKind::Jukugo,
        0..3,
        "にほん",
        vec![RubyRun::new(0..3, 0..9)],
    )
    .expect("fixture ruby has valid base and reading associations");
    let indented = Paragraph::builder(
        text("日").expect("fixture text has complete source clusters"),
        crate::axis::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::ruby(indented_ruby.clone())])
    .first_line_indent(crate::axis::InlineExtent::from_units(500))
    .build()
    .expect("valid indented phonetic ruby");
    let permitted = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .ruby_overhang_indent(crate::style::RubyOverhangIndent::Permitted)
        .build()
        .expect("valid indent-overhang style");
    let prohibited = Style::builder()
        .jukugo_ruby_layout(JukugoRubyLayout::Phonetic)
        .ruby_overhang_indent(crate::style::RubyOverhangIndent::Prohibited)
        .build()
        .expect("valid no-indent-overhang style");
    assert_eq!(
        phonetic_jukugo_plan(styled_line(&indented, &permitted, &(0..1)), &indented_ruby)
            .expect("first-line indent permits overhang")
            .leading_gap,
        750_i32
    );
    assert_eq!(
        phonetic_jukugo_plan(styled_line(&indented, &prohibited, &(0..1)), &indented_ruby)
            .expect("prohibited overhang is absorbed as expansion")
            .leading_gap,
        1_000_i32
    );
}
