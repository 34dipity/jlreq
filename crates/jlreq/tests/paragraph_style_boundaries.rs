// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Empty paragraphs obey half-open style ranges, with a trailing document-end anchor.

use std::sync::Arc;

use jlreq::{
    Alignment, DocumentBuilder, FontLibrary, LayoutOptions, ParagraphStyle, TextLine, WritingMode,
};

mod boundary_support;
use boundary_support::FixtureError;

const LINE_EXTENT: f32 = 240.0;
const LINE_EXTENT_UNITS: i32 = 15_360;
const CENTER_ORIGIN_UNITS: i32 = 7_680;
const FONT_SIZE: f32 = 16.0;

fn fonts() -> Result<FontLibrary, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    Ok(fonts)
}

fn inline_origin(line: &TextLine) -> Result<i32, FixtureError> {
    match line.writing_mode() {
        WritingMode::HorizontalTb => Ok(line.origin().x_26_6()),
        WritingMode::VerticalRl => Ok(line.origin().y_26_6()),
        mode => Err(FixtureError::Mismatch(format!(
            "unexpected writing mode {mode:?}"
        ))),
    }
}

#[test]
fn an_empty_paragraph_at_a_style_end_belongs_to_the_following_range() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    for (source, blank_offset) in [("A\n\nB", 2_usize), ("A\r\n\r\nB", 3_usize)] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            for following_style in [true, false] {
                let mut document = DocumentBuilder::new(source);
                document.paragraph_style(
                    0..blank_offset,
                    ParagraphStyle::new().with_alignment(Alignment::Start),
                )?;
                if following_style {
                    document.paragraph_style(
                        blank_offset..source.len(),
                        ParagraphStyle::new().with_alignment(Alignment::End),
                    )?;
                }
                let layout = jlreq::layout_document(
                    &document.build()?,
                    &fonts,
                    LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                        .with_writing_mode(mode)
                        .with_alignment(Alignment::Center),
                )?;
                let blank = layout
                    .lines()
                    .iter()
                    .find(|line| line.range() == (blank_offset..blank_offset))
                    .ok_or_else(|| {
                        FixtureError::Mismatch(String::from("the empty paragraph has no line"))
                    })?;
                let expected = if following_style {
                    LINE_EXTENT_UNITS
                } else {
                    CENTER_ORIGIN_UNITS
                };
                let observed = inline_origin(blank)?;
                if observed != expected {
                    return Err(FixtureError::Mismatch(format!(
                        "{source:?}/{mode:?}/following={following_style}: blank origin {observed}, expected {expected}"
                    )));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn whole_document_styles_keep_interior_and_final_empty_paragraphs() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    for source in [
        "\n",
        "A\n",
        "A\n\n",
        "A\n\nB",
        "\r\n",
        "A\r\n",
        "A\r\n\r\n",
        "A\r\n\r\nB",
    ] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let mut document = DocumentBuilder::new(source);
            document.paragraph_style(
                0..source.len(),
                ParagraphStyle::new().with_alignment(Alignment::End),
            )?;
            let layout = jlreq::layout_document(
                &document.build()?,
                &fonts,
                LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
            )?;
            for line in layout.lines().iter().filter(|line| line.range().is_empty()) {
                let observed = inline_origin(line)?;
                if observed != LINE_EXTENT_UNITS {
                    return Err(FixtureError::Mismatch(format!(
                        "{source:?}/{mode:?}/{:?}: blank origin {observed}, expected {LINE_EXTENT_UNITS}",
                        line.range()
                    )));
                }
            }
        }
    }
    Ok(())
}
