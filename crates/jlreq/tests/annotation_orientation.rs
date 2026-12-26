// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The facade retains the core transform of a natively shaped reference mark.

use std::sync::Arc;

use jlreq::{DocumentBuilder, FontLibrary, GlyphTransform, WritingMode};

mod options_support;
use options_support::layout_options;

const BASE: &str = "日";
const REFERENCE: &str = "※";
const LINE_EXTENT: f32 = 100.0;
const FONT_SIZE: f32 = 16.0;

#[test]
fn reference_mark_orientation_reaches_the_native_facade() {
    let mut fonts = FontLibrary::new();
    fonts
        .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
        .expect("the reviewed font fixture is valid");
    for (mode, expected) in [
        (WritingMode::HorizontalTb, GlyphTransform::Identity),
        (WritingMode::VerticalRl, GlyphTransform::RotateClockwise),
    ] {
        let mut builder = DocumentBuilder::new(BASE);
        builder
            .reference_mark(0..BASE.len(), REFERENCE)
            .expect("the mark follows the reviewed UTF-8 boundaries");
        let layout = jlreq::layout_document(
            &builder.build().expect("the reviewed document is valid"),
            &fonts,
            layout_options(LINE_EXTENT, FONT_SIZE)
                .expect("the paragraph metrics are valid")
                .with_writing_mode(mode),
        )
        .expect("the reviewed document can be laid out");
        let marks: Vec<_> = layout
            .glyphs()
            .filter(|glyph| glyph.annotation().is_some())
            .collect();
        assert_eq!(marks.len(), REFERENCE.chars().count());
        for mark in marks {
            assert_eq!(mark.transform(), expected, "{mode:?}");
            assert_eq!(mark.source_range(), 0..BASE.len());
            assert_eq!(mark.construct(), Some(0));
        }
        let report = jlreq::verify::inspect(&layout);
        assert!(report.is_sound(), "{mode:?}: {report}");
    }
}
