// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Caller-selected page breaks between and inside source lines.

use std::ops::Range;
use std::sync::Arc;

use jlreq::{FontLibrary, LayoutOptions, RegionPlan, TextLayout, WritingMode};

mod boundary_support;

use boundary_support::FixtureError;

const TEXT: &str = "あ\nい\nう";
const FONT_SIZE: f32 = 16.0;
const LINE_EXTENT: f32 = 256.0;
const REGION_EXTENT: f32 = 256.0;
const LINE_COUNT: usize = 3;
const SECOND_START: usize = "あ\n".len();
const THIRD_START: usize = "あ\nい\n".len();

fn layout(mode: WritingMode) -> Result<TextLayout, FixtureError> {
    let layout = layout_text(TEXT, mode)?;
    if layout.lines().len() != LINE_COUNT {
        return Err(FixtureError::Mismatch(
            "fixture must contain three lines".into(),
        ));
    }
    Ok(layout)
}

fn layout_text(text: &str, mode: WritingMode) -> Result<TextLayout, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let layout = jlreq::layout(
        text,
        &fonts,
        LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(mode),
    )?;
    Ok(layout)
}

fn expect_regions(
    layout: &TextLayout,
    offsets: &[usize],
    expected: &[Range<usize>],
) -> Result<(), FixtureError> {
    let plan = RegionPlan::try_new(REGION_EXTENT)?.build()?;
    let actual: Vec<_> = layout
        .flow_breaking_before(&plan, offsets)?
        .regions()
        .iter()
        .map(jlreq::Region::lines)
        .collect();
    if actual != expected {
        return Err(FixtureError::Mismatch(format!(
            "{:?} offsets {offsets:?}: observed {actual:?}, expected {expected:?}",
            layout.writing_mode(),
        )));
    }
    Ok(())
}

#[test]
fn source_offsets_select_the_first_following_line() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(mode)?;
        for offset in 0_usize..=TEXT.len() {
            let expected = if offset == 0_usize || offset > THIRD_START {
                std::iter::once(0_usize..LINE_COUNT).collect()
            } else if offset <= SECOND_START {
                vec![0_usize..1_usize, 1_usize..LINE_COUNT]
            } else {
                vec![0_usize..2_usize, 2_usize..LINE_COUNT]
            };
            expect_regions(&layout, &[offset], &expected)?;
        }
    }
    Ok(())
}

#[test]
fn repeated_unsorted_offsets_create_each_region_boundary_once() -> Result<(), FixtureError> {
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(mode)?;
        expect_regions(
            &layout,
            &[THIRD_START, 1_usize, THIRD_START, SECOND_START, usize::MAX],
            &[0_usize..1_usize, 1_usize..2_usize, 2_usize..LINE_COUNT],
        )?;
    }
    Ok(())
}

#[test]
fn crlf_and_blank_paragraphs_keep_source_offset_breaks() -> Result<(), FixtureError> {
    const SOURCE: &str = "\r\n\r\nあ\r\n";
    const FOUR_LINES: usize = 4;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout_text(SOURCE, mode)?;
        for (offset, expected) in [
            (0_usize, std::iter::once(0_usize..FOUR_LINES).collect()),
            (1_usize, vec![0_usize..1_usize, 1_usize..FOUR_LINES]),
            (3_usize, vec![0_usize..2_usize, 2_usize..FOUR_LINES]),
            (SOURCE.len(), vec![0_usize..3_usize, 3_usize..FOUR_LINES]),
            (usize::MAX, std::iter::once(0_usize..FOUR_LINES).collect()),
        ] {
            expect_regions(&layout, &[offset], &expected)?;
        }
    }
    Ok(())
}

#[test]
fn a_region_cap_reports_the_unplaced_line_after_source_offset_breaks() -> Result<(), FixtureError> {
    const TWO_REGIONS: usize = 2;
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = layout(mode)?;
        let plan = RegionPlan::try_new(REGION_EXTENT)?
            .count(TWO_REGIONS)
            .build()?;
        let flowed = layout.flow_breaking_before(&plan, &[1_usize, THIRD_START])?;
        let actual: Vec<_> = flowed.regions().iter().map(jlreq::Region::lines).collect();
        if actual != [0_usize..1_usize, 1_usize..TWO_REGIONS]
            || flowed.placed() != (0_usize..TWO_REGIONS)
        {
            return Err(FixtureError::Mismatch(format!(
                "{mode:?}: incorrect capped flow {flowed:?}"
            )));
        }
        let diagnostics: Vec<_> = flowed
            .diagnostics()
            .iter()
            .map(|diagnostic| (diagnostic.code(), diagnostic.range()))
            .collect();
        if diagnostics != [("layout.regions-exhausted", Some(THIRD_START..TEXT.len()))] {
            return Err(FixtureError::Mismatch(format!(
                "{mode:?}: incorrect unplaced range {diagnostics:?}"
            )));
        }
    }
    Ok(())
}
