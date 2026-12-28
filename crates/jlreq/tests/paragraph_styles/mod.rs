// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    Alignment, DocumentBuilder, Error, FixtureError, LineExtent, Range, ensure, ensure_eq,
    ensure_ne, expected_layout_error, fixture_fonts, layout_options,
};

fn lines_in(layout: &jlreq::TextLayout, range: &Range<usize>) -> usize {
    layout
        .lines()
        .iter()
        .filter(|line| line.range().start >= range.start && line.range().end <= range.end)
        .count()
}

fn first_glyph_x(layout: &jlreq::TextLayout, offset: usize) -> Option<i32> {
    layout
        .glyphs()
        .find(|glyph| glyph.source_range().start == offset)
        .map(|glyph| glyph.origin().x_26_6())
}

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

#[test]
fn paragraph_style_accessors_preserve_authored_values() -> Result<(), Box<dyn Error>> {
    let base = layout_options(240.0, 16.0)?;
    let text = "ABC ABC\nABC ABC";
    let first_paragraph = 0..7;
    let stop = jlreq::TabStop::try_new(32.0, jlreq::TabAlignment::Start)?;
    let style = jlreq::ParagraphStyle::new()
        .with_line_extent(LineExtent::try_new(120.0)?)
        .with_alignment(Alignment::End)
        .with_style(jlreq::Style::book_2020())
        .with_first_line_indent(8.0)?
        .with_widow(jlreq::Widow::MinimumClusters(2))
        .with_tab_stops([stop]);
    ensure_eq!(style.line_extent(), Some(LineExtent::try_new(120.0)?));
    ensure_eq!(style.alignment(), Some(Alignment::End));
    ensure_eq!(style.style(), Some(&jlreq::Style::book_2020()));
    ensure_eq!(style.first_line_indent(), Some(8.0));
    ensure_eq!(style.widow(), Some(jlreq::Widow::MinimumClusters(2)));
    ensure_eq!(style.tab_stops(), Some([stop].as_slice()));
    {
        let empty = jlreq::ParagraphStyle::new();
        ensure_eq!(empty.line_extent(), None);
        ensure_eq!(empty.alignment(), None);
        ensure!(empty.style().is_none());
        ensure_eq!(empty.first_line_indent(), None);
        ensure_eq!(empty.widow(), None);
        ensure!(empty.tab_stops().is_none());
    }
    let mut documented = DocumentBuilder::new(text);
    documented.paragraph_style(first_paragraph.clone(), style.clone())?;
    let document = documented.build()?;
    let styles: Vec<_> = document.paragraph_styles().collect();
    ensure_eq!(styles, [(first_paragraph, &style)]);

    let configured = base
        .with_widow(jlreq::Widow::MinimumClusters(2))
        .with_first_line_indent(4.0)?
        .with_tab_stops([stop]);
    ensure_eq!(configured.widow(), jlreq::Widow::MinimumClusters(2));
    ensure_eq!(configured.first_line_indent().to_bits(), 4.0_f32.to_bits());
    ensure_eq!(configured.tab_stops(), [stop]);
    Ok(())
}

#[test]
fn paragraph_styles_override_measure_alignment_and_indent() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let base = layout_options(240.0, 16.0)?;
    let text = "ABC ABC\nABC ABC";
    let first_paragraph = 0..7;
    let second_paragraph = 8..15;

    let mut narrow = DocumentBuilder::new(text);
    narrow.paragraph_style(
        second_paragraph.clone(),
        jlreq::ParagraphStyle::new().with_line_extent(LineExtent::try_new(40.0)?),
    )?;
    let narrow = jlreq::layout_document(&narrow.build()?, &fonts, base.clone())?;
    ensure_eq!(lines_in(&narrow, &first_paragraph), 1);
    ensure!(lines_in(&narrow, &second_paragraph) > 1);

    let plain = jlreq::layout_document(&DocumentBuilder::new(text).build()?, &fonts, base.clone())?;
    let mut indented = DocumentBuilder::new(text);
    indented.paragraph_style(
        second_paragraph.clone(),
        jlreq::ParagraphStyle::new().with_first_line_indent(16.0)?,
    )?;
    let indented = jlreq::layout_document(&indented.build()?, &fonts, base.clone())?;
    ensure_eq!(first_glyph_x(&indented, 0), first_glyph_x(&plain, 0));
    let plain_second = first_glyph_x(&plain, 8).ok_or("second paragraph glyph")?;
    let indented_second = first_glyph_x(&indented, 8).ok_or("second paragraph glyph")?;
    ensure_eq!(indented_second, plain_second + 16 * 64);

    let global_indent = jlreq::layout_document(
        &DocumentBuilder::new(text).build()?,
        &fonts,
        base.clone().with_first_line_indent(16.0)?,
    )?;
    ensure_eq!(
        first_glyph_x(&global_indent, 0),
        first_glyph_x(&plain, 0).map(|x| x + 16 * 64)
    );

    let mut centered = DocumentBuilder::new(text);
    centered.paragraph_style(
        second_paragraph,
        jlreq::ParagraphStyle::new()
            .with_alignment(Alignment::Center)
            .with_style(jlreq::Style::book_2020()),
    )?;
    let centered = jlreq::layout_document(&centered.build()?, &fonts, base)?;
    ensure_eq!(first_glyph_x(&centered, 0), first_glyph_x(&plain, 0));
    ensure_ne!(centered, plain);

    Ok(())
}
