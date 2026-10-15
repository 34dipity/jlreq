// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Line-level UAX #9 behavior at wrapped whitespace.

use std::sync::Arc;

mod bidi_support;
mod condition_support;
mod equality_support;

use bidi_support::{FixtureError, ensure, ensure_eq};

use jlreq::{Affinity, BaseDirection, DocumentBuilder, FontLibrary, LayoutOptions, WritingMode};
use unicode_bidi::{Level, ParagraphBidiInfo};

#[test]
fn wrapped_whitespace_uses_the_line_reset_level() -> Result<(), FixtureError> {
    const FONT_SIZE: f32 = 16.0;
    const LINE_EXTENTS: &[f32] = &[32.0, 40.0, 48.0, 56.0];
    const TEXT: &str = "\u{05d0}\u{05d1} \u{05d2}\u{05d3}";
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let bidi = ParagraphBidiInfo::new(TEXT, Some(Level::ltr()));
    let mut witnessed_reset = false;
    for extent in LINE_EXTENTS {
        let options = LayoutOptions::try_new(*extent, FONT_SIZE)?
            .with_base_direction(BaseDirection::LeftToRight);
        let layout = jlreq::layout(TEXT, &fonts, options)?;
        for line in layout.lines() {
            let reset = bidi.reordered_levels(line.range());
            for glyph in line.glyphs() {
                let offset = glyph.source_range().start;
                let expected = reset[offset].number();
                if expected != bidi.levels[offset].number() {
                    witnessed_reset = true;
                    ensure_eq!(glyph.bidi_level(), expected, "{extent}: {glyph:?}");
                }
            }
        }
    }
    ensure!(witnessed_reset, "fixture must exercise UAX #9 rule L1");
    Ok(())
}

#[test]
fn reset_levels_drive_visual_order_and_caret_edges() -> Result<(), FixtureError> {
    const FONT_SIZE: f32 = 16.0;
    const LINE_EXTENT: f32 = 256.0;
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for (text, direction, break_at, expected_order, expected_space_level) in [
        (
            "\u{05d0}\u{05d1} \u{05d2}\u{05d3}",
            BaseDirection::LeftToRight,
            5,
            vec![2, 0, 4],
            0,
        ),
        ("AB CD", BaseDirection::RightToLeft, 3, vec![2, 0, 1], 1),
    ] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let mut builder = DocumentBuilder::new(text);
            builder.mandatory_break(break_at)?;
            let document = builder.build()?;
            let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                .with_base_direction(direction)
                .with_writing_mode(mode);
            let layout = jlreq::layout_document(&document, &fonts, options)?;
            let line = layout
                .lines()
                .first()
                .ok_or(FixtureError::Missing("first line"))?;
            let order: Vec<_> = line
                .glyphs()
                .iter()
                .map(|glyph| glyph.source_range().start)
                .collect();
            ensure_eq!(order, expected_order, "{direction:?} {mode:?}");
            let space = line
                .glyphs()
                .iter()
                .find(|glyph| text.get(glyph.source_range()) == Some(" "))
                .ok_or(FixtureError::Missing("reset whitespace"))?;
            ensure_eq!(space.bidi_level(), expected_space_level);
            let before = layout
                .caret_rect(space.source_range().start, Affinity::Upstream)
                .ok_or(FixtureError::Missing("whitespace leading caret"))?
                .as_26_6();
            let after = layout
                .caret_rect(space.source_range().end, Affinity::Downstream)
                .ok_or(FixtureError::Missing("whitespace trailing caret"))?
                .as_26_6();
            let (x, y, width, height) = space.cell_bounds().as_26_6();
            let (start, end, before, after) = match mode {
                WritingMode::HorizontalTb => (x, x + width, before.0, after.0),
                WritingMode::VerticalRl => (y, y + height, before.1, after.1),
                _ => return Err(FixtureError::UnsupportedMode),
            };
            let expected = if expected_space_level % 2 == 0 {
                (start, end)
            } else {
                (end, start)
            };
            ensure_eq!((before, after), expected, "{direction:?} {mode:?}");
        }
    }
    Ok(())
}

