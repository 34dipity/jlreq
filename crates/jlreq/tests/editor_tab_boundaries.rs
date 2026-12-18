// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tab advances remain addressable by editing operations.

use std::sync::Arc;

mod bidi_support;
mod condition_support;
mod equality_support;

use bidi_support::{FixtureError, ensure, ensure_eq};
use jlreq::{
    Affinity, BaseDirection, DocumentBuilder, FontLibrary, LayoutOptions, Rect, RegionPlan,
    TabAlignment, TabStop, TextLayout, WritingMode,
};

const LINE_EXTENT: f32 = 256.0;
const FONT_SIZE: f32 = 16.0;
const FIRST_STOP: f32 = 32.0;
const SECOND_STOP: f32 = 64.0;
const FIRST_STOP_UNITS: i32 = 2048;
const SECOND_STOP_UNITS: i32 = 4096;
const BETWEEN_TABS: usize = 1;
const AFTER_TABS: usize = 2;

fn layout(text: &str, mode: WritingMode) -> Result<TextLayout, FixtureError> {
    layout_directed(text, mode, BaseDirection::Auto)
}

fn layout_directed(
    text: &str,
    mode: WritingMode,
    direction: BaseDirection,
) -> Result<TextLayout, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    fonts.register_font(Arc::<[u8]>::from(rwml_fonts::noto_sans_arabic_subset()))?;
    Ok(jlreq::layout(
        text,
        &fonts,
        LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
            .with_writing_mode(mode)
            .with_base_direction(direction)
            .with_tab_stops([
                TabStop::try_new(FIRST_STOP, TabAlignment::Start)?,
                TabStop::try_new(SECOND_STOP, TabAlignment::Start)?,
            ]),
    )?)
}

const fn inline(rect: Rect, mode: WritingMode) -> Result<(i32, i32), FixtureError> {
    let (x, y, width, height) = rect.as_26_6();
    match mode {
        WritingMode::HorizontalTb => Ok((x, width)),
        WritingMode::VerticalRl => Ok((y, height)),
        _ => Err(FixtureError::UnsupportedMode),
    }
}

