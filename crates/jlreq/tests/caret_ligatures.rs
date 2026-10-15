// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Editor positions inside a shaped multi-grapheme ligature.

use std::sync::Arc;

mod bidi_support;
mod condition_support;
mod equality_support;

use bidi_support::{FixtureError, ensure, ensure_eq};
use jlreq::{Affinity, FontLibrary, LayoutOptions, Rect, TextLayout, WritingMode};

const TEXT: &str = "fi";
const INTERIOR: usize = 'f'.len_utf8();
const FONT_SIZE: f32 = 32.0;
const LINE_EXTENT: f32 = 256.0;

fn layout(mode: WritingMode) -> Result<TextLayout, FixtureError> {
    ligature_layout(TEXT, mode, FONT_SIZE)
}

fn ligature_layout(text: &str, mode: WritingMode, size: f32) -> Result<TextLayout, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(
        font_test_data::NOTOSERIF_AUTOHINT_SHAPING,
    ))?;
    let layout = jlreq::layout(
        text,
        &fonts,
        LayoutOptions::try_new(LINE_EXTENT, size)?.with_writing_mode(mode),
    )?;
    let glyphs: Vec<_> = layout.glyphs().collect();
    ensure_eq!(
        glyphs.len(),
        1_usize,
        "fixture must shape one ligature: {glyphs:?}"
    );
    let glyph = glyphs.first().ok_or(FixtureError::Missing("ligature"))?;
    ensure_eq!(glyph.source_range(), 0_usize..text.len());
    ensure!(glyph.glyph_id() != 0_u32, "fixture must have a real glyph");
    ensure_eq!(layout.next_grapheme_boundary(0), Some(INTERIOR));
    Ok(layout)
}

const fn extent(rect: Rect, mode: WritingMode) -> Result<i32, FixtureError> {
    match mode {
        WritingMode::HorizontalTb => Ok(rect.as_26_6().2),
        WritingMode::VerticalRl => Ok(rect.as_26_6().3),
        _ => Err(FixtureError::UnsupportedMode),
    }
}

const fn inline(rect: Rect, mode: WritingMode) -> Result<i32, FixtureError> {
    match mode {
        WritingMode::HorizontalTb => Ok(rect.as_26_6().0),
        WritingMode::VerticalRl => Ok(rect.as_26_6().1),
        _ => Err(FixtureError::UnsupportedMode),
    }
}

#[test]
fn interior_ligature_caret_is_between_its_outer_edges() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(mode)?;
        let start = inline(
            layout
                .caret_rect(0, Affinity::Upstream)
                .ok_or(FixtureError::Missing("start"))?,
            mode,
        )?;
        let end = inline(
            layout
                .caret_rect(TEXT.len(), Affinity::Downstream)
                .ok_or(FixtureError::Missing("end"))?,
            mode,
        )?;
        for affinity in [Affinity::Upstream, Affinity::Downstream] {
            let middle = inline(
                layout
                    .caret_rect(INTERIOR, affinity)
                    .ok_or(FixtureError::Missing("interior"))?,
                mode,
            )?;
            let position = middle
                .checked_sub(start.min(end))
                .ok_or(FixtureError::Overflow("interior caret position"))?;
            let extent = start
                .max(end)
                .checked_sub(start.min(end))
                .ok_or(FixtureError::Overflow("ligature extent"))?;
            ensure!(
                0_i32 < position && position < extent,
                "{mode:?} {affinity:?}: {start}, {middle}, {end}"
            );
        }
    }
    Ok(())
}

#[test]
fn visual_motion_visits_the_grapheme_inside_a_ligature() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(mode)?;
        let next = layout
            .next_visual_caret(0, Affinity::Upstream)
            .ok_or(FixtureError::Missing("next caret"))?;
        ensure_eq!(next.byte_offset(), INTERIOR, "{mode:?}: forward motion");
        let previous = layout
            .prev_visual_caret(TEXT.len(), Affinity::Downstream)
            .ok_or(FixtureError::Missing("previous caret"))?;
        ensure_eq!(
            previous.byte_offset(),
            INTERIOR,
            "{mode:?}: backward motion"
        );
    }
    Ok(())
}

#[test]
fn hit_testing_can_select_the_grapheme_inside_a_ligature() -> Result<(), FixtureError> {
    const HALF: f32 = 0.5;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(mode)?;
        let glyph = layout
            .glyphs()
            .next()
            .ok_or(FixtureError::Missing("ligature"))?;
        let bounds = glyph.cell_bounds();
        let x = HALF.mul_add(bounds.width(), bounds.x());
        let y = HALF.mul_add(bounds.height(), bounds.y());
        let hit = layout.hit_test_xy(x, y)?;
        ensure_eq!(hit.byte_offset(), INTERIOR, "{mode:?}: ligature midpoint");
    }
    Ok(())
}

