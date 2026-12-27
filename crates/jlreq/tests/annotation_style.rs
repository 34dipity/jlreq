// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Annotation sizing against the effective style of its base text.

use jlreq::{
    BlockExtent, DocumentBuilder, FontId, FontLibrary, FontSize, FontStyle, FontVariation,
    GlyphScale, OpenTypeFeature, OpenTypeTag, RubyKind, RubyRun, RubyScale, ScriptPosition,
    SpanStyle, TextLayout, WritingMode,
};
use std::sync::Arc;

mod boundary_support;
mod options_support;
use boundary_support::FixtureError;
use options_support::layout_options;

const BASE: &str = "日";
const READING: &str = "あ";
const DEFAULT_SIZE: f32 = 16.0;
const BASE_SIZE: f32 = 32.0;
const LINE_EXTENT: f32 = 256.0;

fn styled_fonts() -> Result<(FontLibrary, FontId, FontId), FixtureError> {
    let mut fonts = FontLibrary::new();
    let alpha = fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTOSERIF_AUTOHINT_SHAPING),
        jlreq::FontFaceOptions::new("Alpha", FontStyle::NORMAL).with_index(0),
    )?;
    let beta = fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTOSERIF_AUTOHINT_SHAPING),
        jlreq::FontFaceOptions::new("Beta", FontStyle::NORMAL).with_index(0),
    )?;
    Ok((fonts, alpha, beta))
}

fn half_base_size(layout: &TextLayout, source_start: usize) -> Result<BlockExtent, FixtureError> {
    layout
        .glyphs()
        .find(|glyph| glyph.annotation().is_none() && glyph.source_range().start == source_start)
        .map(|glyph| glyph.font_size_26_6().half_rounded_up())
        .ok_or_else(|| FixtureError::Mismatch(format!("base glyph at {source_start} is missing")))
}

#[test]
fn equal_styles_keep_ligatures_within_each_ruby_reading() {
    let (fonts, _, _) = styled_fonts().unwrap();
    let options = layout_options(LINE_EXTENT, DEFAULT_SIZE).unwrap();
    let mut group = DocumentBuilder::new("ab");
    group.group_ruby(0..2, "fi").unwrap();
    let grouped = jlreq::layout_document(&group.build().unwrap(), &fonts, options.clone()).unwrap();
    let ranges = |layout: &TextLayout| {
        layout
            .glyphs()
            .filter_map(|glyph| glyph.annotation().map(jlreq::AnnotationSource::range))
            .collect::<Vec<_>>()
    };
    assert_eq!(ranges(&grouped), std::slice::from_ref(&(0..2)));
    for mono in [true, false] {
        for readings in [["f", "i"], ["fi", "fi"]] {
            let mut builder = DocumentBuilder::new("ab");
            if mono {
                builder.mono_ruby(0..2, readings).unwrap();
            } else {
                builder.jukugo_ruby(0..2, readings).unwrap();
            }
            let book = builder.build().unwrap();
            let saved = jlreq::replay::write(&book, &options, &fonts);
            let replay = jlreq::replay::read(&saved).unwrap();
            let first = readings[0].len();
            let expected = vec![0..first, first..first + readings[1].len()];
            assert_eq!(
                replay
                    .replay(&fonts)
                    .as_ref()
                    .map(ranges)
                    .map_err(jlreq::LayoutError::code),
                Ok(expected)
            );
        }
    }
}

#[test]
fn a_ligature_cannot_hide_a_base_grapheme_with_its_own_reading() {
    let (fonts, _, _) = styled_fonts().unwrap();
    let options = layout_options(LINE_EXTENT, DEFAULT_SIZE).unwrap();
    let mut builder = DocumentBuilder::new("ab\nfi");
    builder.jukugo_ruby(3..5, ["a", "b"]).unwrap();
    let doc = builder.build().unwrap();
    let layout = jlreq::layout_document(&doc, &fonts, options);
    let sources = layout
        .as_ref()
        .map(|layout| {
            layout
                .glyphs()
                .filter(|glyph| glyph.annotation().is_none())
                .map(jlreq::GlyphPlacement::source_range)
                .collect::<Vec<_>>()
        })
        .map_err(jlreq::LayoutError::code);
    assert_eq!(sources, Ok(vec![0..1, 1..2, 3..4, 4..5]));
    assert_eq!(layout.unwrap().lines().len(), 2);
}

