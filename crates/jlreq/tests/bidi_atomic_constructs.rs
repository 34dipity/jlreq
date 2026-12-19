// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inner attribution must not split a structure whose base is indivisible.

use std::sync::Arc;

mod bidi_support;
mod condition_support;
mod equality_support;

use bidi_support::{FixtureError, ensure, ensure_eq};

use jlreq::{
    BaseDirection, DocumentBuilder, FontLibrary, LayoutOptions, RubyKind, RubyRun, ScriptPosition,
    WritingMode,
};

const TEXT: &str = "\u{05d0}\u{05d1}\u{05d2}\u{05d3}X";
const BASE_END: usize = 8;
const INNER_START: usize = 2;
const INNER_END: usize = 4;
const FONT_SIZE: f32 = 16.0;
const LINE_EXTENT: f32 = 256.0;
const JIDORI_CELLS: u16 = 4;
const EXPECTED: [usize; 5] = [8, 0, 2, 4, 6];
const RUN_MID: usize = 4;
const READING_MID: usize = 6;

struct RubyAssociation {
    base: std::ops::Range<usize>,
    reading: std::ops::Range<usize>,
}

#[derive(Debug, Clone, Copy)]
enum Outer {
    GroupRuby,
    Reference,
    Script,
    Jidori,
    Formula,
    TateChuYoko,
}

#[test]
fn a_complete_annotation_reading_has_its_own_line_levels_and_visual_order()
-> Result<(), FixtureError> {
    const BASE: &str = "日本";
    const READING: &str = "\u{05d0}\u{05d1} \u{05d0}\u{05d1}";
    const SPACE: std::ops::Range<usize> = 4..5;
    const ORDER: [usize; 5] = [7, 5, 4, 2, 0];
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut failures = Vec::new();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let mut builder = DocumentBuilder::new(BASE);
        builder.group_ruby(0..BASE.len(), READING)?;
        let layout = jlreq::layout_document(
            &builder.build()?,
            &fonts,
            LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                .with_base_direction(BaseDirection::LeftToRight)
                .with_writing_mode(mode),
        )?;
        let marks: Vec<_> = layout
            .glyphs()
            .filter(|glyph| glyph.annotation().is_some())
            .collect();
        let space = marks
            .iter()
            .find(|glyph| {
                glyph
                    .annotation()
                    .is_some_and(|annotation| annotation.range() == SPACE)
            })
            .ok_or(FixtureError::Missing("reading whitespace"))?;
        if space.bidi_level() != unicode_bidi::Level::rtl().number() {
            failures.push(format!(
                "{mode:?}: internal reading whitespace level {}",
                space.bidi_level()
            ));
        }
        let order: Vec<_> = marks
            .iter()
            .filter_map(|glyph| {
                glyph
                    .annotation()
                    .map(|annotation| annotation.range().start)
            })
            .collect();
        if order != ORDER {
            failures.push(format!("{mode:?}: reading visual order {order:?}"));
        }
    }
    ensure!(
        failures.is_empty(),
        "whole reading bidi failed: {failures:?}"
    );
    Ok(())
}

#[test]
fn admitted_annotation_separators_keep_one_inline_inference_context() -> Result<(), FixtureError> {
    const BASE: &str = "日本";
    const MIN_PARAGRAPHS: usize = 2;
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for reading in [
        "\u{05d0}\u{05d1}\nAB",
        "\u{05d0}\u{05d1}\r\nAB",
        "AB\u{2029}\u{05d0}\u{05d1}",
        "\u{05d0}\u{05d1}\u{0085}AB",
    ] {
        let split = unicode_bidi::BidiInfo::new(reading, None);
        ensure!(
            split.paragraphs.len() >= MIN_PARAGRAPHS,
            "the separator fixture must span native paragraphs"
        );
        let single = unicode_bidi::ParagraphBidiInfo::new(reading, None);
        let levels = single.reordered_levels(0..reading.len());
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            for attachment in [Outer::GroupRuby, Outer::Reference, Outer::Script] {
                let mut builder = DocumentBuilder::new(BASE);
                match attachment {
                    Outer::GroupRuby => {
                        builder.group_ruby(0..BASE.len(), reading)?;
                    },
                    Outer::Reference => {
                        builder.reference_mark(0..BASE.len(), reading)?;
                    },
                    Outer::Script => {
                        builder.script(0..BASE.len(), reading, ScriptPosition::Superscript)?;
                    },
                    Outer::Jidori | Outer::Formula | Outer::TateChuYoko => {
                        return Err(FixtureError::Missing("reading-bearing fixture construct"));
                    },
                }
                let layout = jlreq::layout_document(
                    &builder.build()?,
                    &fonts,
                    LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                        .with_base_direction(BaseDirection::Auto)
                        .with_writing_mode(mode),
                )?;
                ensure_eq!(layout.lines().len(), 1);
                let marks: Vec<_> = layout
                    .glyphs()
                    .filter(|glyph| glyph.annotation().is_some())
                    .collect();
                ensure!(
                    !marks.is_empty(),
                    "the separator fixture must produce annotation glyphs"
                );
                for mark in marks {
                    let local = mark
                        .annotation()
                        .ok_or(FixtureError::Missing("annotation"))?
                        .range();
                    let expected = levels
                        .get(local.start)
                        .ok_or(FixtureError::Missing("native reading level"))?
                        .number();
                    ensure_eq!(
                        mark.bidi_level(),
                        expected,
                        "{attachment:?} {mode:?} {reading:?}"
                    );
                    ensure_eq!(mark.source_range(), 0..BASE.len());
                }
            }
        }
    }
    Ok(())
}