#[test]
fn styled_text_preserves_each_tab_stop_and_selection_edge() -> Result<(), FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut builder = DocumentBuilder::new("日\t\t本\t文");
    builder.span(0..3, jlreq::SpanStyle::plain().with_font_size(8.0)?)?;
    builder.span(5..8, jlreq::SpanStyle::plain().with_font_size(24.0)?)?;
    let document = builder.build()?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
            .with_writing_mode(mode)
            .with_tab_width(2)?;
        let layout = jlreq::layout_document(&document, &fonts, options)?;
        for (range, start, advance) in [
            (0..3, 0, 512),
            (3..4, 512, 1536),
            (4..5, 2048, 2048),
            (5..8, 4096, 1536),
            (8..9, 5632, 512),
            (9..12, 6144, 1024),
        ] {
            let selected = layout.selection_rects(range.clone());
            let [rect] = selected.as_slice() else {
                return Err(FixtureError::Missing("styled selection"));
            };
            ensure_eq!(inline(*rect, mode)?, (start, advance), "{mode:?} {range:?}");
            let end = start
                .checked_add(advance)
                .ok_or(FixtureError::Overflow("styled tab edge"))?;
            for (offset, affinity, edge) in [
                (range.start, Affinity::Upstream, start),
                (range.end, Affinity::Downstream, end),
            ] {
                let caret = layout
                    .caret_rect(offset, affinity)
                    .ok_or(FixtureError::Missing("styled caret"))?;
                ensure_eq!(inline(caret, mode)?.0, edge, "{mode:?} {range:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn selecting_each_tab_paints_its_composed_advance() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout("\t\tB", mode)?;
        for (range, expected) in [
            (0_usize..BETWEEN_TABS, 0_i32..FIRST_STOP_UNITS),
            (
                BETWEEN_TABS..AFTER_TABS,
                FIRST_STOP_UNITS..SECOND_STOP_UNITS,
            ),
        ] {
            let rectangles = layout.selection_rects(range.clone());
            ensure_eq!(rectangles.len(), 1_usize, "{mode:?}: tab {range:?}");
            let bounds = *rectangles
                .first()
                .ok_or(FixtureError::Missing("tab selection"))?;
            let (start, extent) = inline(bounds, mode)?;
            let end = start
                .checked_add(extent)
                .ok_or(FixtureError::Overflow("tab selection edge"))?;
            ensure_eq!(start..end, expected, "{mode:?}: tab {range:?}");
        }
    }
    Ok(())
}

#[test]
fn consecutive_tabs_keep_their_distinct_caret_positions() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout("\t\tB", mode)?;
        for affinity in [Affinity::Upstream, Affinity::Downstream] {
            let caret = layout
                .caret_rect(BETWEEN_TABS, affinity)
                .ok_or(FixtureError::Missing("between-tab caret"))?;
            ensure_eq!(
                inline(caret, mode)?.0,
                FIRST_STOP_UNITS,
                "{mode:?}: {affinity:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn tab_only_line_end_caret_reaches_the_composed_line_end() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout("\t\t", mode)?;
        let line = layout
            .lines()
            .first()
            .ok_or(FixtureError::Missing("tab-only line"))?;
        ensure_eq!(line.inline_extent_fixed().units(), SECOND_STOP_UNITS);
        for affinity in [Affinity::Upstream, Affinity::Downstream] {
            let caret = layout
                .caret_rect(AFTER_TABS, affinity)
                .ok_or(FixtureError::Missing("tab-only line-end caret"))?;
            ensure_eq!(
                inline(caret, mode)?.0,
                SECOND_STOP_UNITS,
                "{mode:?}: {affinity:?}: tab-only line end"
            );
        }
    }
    Ok(())
}

#[test]
fn hit_testing_inside_a_tab_selects_a_tab_boundary() -> Result<(), FixtureError> {
    const INSIDE_SECOND_TAB: f32 = 40.0;
    const BLOCK_MIDPOINT: f32 = 8.0;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout("\t\tB", mode)?;
        let hit = match mode {
            WritingMode::HorizontalTb => layout.hit_test_xy(INSIDE_SECOND_TAB, BLOCK_MIDPOINT)?,
            WritingMode::VerticalRl => layout.hit_test_xy(-BLOCK_MIDPOINT, INSIDE_SECOND_TAB)?,
            _ => return Err(FixtureError::UnsupportedMode),
        };
        ensure!(
            hit.is_inside(),
            "{mode:?}: a composed tab occupies its cell"
        );
        ensure_eq!(
            hit.byte_offset(),
            BETWEEN_TABS,
            "{mode:?}: second tab leading half"
        );
    }
    Ok(())
}

#[test]
fn visual_motion_visits_consecutive_and_terminal_tabs() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for text in ["\t\t", "A\t\t"] {
            let layout = layout(text, mode)?;
            let mut offset = 0_usize;
            let mut affinity = Affinity::Upstream;
            for expected in 1_usize..=text.len() {
                let next = layout
                    .next_visual_caret(offset, affinity)
                    .ok_or(FixtureError::Missing("next tab caret"))?;
                ensure_eq!(next.byte_offset(), expected, "{mode:?}: {text:?}: forward");
                offset = next.byte_offset();
                affinity = next.affinity();
            }
            ensure_eq!(layout.next_visual_caret(offset, affinity), None);
            for expected in (0_usize..text.len()).rev() {
                let previous = layout
                    .prev_visual_caret(offset, affinity)
                    .ok_or(FixtureError::Missing("previous tab caret"))?;
                ensure_eq!(
                    previous.byte_offset(),
                    expected,
                    "{mode:?}: {text:?}: backward"
                );
                offset = previous.byte_offset();
                affinity = previous.affinity();
            }
            ensure_eq!(layout.prev_visual_caret(offset, affinity), None);
        }
    }
    Ok(())
}