#[test]
fn associated_ruby_runs_inherit_their_own_base_font_and_features() -> Result<(), FixtureError> {
    let (fonts, alpha, beta) = styled_fonts()?;
    let liga = OpenTypeTag::try_new("liga")?;
    let weight = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 725.0)?;
    let width = FontVariation::try_new(OpenTypeTag::try_new("wdth")?, 80.0)?;
    for kind in [RubyKind::Mono, RubyKind::Jukugo] {
        let mut builder = DocumentBuilder::new("ab");
        builder.span(
            0..1,
            SpanStyle::plain()
                .with_family("Alpha")
                .with_font_size(FontSize::try_new(32.0)?)
                .with_language("tr")?
                .with_feature(OpenTypeFeature::new(liga, 0))
                .with_variation(weight),
        )?;
        builder.span(
            1..2,
            SpanStyle::plain()
                .with_family("Beta")
                .with_font_size(FontSize::try_new(24.0)?)
                .with_feature(OpenTypeFeature::new(liga, 1))
                .with_variation(width),
        )?;
        builder.ruby(
            0..2,
            "fifi",
            jlreq::RubyOptions::new(kind)
                .with_runs([RubyRun::new(0..1, 0..2), RubyRun::new(1..2, 2..4)]),
        )?;
        let layout = jlreq::layout_document(
            &builder.build()?,
            &fonts,
            layout_options(LINE_EXTENT, DEFAULT_SIZE)?,
        )?;
        let first: Vec<_> = layout
            .glyphs()
            .filter(|glyph| {
                glyph
                    .annotation()
                    .is_some_and(|source| source.range().start < 2)
            })
            .collect();
        let second: Vec<_> = layout
            .glyphs()
            .filter(|glyph| {
                glyph
                    .annotation()
                    .is_some_and(|source| source.range().start >= 2)
            })
            .collect();
        ensure(
            first.len() == 2,
            format!("{kind:?}: first reading must disable ligatures"),
        )?;
        ensure(
            second.len() == 1,
            format!("{kind:?}: second reading must keep its ligature"),
        )?;
        let first_size = half_base_size(&layout, 0)?;
        let second_size = half_base_size(&layout, 1)?;
        ensure(
            first.iter().all(|glyph| {
                glyph.font_id() == &alpha
                    && glyph.font_size_26_6() == first_size
                    && glyph.variations() == [weight]
            }),
            format!("{kind:?}: first base style was not inherited"),
        )?;
        ensure(
            second.iter().all(|glyph| {
                glyph.font_id() == &beta
                    && glyph.font_size_26_6() == second_size
                    && glyph.variations() == [width]
            }),
            format!("{kind:?}: second base style was not inherited"),
        )?;
    }
    Ok(())
}

#[test]
fn equal_size_emphasis_bases_keep_distinct_font_styles() -> Result<(), FixtureError> {
    let (fonts, alpha, beta) = styled_fonts()?;
    let mut builder = DocumentBuilder::new("ab");
    builder.span(0..1, SpanStyle::plain().with_family("Alpha"))?;
    builder.span(1..2, SpanStyle::plain().with_family("Beta"))?;
    builder.emphasis_dots(0..2, 'f')?;
    let layout = jlreq::layout_document(
        &builder.build()?,
        &fonts,
        layout_options(LINE_EXTENT, DEFAULT_SIZE)?,
    )?;
    for glyph in layout.glyphs().filter(|glyph| glyph.annotation().is_some()) {
        let expected = if glyph.source_range().start == 0 {
            &alpha
        } else {
            &beta
        };
        ensure(
            glyph.font_id() == expected,
            format!("emphasis at {:?} lost its font style", glyph.source_range()),
        )?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum Annotation {
    Ruby,
    Reference,
    Superscript,
    Subscript,
    Emphasis,
}

impl Annotation {
    const ALL: [Self; 5] = {
        match Self::Ruby {
            Self::Ruby | Self::Reference | Self::Superscript | Self::Subscript | Self::Emphasis => {
            },
        }
        [
            Self::Ruby,
            Self::Reference,
            Self::Superscript,
            Self::Subscript,
            Self::Emphasis,
        ]
    };

    fn attach(self, builder: &mut DocumentBuilder) -> Result<(), FixtureError> {
        let base = 0..BASE.len();
        match self {
            Self::Ruby => builder.group_ruby(base, READING)?,
            Self::Reference => builder.reference_mark(base, READING)?,
            Self::Superscript => builder.script(base, READING, ScriptPosition::Superscript)?,
            Self::Subscript => builder.script(base, READING, ScriptPosition::Subscript)?,
            Self::Emphasis => builder.emphasis_dots(base, '・')?,
        };
        Ok(())
    }
}

fn ensure(condition: bool, context: impl Into<String>) -> Result<(), FixtureError> {
    if condition {
        Ok(())
    } else {
        Err(FixtureError::Mismatch(context.into()))
    }
}

#[test]
fn every_annotation_sizes_itself_against_its_styled_base() -> Result<(), FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut failures = Vec::new();
    for annotation in Annotation::ALL {
        for mode in WritingMode::ALL {
            for scale in [
                GlyphScale::NONE,
                GlyphScale::try_new(0.5, 1.0)?,
                GlyphScale::try_new(1.0, 0.5)?,
            ] {
                let mut builder = DocumentBuilder::new(BASE);
                builder.span(
                    0..BASE.len(),
                    SpanStyle::plain()
                        .with_font_size(FontSize::try_new(BASE_SIZE)?)
                        .with_scale(scale),
                )?;
                annotation.attach(&mut builder)?;
                let layout = jlreq::layout_document(
                    &builder.build()?,
                    &fonts,
                    layout_options(LINE_EXTENT, DEFAULT_SIZE)?
                        .with_ruby_scale(RubyScale::HALF)
                        .with_writing_mode(mode),
                )?;
                let base = layout
                    .glyphs()
                    .find(|glyph| glyph.annotation().is_none())
                    .ok_or_else(|| FixtureError::Mismatch(String::from("base glyph is missing")))?;
                let marks: Vec<_> = layout
                    .glyphs()
                    .filter(|glyph| glyph.annotation().is_some())
                    .collect();
                ensure(
                    !marks.is_empty(),
                    format!("{annotation:?}: no annotation glyphs"),
                )?;
                for mark in marks {
                    if mark.font_size_26_6() != base.font_size_26_6().half_rounded_up()
                        || mark.inline_size_26_6() != base.inline_size_26_6().half_rounded_up()
                    {
                        failures.push(format!(
                            "{annotation:?}/{mode:?}/{scale:?}: base {:?}x{:?}, annotation {:?}x{:?}",
                            base.inline_size_26_6(), base.font_size_26_6(),
                            mark.inline_size_26_6(), mark.font_size_26_6(),
                        ));
                    }
                }
            }
        }
    }
    ensure(
        failures.is_empty(),
        format!("styled annotation size mismatches: {failures:?}"),
    )?;
    Ok(())
}
