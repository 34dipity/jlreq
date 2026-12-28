// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    DocumentBuilder, Error, FixtureError, ensure, ensure_eq, fixture_fonts, layout_options,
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