#[test]
fn emphasis_alone_keeps_the_plain_text_l2_order() -> Result<(), FixtureError> {
    const ORDER: [usize; 5] = [8, 6, 4, 2, 0];
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for emphasized in [false, true] {
            let mut builder = DocumentBuilder::new(TEXT);
            if emphasized {
                builder.emphasis_dots(0..BASE_END, '・')?;
            }
            let layout = jlreq::layout_document(
                &builder.build()?,
                &fonts,
                LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                    .with_base_direction(BaseDirection::RightToLeft)
                    .with_writing_mode(mode),
            )?;
            let order: Vec<_> = layout
                .glyphs()
                .filter(|glyph| glyph.annotation().is_none())
                .map(|glyph| glyph.source_range().start)
                .collect();
            ensure_eq!(order, ORDER, "{mode:?} emphasized={emphasized}");
            if emphasized {
                for mark in layout.glyphs().filter(|glyph| glyph.annotation().is_some()) {
                    ensure_eq!(
                        mark.source_range().len(),
                        TEXT.chars()
                            .next()
                            .ok_or(FixtureError::Missing("base letter"))?
                            .len_utf8()
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn separate_ruby_runs_keep_each_reading_on_its_visual_base() -> Result<(), FixtureError> {
    const READING: &str = "かきくけ";
    const MONO_ORDER: [usize; 5] = [8, 6, 4, 2, 0];
    const JUKUGO_ORDER: [usize; 5] = [8, 4, 6, 0, 2];
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for kind in [RubyKind::Mono, RubyKind::Jukugo] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let mut builder = DocumentBuilder::new(TEXT);
            let runs = if kind == RubyKind::Mono {
                vec![]
            } else {
                vec![
                    RubyRun::new(0..RUN_MID, 0..READING_MID),
                    RubyRun::new(RUN_MID..BASE_END, READING_MID..READING.len()),
                ]
            };
            builder.ruby(
                0..BASE_END,
                READING,
                jlreq::RubyOptions::new(kind).with_runs(runs),
            )?;
            builder.emphasis_dots(INNER_START..INNER_END, '・')?;
            let document = builder.build()?;
            let ruby = document
                .constructs()
                .position(|construct| matches!(construct, jlreq::InlineConstruct::Ruby { .. }))
                .ok_or(FixtureError::Missing("ruby construct"))?;
            let layout = jlreq::layout_document(
                &document,
                &fonts,
                LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                    .with_base_direction(BaseDirection::RightToLeft)
                    .with_writing_mode(mode),
            )?;
            let body: Vec<_> = layout
                .glyphs()
                .filter(|glyph| glyph.annotation().is_none())
                .collect();
            let order: Vec<_> = body
                .iter()
                .map(|glyph| glyph.source_range().start)
                .collect();
            let expected = if kind == RubyKind::Mono {
                MONO_ORDER
            } else {
                JUKUGO_ORDER
            };
            ensure_eq!(order, expected, "{kind:?} {mode:?}");
            for association in ruby_associations(kind, READING)? {
                assert_reading_center(&layout, ruby, &association, mode)?;
                let RubyAssociation { base, reading } = association;
                let marks: Vec<_> = layout
                    .glyphs()
                    .filter(|glyph| {
                        glyph.annotation().is_some_and(|annotation| {
                            annotation.construct() == ruby
                                && reading.start <= annotation.range().start
                                && annotation.range().end <= reading.end
                        })
                    })
                    .collect();
                ensure!(
                    !marks.is_empty(),
                    "every ruby association must have reading glyphs"
                );
                for mark in marks {
                    ensure_eq!(mark.source_range(), base);
                }
            }
        }
    }
    Ok(())
}

fn ruby_associations(kind: RubyKind, reading: &str) -> Result<Vec<RubyAssociation>, FixtureError> {
    if kind == RubyKind::Mono {
        TEXT.get(..BASE_END)
            .ok_or(FixtureError::Missing("complete ruby base"))?
            .char_indices()
            .zip(reading.char_indices())
            .map(|((base, letter), (annotation, kana))| {
                Ok(RubyAssociation {
                    base: base..base
                        .checked_add(letter.len_utf8())
                        .ok_or(FixtureError::Overflow("mono ruby base end"))?,
                    reading: annotation
                        ..annotation
                            .checked_add(kana.len_utf8())
                            .ok_or(FixtureError::Overflow("mono ruby reading end"))?,
                })
            })
            .collect()
    } else {
        Ok(vec![
            RubyAssociation {
                base: 0..RUN_MID,
                reading: 0..READING_MID,
            },
            RubyAssociation {
                base: RUN_MID..BASE_END,
                reading: READING_MID..reading.len(),
            },
        ])
    }
}

fn assert_reading_center(
    layout: &jlreq::TextLayout,
    ruby: usize,
    association: &RubyAssociation,
    mode: WritingMode,
) -> Result<(), FixtureError> {
    const HALF: i32 = 2;
    let RubyAssociation { base, reading } = association;
    let inline = |glyph: &jlreq::GlyphPlacement| -> Result<(i32, i32), FixtureError> {
        let raw = glyph.geometry_26_6();
        match mode {
            WritingMode::HorizontalTb => Ok((raw.0, raw.2.abs())),
            WritingMode::VerticalRl => Ok((raw.1, raw.3.abs())),
            _ => Err(FixtureError::UnsupportedMode),
        }
    };
    let body: Vec<_> = layout
        .glyphs()
        .filter(|glyph| {
            glyph.annotation().is_none()
                && base.start <= glyph.source_range().start
                && glyph.source_range().end <= base.end
        })
        .map(inline)
        .collect::<Result<_, _>>()?;
    let marks: Vec<_> = layout
        .glyphs()
        .filter(|glyph| {
            glyph.annotation().is_some_and(|annotation| {
                annotation.construct() == ruby
                    && reading.start <= annotation.range().start
                    && annotation.range().end <= reading.end
            })
        })
        .map(inline)
        .collect::<Result<_, _>>()?;
    let start = body
        .iter()
        .map(|(origin, _)| *origin)
        .min()
        .ok_or(FixtureError::Missing("ruby base"))?;
    let end = body
        .iter()
        .map(|(origin, advance)| {
            origin
                .checked_add(*advance)
                .ok_or(FixtureError::Overflow("ruby base end"))
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .max()
        .ok_or(FixtureError::Missing("ruby base end"))?;
    let extent = marks
        .iter()
        .try_fold(0_i32, |sum, (_, advance)| sum.checked_add(*advance))
        .ok_or(FixtureError::Overflow("reading extent"))?;
    let expected = end
        .checked_sub(start)
        .and_then(|width| width.checked_sub(extent))
        .and_then(|surplus| surplus.checked_div(HALF))
        .and_then(|surplus| start.checked_add(surplus))
        .ok_or(FixtureError::Overflow("reading center"))?;
    let actual = marks
        .iter()
        .map(|(origin, _)| *origin)
        .min()
        .ok_or(FixtureError::Missing("reading"))?;
    ensure_eq!(
        actual,
        expected,
        "{mode:?}: reading {reading:?} must follow base {base:?}"
    );
    Ok(())
}

#[test]
fn nested_attribution_preserves_each_indivisible_outer_base() -> Result<(), FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut failures = Vec::new();
    for outer in [
        Outer::GroupRuby,
        Outer::Reference,
        Outer::Script,
        Outer::Jidori,
        Outer::Formula,
        Outer::TateChuYoko,
    ] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let mut builder = DocumentBuilder::new(TEXT);
            match outer {
                Outer::GroupRuby => {
                    builder.group_ruby(0..BASE_END, "かん")?;
                },
                Outer::Reference => {
                    builder.reference_mark(0..BASE_END, "※")?;
                },
                Outer::Script => {
                    builder.script(0..BASE_END, "2", ScriptPosition::Superscript)?;
                },
                Outer::Jidori => {
                    builder.jidori(0..BASE_END, JIDORI_CELLS)?;
                },
                Outer::Formula => {
                    builder.formula(0..BASE_END)?;
                },
                Outer::TateChuYoko => {
                    builder.tate_chu_yoko(0..BASE_END)?;
                },
            }
            builder.emphasis_dots(INNER_START..INNER_END, '・')?;
            let document = builder.build()?;
            let inner = document.constructs().position(|construct| matches!(construct, jlreq::InlineConstruct::EmphasisDots { range, .. } if range == (INNER_START..INNER_END))).ok_or(FixtureError::Missing("inner construct"))?;
            let layout = jlreq::layout_document(
                &document,
                &fonts,
                LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                    .with_base_direction(BaseDirection::RightToLeft)
                    .with_writing_mode(mode),
            )?;
            let body: Vec<_> = layout
                .glyphs()
                .filter(|glyph| glyph.annotation().is_none())
                .collect();
            let order: Vec<_> = body
                .iter()
                .map(|glyph| glyph.source_range().start)
                .collect();
            if order != EXPECTED {
                failures.push(format!("{outer:?} {mode:?}: {order:?}"));
            }
            let marked = body
                .iter()
                .find(|glyph| glyph.source_range().start == INNER_START)
                .ok_or(FixtureError::Missing("inner glyph"))?;
            ensure_eq!(marked.construct(), Some(inner), "{outer:?} {mode:?}");
        }
    }
    ensure!(
        failures.is_empty(),
        "outer atomic bases were split: {failures:?}"
    );
    Ok(())
}
