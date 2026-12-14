// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pages and columns, from a finished layout.
//!
//! [ADR 0027](../../docs/adr/0027-the-layout-is-the-editor-surface.md) excluded this and said the line metadata was "deliberately sufficient for a consumer to implement column flow by re-laying per region".
//! It is sufficient for the *scan* — fill until the next line does not fit — and that is not the hard half.
//! These tests are about the half a scan cannot do.

use std::sync::Arc;

use jlreq::{DocumentBuilder, FontLibrary, FontStyle, LayoutOptions, RegionPlan};

mod boundary_support;
mod condition_support;
mod equality_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use equality_support::ensure_eq;

fn fonts() -> Result<FontLibrary, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

/// A paragraph of `lines` lines at a measure of `per_line` characters.
fn paragraph(lines: usize, per_line: usize) -> String {
    "あ".repeat(lines.saturating_mul(per_line))
}

#[test]
fn a_layout_is_cut_into_pages_that_hold_whole_lines() -> Result<(), FixtureError> {
    let fonts = fonts()?;

    let layout = jlreq::layout(
        &paragraph(12, 6),
        &fonts,
        LayoutOptions::try_new(96.0, 16.0)?,
    )?;
    ensure_eq!(layout.lines().len(), 12);

    let plan = RegionPlan::try_new(80.0)?.build()?;
    let flowed = layout.flow(&plan)?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(jlreq::Region::lines)
            .collect::<Vec<_>>(),
        [0..5, 5..10, 10..12]
    );
    for region in flowed.regions() {
        ensure!(
            region.block_extent() <= region.offered() + f32::EPSILON,
            "{} of {}",
            region.block_extent(),
            region.offered()
        );
    }
    ensure!(
        flowed.diagnostics().is_empty(),
        "unexpected diagnostics: {:?}",
        flowed.diagnostics()
    );
    ensure_eq!(flowed.placed(), 0..12);
    Ok(())
}

#[test]
fn a_widow_is_bought_at_the_page_before_it() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let layout = jlreq::layout(
        &paragraph(4, 6),
        &fonts,
        LayoutOptions::try_new(96.0, 16.0)?,
    )?;
    ensure_eq!(layout.lines().len(), 4);

    let natural = layout.flow(&RegionPlan::try_new(48.0)?.build()?)?;
    ensure_eq!(
        natural
            .regions()
            .iter()
            .map(jlreq::Region::lines)
            .collect::<Vec<_>>(),
        [0..3, 3..4]
    );

    let guarded = layout.flow(&RegionPlan::try_new(48.0)?.widow(2).build()?)?;
    ensure_eq!(
        guarded
            .regions()
            .iter()
            .map(jlreq::Region::lines)
            .collect::<Vec<_>>(),
        [0..2, 2..4],
        "one page is left short so that the last line is not alone on the next"
    );
    Ok(())
}

#[test]
fn a_paragraph_moves_whole_rather_than_leaving_its_head_behind() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let text = format!("{}\n{}", paragraph(3, 6), paragraph(3, 6));
    let layout = jlreq::layout(&text, &fonts, LayoutOptions::try_new(96.0, 16.0)?)?;
    ensure_eq!(layout.lines().len(), 6);
    let fourth = layout
        .lines()
        .get(3)
        .ok_or_else(|| FixtureError::Mismatch(String::from("missing fourth line")))?;
    ensure_eq!(fourth.paragraph_index(), 1);

    let natural = layout.flow(&RegionPlan::try_new(64.0)?.build()?)?;
    ensure_eq!(
        natural
            .regions()
            .iter()
            .map(jlreq::Region::lines)
            .collect::<Vec<_>>(),
        [0..4, 4..6]
    );

    let guarded = layout.flow(&RegionPlan::try_new(64.0)?.orphan(2).build()?)?;
    ensure_eq!(
        guarded
            .regions()
            .iter()
            .map(jlreq::Region::lines)
            .collect::<Vec<_>>(),
        [0..3, 3..6],
        "the second paragraph's first line does not stand alone at the foot of a page"
    );
    Ok(())
}

#[test]
fn a_line_gap_is_charged_between_lines_and_never_before_the_first() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let options = LayoutOptions::try_new(96.0, 16.0)?.with_line_gap(4.0)?;
    let layout = jlreq::layout(&paragraph(4, 6), &fonts, options)?;

    let flowed = layout.flow(&RegionPlan::try_new(56.0)?.line_gap(4.0)?.build()?)?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(jlreq::Region::lines)
            .collect::<Vec<_>>(),
        [0..3, 3..4]
    );
    let first = flowed
        .regions()
        .first()
        .ok_or_else(|| FixtureError::Mismatch(String::from("missing first region")))?;
    ensure!(
        (first.block_extent() - 56.0).abs() < 0.5,
        "first region must consume 56 units: {first:?}"
    );
    Ok(())
}