#[test]
fn separators_and_isolate_tails_use_native_line_levels() -> Result<(), FixtureError> {
    const FONT_SIZE: f32 = 16.0;
    const LINE_EXTENT: f32 = 256.0;
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for text in [
        "\u{202b}\u{05d0}\u{05d1} \t\u{05d2}\u{05d3}\u{202c}",
        "\u{05d0}\u{05d1} \u{2066}\u{2069}\u{05d2}\u{05d3}",
        "\u{05d0}\u{05d1} \u{2067}\u{2069}\u{05d2}\u{05d3}",
        "\u{05d0}\u{05d1} \u{2068}\u{2069}\u{05d2}\u{05d3}",
        "\u{202b}\u{05d0}\u{05d1}\u{202c}X",
    ] {
        for direction in [BaseDirection::LeftToRight, BaseDirection::RightToLeft] {
            let base = match direction {
                BaseDirection::LeftToRight => Level::ltr(),
                BaseDirection::RightToLeft => Level::rtl(),
                BaseDirection::Auto => {
                    return Err(FixtureError::Missing("explicit fixture direction"));
                },
                _ => {
                    return Err(FixtureError::Missing(
                        "supported explicit fixture direction",
                    ));
                },
            };
            let native = ParagraphBidiInfo::new(text, Some(base));
            let break_at = text
                .find('\u{2069}')
                .map(|at| at + '\u{2069}'.len_utf8())
                .or_else(|| text.find('\u{202c}'));
            for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
                let mut builder = DocumentBuilder::new(text);
                if let Some(at) = break_at {
                    builder.mandatory_break(at)?;
                }
                let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                    .with_base_direction(direction)
                    .with_writing_mode(mode);
                let layout = jlreq::layout_document(&builder.build()?, &fonts, options)?;
                for line in layout.lines() {
                    let expected = native.reordered_levels(line.range());
                    for glyph in line.glyphs() {
                        ensure_eq!(
                            glyph.bidi_level(),
                            expected[glyph.source_range().start].number(),
                            "{text:?} {direction:?} {mode:?}"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn nested_furiwake_keeps_its_outer_lanes_whole() -> Result<(), FixtureError> {
    const TEXT: &str = "\u{05d0}\u{05d1}\u{05d2}\u{05d3}X";
    const OUTER_END: usize = 8;
    const INNER_START: usize = 2;
    const INNER_END: usize = 4;
    const FONT_SIZE: f32 = 16.0;
    const LINE_EXTENT: f32 = 32.0;
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let mut builder = DocumentBuilder::new(TEXT);
        builder.furiwake(0..OUTER_END, 2, 0.0)?;
        builder.emphasis_dots(INNER_START..INNER_END, '・')?;
        let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
            .with_base_direction(BaseDirection::RightToLeft)
            .with_writing_mode(mode);
        let layout = jlreq::layout_document(&builder.build()?, &fonts, options)?;
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{mode:?}: {report}");
        for line in layout.lines() {
            let body: Vec<_> = line
                .glyphs()
                .iter()
                .filter(|glyph| glyph.annotation().is_none())
                .collect();
            let order: Vec<_> = body
                .iter()
                .map(|glyph| glyph.source_range().start)
                .collect();
            if line.range().contains(&INNER_START) {
                ensure_eq!(order, [8, 0, 2, 4, 6]);
                let inline_at = |offset| -> Result<i32, FixtureError> {
                    let glyph = body
                        .iter()
                        .find(|glyph| glyph.source_range().start == offset)
                        .ok_or(FixtureError::Missing("lane glyph"))?;
                    match mode {
                        WritingMode::HorizontalTb => Ok(glyph.origin().x_26_6()),
                        WritingMode::VerticalRl => Ok(glyph.origin().y_26_6()),
                        _ => Err(FixtureError::UnsupportedMode),
                    }
                };
                ensure_eq!(inline_at(0)?, inline_at(4)?);
                ensure_eq!(inline_at(2)?, inline_at(6)?);
                let marked = body
                    .iter()
                    .find(|glyph| glyph.source_range().start == INNER_START)
                    .ok_or(FixtureError::Missing("inner marked glyph"))?;
                ensure_eq!(marked.construct(), Some(1));
                assert_mark_tracks_base(&layout, marked, mode)?;
            }
        }
    }
    Ok(())
}

#[test]
fn nested_warichu_keeps_its_outer_lanes_whole() -> Result<(), FixtureError> {
    const TEXT: &str = "\u{05d0}\u{05d1}\u{05d2}\u{05d3}X";
    const OUTER_END: usize = 8;
    const INNER_START: usize = 2;
    const INNER_END: usize = 4;
    const FONT_SIZE: f32 = 16.0;
    const LINE_EXTENT: f32 = 32.0;
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for inner_first in [false, true] {
            let mut builder = DocumentBuilder::new(TEXT);
            if inner_first {
                builder.emphasis_dots(INNER_START..INNER_END, '・')?;
                builder.warichu(0..OUTER_END)?;
            } else {
                builder.warichu(0..OUTER_END)?;
                builder.emphasis_dots(INNER_START..INNER_END, '・')?;
            }
            let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
                .with_base_direction(BaseDirection::RightToLeft)
                .with_writing_mode(mode);
            let document = builder.build()?;
            let inner_ordinal = document.constructs().position(|construct| matches!(construct, jlreq::InlineConstruct::EmphasisDots { range, .. } if range == (INNER_START..INNER_END)))
                .ok_or(FixtureError::Missing("inner construct"))?;
            let layout = jlreq::layout_document(&document, &fonts, options)?;
            let report = jlreq::verify::inspect(&layout);
            ensure!(
                report.is_sound(),
                "{mode:?} inner_first={inner_first}: {report}\n{:?}",
                layout.glyphs().collect::<Vec<_>>()
            );
            let body: Vec<_> = layout
                .glyphs()
                .filter(|glyph| glyph.annotation().is_none())
                .collect();
            let order: Vec<_> = body
                .iter()
                .map(|glyph| glyph.source_range().start)
                .collect();
            ensure_eq!(order, [8, 0, 2, 4, 6]);
            let inline_at = |offset| -> Result<i32, FixtureError> {
                let glyph = body
                    .iter()
                    .find(|glyph| glyph.source_range().start == offset)
                    .ok_or(FixtureError::Missing("lane glyph"))?;
                match mode {
                    WritingMode::HorizontalTb => Ok(glyph.origin().x_26_6()),
                    WritingMode::VerticalRl => Ok(glyph.origin().y_26_6()),
                    _ => Err(FixtureError::UnsupportedMode),
                }
            };
            ensure_eq!(inline_at(0)?, inline_at(4)?);
            ensure_eq!(inline_at(2)?, inline_at(6)?);
            let marked = body
                .iter()
                .find(|glyph| glyph.source_range().start == INNER_START)
                .ok_or(FixtureError::Missing("inner marked glyph"))?;
            ensure_eq!(marked.construct(), Some(inner_ordinal));
            assert_mark_tracks_base(&layout, marked, mode)?;
        }
    }
    Ok(())
}

fn assert_mark_tracks_base(
    layout: &jlreq::TextLayout,
    base: &jlreq::GlyphPlacement,
    mode: WritingMode,
) -> Result<(), FixtureError> {
    const HALF: i32 = 2;
    let mark = layout
        .glyphs()
        .find(|glyph| glyph.annotation().is_some() && glyph.construct() == base.construct())
        .ok_or(FixtureError::Missing("emphasis mark"))?;
    let geometry = base.geometry_26_6();
    let (base_inline, base_advance, mark_inline) = match mode {
        WritingMode::HorizontalTb => (geometry.0, geometry.2.abs(), mark.origin().x_26_6()),
        WritingMode::VerticalRl => (geometry.1, geometry.3.abs(), mark.origin().y_26_6()),
        _ => return Err(FixtureError::UnsupportedMode),
    };
    let centered = base_advance
        .checked_sub(mark.inline_size_fixed().units())
        .and_then(|surplus| surplus.checked_div(HALF))
        .and_then(|surplus| base_inline.checked_add(surplus))
        .ok_or(FixtureError::Overflow("centered emphasis coordinate"))?;
    ensure_eq!(
        mark_inline,
        centered,
        "{mode:?}: mark must follow its visual base"
    );
    Ok(())
}