#[test]
fn a_tab_between_rtl_runs_keeps_rtl_source_edges() -> Result<(), FixtureError> {
    const TEXT: &str = "\u{0628}\t\u{0628}";
    const QUARTER: f32 = 0.25;
    const MIDPOINT: f32 = 0.5;
    let start = '\u{0628}'.len_utf8();
    let end = start
        .checked_add('\t'.len_utf8())
        .ok_or(FixtureError::Overflow("RTL tab range"))?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout_directed(TEXT, mode, BaseDirection::RightToLeft)?;
        ensure!(
            layout.glyphs().all(|glyph| glyph.glyph_id() != 0_u32),
            "RTL fixture uses real glyphs"
        );
        let selected = layout.selection_rects(start..end);
        ensure_eq!(selected.len(), 1_usize, "{mode:?}: RTL tab selection");
        let bounds = *selected
            .first()
            .ok_or(FixtureError::Missing("RTL tab selection"))?;
        let (lead, extent) = inline(bounds, mode)?;
        ensure!(extent > 0_i32, "{mode:?}: RTL tab occupies space");
        let trail = lead
            .checked_add(extent)
            .ok_or(FixtureError::Overflow("RTL tab edge"))?;
        for (offset, affinity, expected) in [
            (start, Affinity::Upstream, trail),
            (end, Affinity::Downstream, lead),
        ] {
            let caret = layout
                .caret_rect(offset, affinity)
                .ok_or(FixtureError::Missing("RTL tab caret"))?;
            ensure_eq!(
                inline(caret, mode)?.0,
                expected,
                "{mode:?}: RTL tab source edge"
            );
        }
        let (x, y) = match mode {
            WritingMode::HorizontalTb => (
                QUARTER.mul_add(bounds.width(), bounds.x()),
                MIDPOINT.mul_add(bounds.height(), bounds.y()),
            ),
            WritingMode::VerticalRl => (
                MIDPOINT.mul_add(bounds.width(), bounds.x()),
                QUARTER.mul_add(bounds.height(), bounds.y()),
            ),
            _ => return Err(FixtureError::UnsupportedMode),
        };
        let hit = layout.hit_test_xy(x, y)?;
        ensure!(hit.is_inside(), "{mode:?}: inside RTL tab");
        ensure_eq!(
            hit.byte_offset(),
            end,
            "{mode:?}: RTL physical leading half"
        );
    }
    Ok(())
}

#[test]
fn tab_cells_keep_their_paragraph_block_position_and_flow() -> Result<(), FixtureError> {
    const TEXT: &str = "\t\t\r\n\t\t";
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(TEXT, mode)?;
        ensure_eq!(layout.lines().len(), 2_usize);
        ensure_eq!(
            layout.glyphs().count(),
            0_usize,
            "tabs must not invent render glyphs"
        );
        for line in layout.lines() {
            let selected = layout.selection_rects(line.range());
            ensure_eq!(selected.len(), 1_usize, "{mode:?}: tab-only paragraph");
            ensure_eq!(selected.first().copied(), Some(line.bounds()));
        }
        let plan = RegionPlan::try_new(FIRST_STOP)?.build()?;
        let flow = layout.flow(&plan)?;
        ensure_eq!(flow.placed(), 0_usize..layout.lines().len());
        ensure_eq!(
            layout.bounds(),
            layout
                .lines()
                .iter()
                .map(jlreq::TextLine::bounds)
                .reduce(Rect::union)
        );
    }
    Ok(())
}

#[test]
fn a_tab_inside_jidori_uses_its_member_advance() -> Result<(), FixtureError> {
    const TEXT: &str = "A\tB";
    const CELLS: u16 = 6;
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut document = DocumentBuilder::new(TEXT);
    document.jidori(0..TEXT.len(), CELLS)?;
    let document = document.build()?;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = jlreq::layout_document(
            &document,
            &fonts,
            LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
        )?;
        let selected = layout.selection_rects(BETWEEN_TABS..AFTER_TABS);
        ensure_eq!(selected.len(), 1_usize, "{mode:?}: jidori tab selection");
        let bounds = *selected
            .first()
            .ok_or(FixtureError::Missing("jidori tab cell"))?;
        let (start, extent) = inline(bounds, mode)?;
        let end = start
            .checked_add(extent)
            .ok_or(FixtureError::Overflow("jidori tab edge"))?;
        let next = layout
            .glyphs()
            .find(|glyph| glyph.source_range().start == AFTER_TABS)
            .ok_or(FixtureError::Missing("glyph after jidori tab"))?;
        ensure!(extent > 0_i32, "{mode:?}: jidori tab occupies space");
        ensure!(
            end <= inline(next.cell_bounds(), mode)?.0,
            "{mode:?}: a tab cannot borrow the next member's cell"
        );
        let line = layout
            .lines()
            .first()
            .ok_or(FixtureError::Missing("jidori line"))?;
        ensure!(
            extent < line.inline_extent_fixed().units(),
            "{mode:?}: a tab cannot borrow the whole construct's advance"
        );
    }
    Ok(())
}