#[test]
fn a_caller_states_where_a_region_must_begin() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let first = paragraph(2, 6);
    let text = format!("{first}\n{}", paragraph(4, 6));
    let mut builder = DocumentBuilder::new(text);
    builder.mandatory_break(first.len())?;
    let document = builder.build()?;
    let layout = jlreq::layout_document(&document, &fonts, LayoutOptions::try_new(96.0, 16.0)?)?;
    ensure_eq!(layout.lines().len(), 6);

    let plan = RegionPlan::try_new(96.0)?.build()?;
    ensure_eq!(
        layout.flow(&plan)?.regions().len(),
        1,
        "six lines fit in one"
    );

    let flowed = layout.flow_breaking_before(&plan, &[first.len().saturating_add(1)])?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(jlreq::Region::lines)
            .collect::<Vec<_>>(),
        [0..2, 2..6]
    );
    Ok(())
}

#[test]
fn what_a_plan_cannot_do_is_reported_rather_than_dropped() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let layout = jlreq::layout(
        &paragraph(6, 6),
        &fonts,
        LayoutOptions::try_new(96.0, 16.0)?,
    )?;

    let capped = layout.flow(&RegionPlan::try_new(32.0)?.count(2).build()?)?;
    ensure_eq!(capped.regions().len(), 2);
    ensure_eq!(capped.placed(), 0..4);
    let reported = capped
        .diagnostics()
        .iter()
        .map(jlreq::Diagnostic::code)
        .collect::<Vec<_>>();
    ensure_eq!(reported, ["layout.regions-exhausted"]);
    let exhausted = capped
        .diagnostics()
        .first()
        .ok_or_else(|| FixtureError::Mismatch(String::from("missing exhausted diagnostic")))?;
    ensure!(
        exhausted.message().contains("ran out of regions"),
        "{}",
        exhausted.message()
    );

    let tight = layout.flow(&RegionPlan::try_new(8.0)?.build()?)?;
    ensure_eq!(tight.regions().len(), 6);
    ensure_eq!(tight.diagnostics().len(), 6);
    ensure!(
        tight
            .diagnostics()
            .iter()
            .all(|found| found.code() == "layout.region-overfull"),
        "unexpected tight-region diagnostic codes: {:?}",
        tight.diagnostics()
    );

    ensure!(
        tight
            .diagnostics()
            .iter()
            .all(|found| found.message().contains("taller than the block extent")),
        "{}",
        tight
            .diagnostics()
            .first()
            .ok_or_else(|| FixtureError::Mismatch(String::from("missing overfull diagnostic")))?
            .message()
    );
    Ok(())
}

#[test]
fn a_leading_region_may_differ_and_a_plan_reads_back() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let layout = jlreq::layout(
        &paragraph(6, 6),
        &fonts,
        LayoutOptions::try_new(96.0, 16.0)?,
    )?;

    let stated = RegionPlan::try_new(48.0)?
        .extents([16.0, 32.0])?
        .line_gap(4.0)?
        .orphan(2)
        .widow(3)
        .count(7)
        .build()?;
    ensure!(
        (stated.extent() - 48.0).abs() < f32::EPSILON,
        "stated extent: {}",
        stated.extent()
    );
    ensure!(
        (stated.line_gap() - 4.0).abs() < f32::EPSILON,
        "stated line gap: {}",
        stated.line_gap()
    );
    ensure_eq!(stated.orphan(), 2);
    ensure_eq!(stated.widow(), 3);
    ensure_eq!(stated.count(), Some(7));

    let plan = RegionPlan::try_new(48.0)?
        .extents([16.0, 32.0])?
        .line_gap(0.0)?
        .orphan(1)
        .widow(1)
        .build()?;
    ensure!(
        (plan.extent() - 48.0).abs() < f32::EPSILON,
        "plan extent: {}",
        plan.extent()
    );
    ensure!(
        (plan.line_gap() - 0.0).abs() < f32::EPSILON,
        "plan line gap: {}",
        plan.line_gap()
    );
    ensure_eq!(plan.orphan(), 1);
    ensure_eq!(plan.widow(), 1);
    ensure_eq!(plan.count(), None);

    let flowed = layout.flow(&plan)?;
    ensure_eq!(
        flowed
            .regions()
            .iter()
            .map(|region| (region.lines(), region.offered_fixed().units()))
            .collect::<Vec<_>>(),
        [(0..1, 1_024), (1..3, 2_048), (3..6, 3_072)]
    );
    let first = flowed
        .regions()
        .first()
        .ok_or_else(|| FixtureError::Mismatch(String::from("missing first region")))?;
    ensure_eq!(first.block_extent_fixed().units(), 1_024);
    Ok(())
}

#[test]
fn an_invalid_plan_is_refused_at_the_boundary_it_arrives_at() -> Result<(), FixtureError> {
    for result in [
        RegionPlan::try_new(f32::NAN),
        RegionPlan::try_new(0.0),
        RegionPlan::try_new(48.0)?.line_gap(-1.0),
        RegionPlan::try_new(48.0)?.extents([0.0]),
    ] {
        let Err(error) = result else {
            return Err(FixtureError::Mismatch(String::from(
                "accepted an invalid region",
            )));
        };
        ensure_eq!(
            error.code(),
            "layout.invalid-option",
            "a value the public boundary rejects is rejected there"
        );
    }
    let refused = match RegionPlan::try_new(48.0)?.count(0).build() {
        Err(error) => error,
        Ok(plan) => {
            return Err(FixtureError::Mismatch(format!(
                "a plan with no region was accepted: {plan:?}"
            )));
        },
    };
    ensure_eq!(refused.code(), "input.invalid-region-count");
    Ok(())
}
