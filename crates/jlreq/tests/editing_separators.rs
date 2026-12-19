// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Editor offsets remain addressable across paragraph separators.

use std::sync::Arc;

mod bidi_support;
mod condition_support;
mod equality_support;

use bidi_support::{FixtureError, ensure, ensure_eq};
use jlreq::{Affinity, FontLibrary, LayoutOptions, TextLayout, WritingMode};

const LINE_EXTENT: f32 = 256.0;
const FONT_SIZE: f32 = 16.0;

fn layout(text: &str, mode: WritingMode) -> Result<TextLayout, FixtureError> {
    match mode {
        WritingMode::HorizontalTb | WritingMode::VerticalRl => {},
        _ => return Err(FixtureError::UnsupportedMode),
    }
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    Ok(jlreq::layout(
        text,
        &fonts,
        LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
    )?)
}

#[test]
fn every_separator_byte_has_a_line_owner() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for text in ["A\r\nB", "\r\n\r\n", "A\u{2028}B\u{2029}", "\n", ""] {
            let layout = layout(text, mode)?;
            for offset in 0_usize..=text.len() {
                let expected = layout
                    .lines()
                    .iter()
                    .rposition(|line| line.range().start <= offset);
                ensure_eq!(
                    layout.line_index_at(offset),
                    expected,
                    "{mode:?} {text:?}: source offset {offset}"
                );
                ensure!(
                    text.is_empty() || expected.is_some(),
                    "{mode:?} {text:?}: source offset {offset} must have a line owner"
                );
            }
            ensure_eq!(layout.line_index_at(usize::MAX), None);
        }
    }
    Ok(())
}

#[test]
fn a_caret_between_cr_and_lf_uses_the_preceding_line_end() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for text in ["A\r\nB", "\r\n\r\n", "A\r\n"] {
            let layout = layout(text, mode)?;
            for (separator, _) in text.match_indices("\r\n") {
                let interior = separator
                    .checked_add('\r'.len_utf8())
                    .ok_or(FixtureError::Overflow("CRLF offset"))?;
                let expected = layout
                    .caret_rect(separator, Affinity::Downstream)
                    .ok_or(FixtureError::Missing("line-end caret"))?;
                for affinity in [Affinity::Upstream, Affinity::Downstream] {
                    ensure_eq!(
                        layout.caret_rect(interior, affinity),
                        Some(expected),
                        "{mode:?} {text:?}: CRLF caret at {interior}"
                    );
                }
            }
        }
    }
    Ok(())
}
