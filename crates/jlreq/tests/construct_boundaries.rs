// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Typed content cannot silently disappear into paragraph separators.

use std::ops::Range;
use std::sync::Arc;

use jlreq::{
    DocumentBuilder, FontLibrary, LayoutError, LayoutOptions, ScriptPosition, WritingMode,
};

mod boundary_support;

use boundary_support::FixtureError;

type Attach = fn(&mut DocumentBuilder, Range<usize>) -> Result<(), LayoutError>;

const CONSTRUCTS: &[(&str, Attach)] = &[
    ("ruby", |builder, range| {
        builder.group_ruby(range, "a").map(|_| ())
    }),
    ("tate-chu-yoko", |builder, range| {
        builder.tate_chu_yoko(range).map(|_| ())
    }),
    ("emphasis", |builder, range| {
        builder.emphasis_dots(range, '・').map(|_| ())
    }),
    ("warichu", |builder, range| {
        builder.warichu(range).map(|_| ())
    }),
    ("furiwake", |builder, range| {
        builder.furiwake(range, 2_u16, 1.0).map(|_| ())
    }),
    ("jidori", |builder, range| {
        builder.jidori(range, 2_u16).map(|_| ())
    }),
    ("reference-mark", |builder, range| {
        builder.reference_mark(range, "a").map(|_| ())
    }),
    ("script", |builder, range| {
        builder
            .script(range, "a", ScriptPosition::Subscript)
            .map(|_| ())
    }),
    ("formula", |builder, range| {
        builder.formula(range).map(|_| ())
    }),
];

#[test]
fn constructs_on_paragraph_separators_are_refused_instead_of_disappearing()
-> Result<(), FixtureError> {
    const FONT_SIZE: f32 = 16.0;
    const LINE_EXTENT: f32 = 256.0;
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for (source, range) in [("A\nB", 1_usize..2_usize), ("\r\n", 0_usize..2_usize)] {
        for (name, attach) in CONSTRUCTS {
            for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
                let mut builder = DocumentBuilder::new(source);
                attach(&mut builder, range.clone())?;
                let document = builder.build()?;
                match jlreq::layout_document(
                    &document,
                    &fonts,
                    LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
                ) {
                    Err(error)
                        if error.code() == "document.construct-crosses-paragraph"
                            && error.range() == Some(range.clone()) => {},
                    actual => {
                        return Err(FixtureError::Mismatch(format!(
                            "{name} {mode:?} {source:?} {range:?}: expected paragraph refusal, observed {actual:?}"
                        )));
                    },
                }
            }
        }
    }
    Ok(())
}
