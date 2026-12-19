// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Filled selection keeps selected empty paragraphs and half-open source boundaries.

use std::{ops::Range, sync::Arc};

use jlreq::{FontLibrary, LayoutOptions, TextLayout, WritingMode};

mod boundary_support;
mod equality_support;

use boundary_support::FixtureError;
use equality_support::ensure_eq;

const LINE_EXTENT: f32 = 240.0;
const FONT_SIZE: f32 = 16.0;

fn fonts() -> Result<FontLibrary, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    Ok(fonts)
}

fn layout(
    source: &str,
    fonts: &FontLibrary,
    mode: WritingMode,
) -> Result<TextLayout, FixtureError> {
    Ok(jlreq::layout(
        source,
        fonts,
        LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
    )?)
}

fn line_start(layout: &TextLayout, index: usize) -> Result<usize, FixtureError> {
    layout
        .lines()
        .get(index)
        .map(|line| line.range().start)
        .ok_or_else(|| FixtureError::Mismatch(format!("missing line {index}")))
}

fn selected_lines(
    layout: &TextLayout,
    range: Range<usize>,
    expected: &[usize],
) -> Result<(), FixtureError> {
    let rectangles = layout.selection_rects_filled(range.clone());
    ensure_eq!(
        rectangles.len(),
        expected.len(),
        "{:?}: selection {range:?}, expected lines {expected:?}",
        layout.writing_mode()
    );
    for (rectangle, index) in rectangles.iter().zip(expected) {
        let line = layout
            .lines()
            .get(*index)
            .ok_or_else(|| FixtureError::Mismatch(format!("missing selected line {index}")))?;
        if line.range().is_empty() {
            ensure_eq!(
                *rectangle,
                line.bounds(),
                "{:?}: empty line {index}, selection {range:?}",
                layout.writing_mode()
            );
        }
    }
    Ok(())
}

#[test]
fn filled_selection_keeps_an_interior_empty_paragraph() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    for source in ["A\n\nB", "A\r\n\r\nB"] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let layout = layout(source, &fonts, mode)?;
            let blank = line_start(&layout, 1_usize)?;
            let following = line_start(&layout, 2_usize)?;
            selected_lines(&layout, 0_usize..source.len(), &[0_usize, 1, 2])?;
            selected_lines(&layout, blank..source.len(), &[1_usize, 2])?;
            selected_lines(&layout, blank..following, &[1_usize])?;
            selected_lines(&layout, 0_usize..blank, &[0_usize])?;
            selected_lines(&layout, following..source.len(), &[2_usize])?;
            selected_lines(&layout, blank..blank, &[])?;
            ensure_eq!(layout.selection_rects(blank..following), Vec::new());
        }
    }
    Ok(())
}

#[test]
fn filled_selection_keeps_leading_and_consecutive_empty_paragraphs() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    for source in ["\n\nA", "\r\n\r\nA"] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let layout = layout(source, &fonts, mode)?;
            let second = line_start(&layout, 1_usize)?;
            let following = line_start(&layout, 2_usize)?;
            selected_lines(&layout, 0_usize..source.len(), &[0_usize, 1, 2])?;
            selected_lines(&layout, 0_usize..second, &[0_usize])?;
            selected_lines(&layout, second..following, &[1_usize])?;
            selected_lines(&layout, following..source.len(), &[2_usize])?;
        }
    }
    Ok(())
}

#[test]
fn filled_selection_excludes_the_document_end_and_invalid_ranges() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    for (source, expected) in [
        ("A\n", &[0_usize][..]),
        ("A\r\n", &[0_usize][..]),
        ("\n", &[0_usize][..]),
        ("\r\n", &[0_usize][..]),
        ("\n\n", &[0_usize, 1][..]),
        ("\r\n\r\n", &[0_usize, 1][..]),
    ] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let layout = layout(source, &fonts, mode)?;
            selected_lines(&layout, 0_usize..source.len(), expected)?;
            selected_lines(&layout, source.len()..source.len(), &[])?;
            selected_lines(&layout, 0_usize..usize::MAX, &[])?;
        }
    }
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout("é\n\nB", &fonts, mode)?;
        selected_lines(&layout, 1_usize..layout.source().len(), &[])?;
    }
    Ok(())
}
