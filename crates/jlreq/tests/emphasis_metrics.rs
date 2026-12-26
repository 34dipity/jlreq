// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Emphasis outlines use the mark metrics reserved beside their actual bases.

use std::sync::Arc;

use jlreq::{DocumentBuilder, FontLibrary, FontSize, GlyphScale, SpanStyle, WritingMode};

mod options_support;
use options_support::layout_options;

const TEXT: &str = "日本語";
const LINE_EXTENT: f32 = 200.0;
const PARAGRAPH_SIZE: f32 = 16.0;
const SMALL_SIZE: f32 = 8.0;
const ODD_SIZE: f32 = 13.015_625;
const NARROW_SCALE: f32 = 0.5;
const FULL_SCALE: f32 = 1.0;

#[test]
fn emphasis_uses_each_span_size_and_axis_scale() {
    let mut fonts = FontLibrary::new();
    fonts
        .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
        .expect("the reviewed font fixture is valid");
    for mode in WritingMode::ALL {
        let mut builder = DocumentBuilder::new(TEXT);
        builder
            .span(
                0..3,
                SpanStyle::plain().with_font_size(
                    FontSize::try_new(SMALL_SIZE).expect("the small size is valid"),
                ),
            )
            .expect("the first span follows the reviewed UTF-8 boundaries");
        builder
            .span(
                3..6,
                SpanStyle::plain()
                    .with_font_size(FontSize::try_new(ODD_SIZE).expect("the odd size is valid")),
            )
            .expect("the second span follows the reviewed UTF-8 boundaries");
        builder
            .span(
                6..9,
                SpanStyle::plain().with_scale(
                    GlyphScale::try_new(NARROW_SCALE, FULL_SCALE).expect("the scale is valid"),
                ),
            )
            .expect("the third span follows the reviewed UTF-8 boundaries");
        builder
            .emphasis_dots(0..TEXT.len(), '・')
            .expect("the emphasis covers the complete reviewed text");
        let layout = jlreq::layout_document(
            &builder.build().expect("the reviewed document is valid"),
            &fonts,
            layout_options(LINE_EXTENT, PARAGRAPH_SIZE)
                .expect("the paragraph metrics are valid")
                .with_writing_mode(mode),
        )
        .expect("the reviewed document can be laid out");
        let bases: Vec<_> = layout
            .glyphs()
            .filter(|glyph| glyph.annotation().is_none())
            .collect();
        let marks: Vec<_> = layout
            .glyphs()
            .filter(|glyph| glyph.annotation().is_some())
            .collect();
        assert_eq!(bases.len(), TEXT.chars().count());
        assert_eq!(marks.len(), bases.len());
        for (base, mark) in bases.iter().zip(marks) {
            assert_eq!(
                mark.font_size_fixed(),
                base.font_size_fixed().half_rounded_up(),
                "{mode:?}: the mark must be shaped at its base's reserved block size"
            );
            assert_eq!(
                mark.inline_size_fixed(),
                base.inline_size_fixed().half_rounded_up(),
                "{mode:?}: the mark must use its base's reserved inline size"
            );
            assert_eq!(mark.transform(), jlreq::GlyphTransform::Identity);
        }
        let report = jlreq::verify::inspect(&layout);
        assert!(report.is_sound(), "{mode:?}: {report}");
    }
}
