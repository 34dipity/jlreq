// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A line's annotation is drawn inside the room that line reserved for it.
//!
//! [ADR 0031] records the defect this file measures: `place_attachments` reserved the annotation's extent *after* the body and `attachment_block` drew the annotation *before* the line's own origin, on the other side of it.
//! The two are only consistent when every line of a paragraph carries the same annotation extent — which every fixture in this workspace happened to be in, and which is why every gate stayed green while a ruby run landed on the characters of the line above it.
//!
//! The arrangement that breaks is the one no conformance case had: a bare line followed by an annotated one.
//! That is what the first test here builds, in five words of core API,
//! and it is what the `attachment-escapes-its-line` invariant added to `jlreq_core::verify` now states about *every* layout rather than about this one.
//!
//! [ADR 0031]: ../../../docs/adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md

use std::error::Error;

use jlreq_core::{
    Break, Cluster, Frame, Layout, Paragraph, Ruby, RubyKind, RubyRun, ShapedText, Size, Style,
    WritingMode,
};

/// One em, in the caller's units.
const EM: i32 = 1_000;

/// Half an em: the size JLReq gives a ruby annotation of the ordinary kind.
const HALF: i32 = 500;

fn shaped(source: &str, advance: i32, size: i32) -> Result<ShapedText, Box<dyn Error>> {
    let clusters = source.char_indices().map(|(start, character)| {
        Cluster::new(
            start..start.saturating_add(character.len_utf8()),
            jlreq_core::InlineExtent::from_units(advance),
        )
    });
    Ok(ShapedText::new(
        source,
        Size::square(size)?,
        Frame::FullEm,
        clusters,
    )?)
}

/// Two lines, one em each, with ruby on the **second** line only.
///
/// The measure holds one character, and the break between them is mandatory, so the wrap is not a matter of the search's judgment.
fn two_lines(mode: WritingMode) -> Result<(Paragraph, Layout), Box<dyn Error>> {
    let text = shaped("日本", EM, EM)?;
    let annotation = shaped("ほん", HALF, HALF)?;
    let ruby = Ruby::new(
        RubyKind::Group,
        3..6,
        annotation,
        [RubyRun::new(3..6, 0..6)],
    )?;
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(EM))
        .writing_mode(mode)
        .breaks([Break::mandatory(3)])
        .constructs([jlreq_core::Construct::ruby(ruby)])
        .build()?;
    let layout = jlreq_core::compose(&paragraph, &Style::jlreq_2020())?;
    Ok((paragraph, layout))
}

/// The two writing modes 0.1.0 composes, each with the direction its block axis runs in.
///
/// A table rather than a function, because `WritingMode` is `#[non_exhaustive]`: a third mode would arrive with a block direction of its own, and every test below iterates this list rather than asking something to invent one for a mode it has never seen.
const MODES: [(WritingMode, i64); 2] = [
    (WritingMode::HorizontalTb, 1),
    (WritingMode::VerticalRl, -1),
];

#[test]
fn an_annotation_is_drawn_inside_the_room_its_own_line_reserved() {
    for (mode, _) in MODES {
        let (paragraph, layout) = two_lines(mode).expect("the fixture composes");
        assert_eq!(layout.lines().len(), 2, "{mode:?}");

        let report = jlreq_core::verify::inspect(&layout, &paragraph);
        assert!(
            report.is_sound(),
            "{mode:?}: a two-line paragraph with ruby on the second line alone is not sound: \
             {report}"
        );
    }
}

#[test]
fn a_bare_line_is_not_written_over_by_the_next_lines_annotation() {
    for (mode, sign) in MODES {
        let (_, layout) = two_lines(mode).expect("the fixture composes");
        let lines = layout.lines();
        let [first, second] = lines else {
            panic!("{mode:?}: the fixture composes exactly two lines");
        };

        let first_start = i64::from(first.block_origin().units());
        let first_end = first_start + sign * i64::from(first.block_extent().units());
        let (low, high) = if first_start <= first_end {
            (first_start, first_end)
        } else {
            (first_end, first_start)
        };

        for (index, attachment) in second.attachments().iter().enumerate() {
            let start = i64::from(attachment.block().units());
            let end = start + sign * i64::from(attachment.size().block().units());
            let (near, far) = if start <= end {
                (start, end)
            } else {
                (end, start)
            };
            assert!(
                far <= low || near >= high,
                "{mode:?}: line 1's attachment {index} occupies [{near}, {far}] on the block \
                 axis, which is inside line 0's own [{low}, {high}]"
            );
        }
    }
}

#[test]
fn the_lines_meet_on_the_block_axis_with_no_gap_and_no_overlap() {
    for (mode, sign) in MODES {
        let (_, layout) = two_lines(mode).expect("the fixture composes");
        let lines = layout.lines();
        let [first, second] = lines else {
            panic!("{mode:?}: the fixture composes exactly two lines");
        };
        let first_end = i64::from(first.block_origin().units())
            + sign * i64::from(first.block_extent().units());
        assert_eq!(
            i64::from(second.block_origin().units()),
            first_end,
            "{mode:?}: the second line does not start where the first one ends"
        );
    }
}

#[test]
fn the_first_lines_annotation_is_inside_the_layout_rather_than_before_it() {
    for (mode, sign) in MODES {
        let text = shaped("日", EM, EM).expect("one cluster shapes");
        let annotation = shaped("ひ", HALF, HALF).expect("one annotation cluster shapes");
        let ruby = Ruby::new(
            RubyKind::Group,
            0..3,
            annotation,
            [RubyRun::new(0..3, 0..3)],
        )
        .expect("a valid group ruby");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(EM))
            .writing_mode(mode)
            .constructs([jlreq_core::Construct::ruby(ruby)])
            .build()
            .expect("a valid paragraph");
        let layout =
            jlreq_core::compose(&paragraph, &Style::jlreq_2020()).expect("the fixture composes");
        let first = layout.lines().first().expect("one line");

        for (index, attachment) in first.attachments().iter().enumerate() {
            let start = i64::from(attachment.block().units());
            let past_the_origin = sign * (start - i64::from(first.block_origin().units()));
            assert!(
                past_the_origin >= 0,
                "{mode:?}: attachment {index} is drawn {past_the_origin} unit(s) before the \
                 first line's own origin, which is before the layout's"
            );
        }
    }
}
