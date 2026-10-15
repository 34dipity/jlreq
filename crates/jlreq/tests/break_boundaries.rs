// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Required source breaks remain required after shaping joins glyphs.

use std::sync::Arc;

use jlreq::{DocumentBuilder, FontLibrary, LayoutOptions, WritingMode};

mod boundary_support;

use boundary_support::FixtureError;

const FONT_SIZE: f32 = 32.0;
const LINE_EXTENT: f32 = 256.0;

fn fonts() -> Result<FontLibrary, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(
        font_test_data::NOTOSERIF_AUTOHINT_SHAPING,
    ))?;
    Ok(fonts)
}

#[test]
fn a_mandatory_grapheme_break_is_not_lost_inside_a_ligature() -> Result<(), FixtureError> {
    const SOURCE: &str = "fi";
    const BREAK: usize = 'f'.len_utf8();
    let fonts = fonts()?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode);
        let plain = jlreq::layout(SOURCE, &fonts, options.clone())?;
        if plain.glyphs().count() != 1_usize {
            return Err(FixtureError::Mismatch(
                "fixture must shape an fi ligature".into(),
            ));
        }
        let mut builder = DocumentBuilder::new(SOURCE);
        builder.mandatory_break(BREAK)?;
        let layout = jlreq::layout_document(&builder.build()?, &fonts, options)?;
        let ranges: Vec<_> = layout.lines().iter().map(jlreq::TextLine::range).collect();
        if ranges != [0_usize..BREAK, BREAK..SOURCE.len()] {
            return Err(FixtureError::Mismatch(format!(
                "{mode:?}: mandatory source break was ignored: {ranges:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn repeated_mandatory_breaks_split_every_requested_ligature_boundary() -> Result<(), FixtureError> {
    const SOURCE: &str = "ffi";
    let fonts = fonts()?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let mut builder = DocumentBuilder::new(SOURCE);
        for offset in [2_usize, 1_usize, 1_usize] {
            builder.mandatory_break(offset)?;
        }
        let layout = jlreq::layout_document(
            &builder.build()?,
            &fonts,
            LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
        )?;
        let ranges: Vec<_> = layout.lines().iter().map(jlreq::TextLine::range).collect();
        if ranges != [0_usize..1_usize, 1_usize..2_usize, 2_usize..SOURCE.len()] {
            return Err(FixtureError::Mismatch(format!(
                "{mode:?}: mandatory boundaries were lost: {ranges:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn a_mandatory_break_inside_one_grapheme_is_refused_at_layout() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    for (source, offset) in [
        ("a\u{0301}", 1_usize),
        ("\r\n", 1_usize),
        ("\u{1f1ea}\u{1f1e8}", '\u{1f1ea}'.len_utf8()),
    ] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let mut builder = DocumentBuilder::new(source);
            builder.mandatory_break(offset)?;
            let document = builder.build()?;
            match jlreq::layout_document(
                &document,
                &fonts,
                LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
            ) {
                Err(error)
                    if error.code() == "document.invalid-break"
                        && error.range() == Some(offset..offset) => {},
                actual => {
                    return Err(FixtureError::Mismatch(format!(
                        "{mode:?} {source:?}: expected invalid-grapheme break refusal, observed {actual:?}"
                    )));
                },
            }
        }
    }
    Ok(())
}

#[test]
fn nonrequired_breaks_inside_a_latin_word_preserve_its_ligature() -> Result<(), FixtureError> {
    const SOURCE: &str = "fi";
    const OFFSET: usize = 'f'.len_utf8();
    let fonts = fonts()?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode);
        let plain = jlreq::layout(SOURCE, &fonts, options.clone())?;
        let mut prohibited = DocumentBuilder::new(SOURCE);
        prohibited.prohibit_break(OFFSET)?;
        let mut discretionary = DocumentBuilder::new(SOURCE);
        discretionary.discretionary_break(OFFSET)?;
        for document in [prohibited.build()?, discretionary.build()?] {
            let layout = jlreq::layout_document(&document, &fonts, options.clone())?;
            if layout != plain {
                return Err(FixtureError::Mismatch(format!(
                    "{mode:?}: a nonrequired word break changed shaping"
                )));
            }
        }
    }
    Ok(())
}

#[test]
fn a_required_break_still_cannot_split_an_indivisible_construct() -> Result<(), FixtureError> {
    const SOURCE: &str = "fi";
    const OFFSET: usize = 'f'.len_utf8();
    let fonts = fonts()?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let mut builder = DocumentBuilder::new(SOURCE);
        builder.group_ruby(0_usize..SOURCE.len(), SOURCE)?;
        builder.mandatory_break(OFFSET)?;
        let document = builder.build()?;
        match jlreq::layout_document(
            &document,
            &fonts,
            LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
        ) {
            Err(error) if error.code() == "input.break-inside-construct" => {},
            actual => {
                return Err(FixtureError::Mismatch(format!(
                    "{mode:?}: expected indivisible construct refusal, observed {actual:?}"
                )));
            },
        }
    }
    Ok(())
}