#[test]
fn selecting_one_grapheme_uses_only_its_part_of_a_ligature() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(mode)?;
        let whole = layout.selection_rects(0..TEXT.len());
        let first = layout.selection_rects(0..INTERIOR);
        let second = layout.selection_rects(INTERIOR..TEXT.len());
        ensure_eq!(whole.len(), 1_usize);
        ensure_eq!(first.len(), 1_usize);
        ensure_eq!(second.len(), 1_usize);
        let inline_extent = |rect: &Rect| match mode {
            WritingMode::HorizontalTb => Ok(rect.as_26_6().2),
            WritingMode::VerticalRl => Ok(rect.as_26_6().3),
            _ => Err(FixtureError::UnsupportedMode),
        };
        let extent = inline_extent(
            whole
                .first()
                .ok_or(FixtureError::Missing("whole selection"))?,
        )?;
        for selected in [first, second] {
            let partial = inline_extent(
                selected
                    .first()
                    .ok_or(FixtureError::Missing("partial selection"))?,
            )?;
            ensure!(
                0_i32 < partial && partial < extent,
                "{mode:?}: selected {partial} of {extent}"
            );
        }
    }
    Ok(())
}

#[test]
fn three_grapheme_ligature_cells_reconstruct_the_whole_selection() -> Result<(), FixtureError> {
    const THREE: usize = 3;
    const SIZES: [f32; 2] = [32.0, 32.015_625];
    let mut witnessed_remainder = false;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for size in SIZES {
            let layout = ligature_layout("ffi", mode, size)?;
            let whole = layout.selection_rects(0..THREE);
            ensure_eq!(whole.len(), 1_usize);
            let bounds = *whole
                .first()
                .ok_or(FixtureError::Missing("whole selection"))?;
            let whole_extent = extent(bounds, mode)?;
            let mut cursor = inline(bounds, mode)?;
            let mut parts = Vec::new();
            for offset in 0_usize..THREE {
                let end = offset
                    .checked_add(1_usize)
                    .ok_or(FixtureError::Overflow("selection offset"))?;
                let selection = layout.selection_rects(offset..end);
                ensure_eq!(selection.len(), 1_usize);
                let selected = *selection
                    .first()
                    .ok_or(FixtureError::Missing("selected grapheme"))?;
                ensure_eq!(
                    inline(selected, mode)?,
                    cursor,
                    "{mode:?}: no gap or overlap"
                );
                let partial = extent(selected, mode)?;
                ensure!(partial > 0_i32, "{mode:?}: nonempty grapheme cell");
                parts.push(partial);
                cursor = cursor
                    .checked_add(partial)
                    .ok_or(FixtureError::Overflow("selection edge"))?;
            }
            let total = parts
                .iter()
                .try_fold(0_i32, |sum, part| sum.checked_add(*part))
                .ok_or(FixtureError::Overflow("selection total"))?;
            ensure_eq!(
                total,
                whole_extent,
                "{mode:?}: partition preserves every subpixel"
            );
            let smallest = parts
                .iter()
                .min()
                .ok_or(FixtureError::Missing("smallest cell"))?;
            let largest = parts
                .iter()
                .max()
                .ok_or(FixtureError::Missing("largest cell"))?;
            ensure!(
                largest.abs_diff(*smallest) <= 1_u32,
                "{mode:?}: balanced integer partition"
            );
            witnessed_remainder |= largest != smallest;
        }
    }
    ensure!(
        witnessed_remainder,
        "fixture must exercise an indivisible subpixel remainder"
    );
    Ok(())
}

#[test]
fn visual_motion_visits_every_position_of_a_three_grapheme_ligature() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = ligature_layout("ffi", mode, FONT_SIZE)?;
        let mut offset = 0_usize;
        let mut affinity = Affinity::Upstream;
        for expected in [1_usize, 2_usize, 3_usize] {
            let next = layout
                .next_visual_caret(offset, affinity)
                .ok_or(FixtureError::Missing("next caret"))?;
            ensure_eq!(next.byte_offset(), expected, "{mode:?}: forward motion");
            offset = next.byte_offset();
            affinity = next.affinity();
        }
        ensure_eq!(layout.next_visual_caret(offset, affinity), None);
        for expected in [2_usize, 1_usize, 0_usize] {
            let previous = layout
                .prev_visual_caret(offset, affinity)
                .ok_or(FixtureError::Missing("previous caret"))?;
            ensure_eq!(
                previous.byte_offset(),
                expected,
                "{mode:?}: backward motion"
            );
            offset = previous.byte_offset();
            affinity = previous.affinity();
        }
        ensure_eq!(layout.prev_visual_caret(offset, affinity), None);
    }
    Ok(())
}

#[test]
fn combining_marks_and_emoji_sequences_have_no_interior_visual_stop() -> Result<(), FixtureError> {
    for (text, font) in [
        ("\u{0644}\u{0651}", rwml_fonts::noto_sans_arabic_subset()),
        ("\u{1f1ea}\u{1f1e8}", font_test_data::NOTO_COLOR_EMOJI_FLAGS),
    ] {
        for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
            let mut fonts = FontLibrary::new();
            fonts.register_font(Arc::<[u8]>::from(font))?;
            let layout = jlreq::layout(
                text,
                &fonts,
                LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
            )?;
            ensure!(
                layout.glyphs().all(|glyph| glyph.glyph_id() != 0_u32),
                "fixture must have real glyphs"
            );
            ensure_eq!(layout.next_grapheme_boundary(0), Some(text.len()));
            for affinity in [Affinity::Upstream, Affinity::Downstream] {
                for offset in [0_usize, text.len()] {
                    for stop in [
                        layout.next_visual_caret(offset, affinity),
                        layout.prev_visual_caret(offset, affinity),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        ensure!(
                            stop.byte_offset() == 0_usize || stop.byte_offset() == text.len(),
                            "{mode:?}: {:?} split at {}",
                            text,
                            stop.byte_offset()
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
