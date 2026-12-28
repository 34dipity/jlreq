// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    DocumentBuilder, Error, FixtureError, ensure, ensure_eq, expected_layout_error, fixture_fonts,
    layout_options,
};

#[test]
fn paragraph_styles_override_widow() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let widow_text = "ABCABCA";
    let tight = layout_options(48.0, 16.0)?;
    let allow = jlreq::layout(widow_text, &fonts, tight.clone())?;
    let kept = jlreq::layout(
        widow_text,
        &fonts,
        tight.clone().with_widow(jlreq::Widow::MinimumClusters(3)),
    )?;
    let last_line_clusters = |layout: &jlreq::TextLayout| {
        layout
            .lines()
            .last()
            .map(|line| line.range().len())
            .unwrap_or_default()
    };
    ensure!(last_line_clusters(&kept) >= 3);
    ensure!(last_line_clusters(&allow) < 3 || allow != kept);
    let mut styled_widow = DocumentBuilder::new(widow_text);
    styled_widow.paragraph_style(
        0..widow_text.len(),
        jlreq::ParagraphStyle::new().with_widow(jlreq::Widow::MinimumClusters(3)),
    )?;
    let styled_widow = jlreq::layout_document(&styled_widow.build()?, &fonts, tight)?;
    ensure_eq!(styled_widow.lines().len(), kept.lines().len());
    ensure!(last_line_clusters(&styled_widow) >= 3);

    Ok(())
}

#[test]
fn paragraph_styles_override_tab_stops() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let base = layout_options(240.0, 16.0)?;
    let tab_text = "A\tB";
    let stop = jlreq::TabStop::try_new(32.0, jlreq::TabAlignment::Start)?;
    let tabbed = jlreq::layout(tab_text, &fonts, base.with_tab_stops([stop]))?;
    let after_tab = tabbed
        .glyphs()
        .find(|glyph| glyph.source_range().start == 2)
        .ok_or("glyph after tab")?;
    ensure_eq!(after_tab.origin().x_26_6(), 32 * 64);
    ensure_eq!(stop.position().to_bits(), 32.0_f32.to_bits());
    ensure_eq!(stop.alignment(), jlreq::TabAlignment::Start);

    Ok(())
}

#[test]
fn paragraph_styles_reject_overlaps_and_splits() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let base = layout_options(240.0, 16.0)?;
    let text = "ABC ABC\nABC ABC";
    let mut overlapping = DocumentBuilder::new(text);
    overlapping.paragraph_style(0..7, jlreq::ParagraphStyle::new())?;
    ensure_eq!(
        expected_layout_error(
            overlapping
                .paragraph_style(3..15, jlreq::ParagraphStyle::new())
                .map(|_| ())
        )?
        .code(),
        "document.overlapping-paragraph-styles"
    );
    ensure_eq!(
        expected_layout_error(
            DocumentBuilder::new(text)
                .paragraph_style(7..7, jlreq::ParagraphStyle::new())
                .map(|_| ())
        )?
        .code(),
        "document.invalid-paragraph-style-range"
    );
    let mut splitting = DocumentBuilder::new(text);
    splitting.paragraph_style(0..10, jlreq::ParagraphStyle::new())?;
    let error = expected_layout_error(jlreq::layout_document(&splitting.build()?, &fonts, base))?;
    ensure_eq!(error.code(), "document.paragraph-style-splits-paragraph");
    ensure_eq!(error.range(), Some(0..10));

    Ok(())
}
