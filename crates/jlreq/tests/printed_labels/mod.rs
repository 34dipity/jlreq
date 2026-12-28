// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    DocumentBuilder, Exact, FixtureError, FontSize, LayoutOptions, WritingMode, ensure, ensure_eq,
    fonts, layout_options, page_format,
};

#[test]
fn printed_labels_keep_separate_text_ranges_and_use_document_fonts() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let text = "日\n本\n語\nの\n本";
    let format = page_format(16.0, 4, 2, 1)?
        .with_line_gap(4.0)?
        .with_column_gap(0.0)?;
    let labels =
        jlreq::PageLabels::new(FontSize::try_new(8.0)?).with_running_heads("節", Some("章"))?;
    let mut builder = DocumentBuilder::new(text);
    builder.page_labels(labels.clone());
    let doc = builder.build()?;
    ensure_eq!(doc.page_labels(), Some(&labels));
    for (mode, odd, even, top, bottom) in [
        (WritingMode::HorizontalTb, 3584, 0, -2048, 3840),
        (WritingMode::VerticalRl, 1024, 768, -1536, 5120),
    ] {
        let options = LayoutOptions::for_pages(format).with_writing_mode(mode);
        let plain = jlreq::layout(text, &fonts, options.clone())?;
        let layout = jlreq::layout_document(&doc, &fonts, options)?;
        ensure_eq!(layout.lines(), plain.lines());
        ensure_eq!(layout.pages().len(), 3);
        for (page, (head, number, x)) in
            layout
                .pages()
                .iter()
                .zip([("節", "1", odd), ("章", "2", even), ("節", "3", odd)])
        {
            check_printed_pair(page, (head, number), (x, top, bottom))?;
        }
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{report}");
    }
    let continuous = layout_options(64.0, 16.0)?;
    ensure!(
        matches!(jlreq::layout_document(&doc,&fonts,continuous),Err(e) if e.code()=="document.requires-pages")
    );
    Ok(())
}

fn check_printed_pair(
    page: &jlreq::Page,
    (head, number): (&str, &str),
    (x, top, bottom): (i32, i32, i32),
) -> Result<(), FixtureError> {
    let title = page
        .running_head()
        .ok_or_else(|| FixtureError::Mismatch("running head".into()))?;
    let folio = page
        .page_number()
        .ok_or_else(|| FixtureError::Mismatch("page number".into()))?;
    ensure_eq!(title.text(), head);
    ensure_eq!(title.line().writing_mode(), WritingMode::HorizontalTb);
    ensure_eq!(title.line().bounds().exact(), (x, top, 512, 512));
    ensure_eq!(title.line().range(), 0..3);
    ensure_eq!(title.line().glyphs().len(), 1);
    ensure_eq!(folio.text(), number);
    ensure_eq!(folio.line().range(), 0..1);
    ensure_eq!(folio.line().bounds().y_26_6(), bottom);
    ensure_eq!(folio.line().glyphs().len(), 1);
    Ok(())
}

#[test]
fn printed_labels_reject_zero_and_repeated_page_exceptions() -> Result<(), FixtureError> {
    let labels = jlreq::PageLabels::new(FontSize::try_new(8.0)?);
    for pages in [&[0_usize][..], &[2, 1, 2][..]] {
        for result in [
            labels.clone().omit_running_heads_on(pages),
            labels.clone().omit_page_numbers_on(pages),
            labels.clone().with_bottom_center_numbers_on(pages),
        ] {
            ensure!(matches!(result,Err(e) if e.code()=="document.invalid-page-labels"));
        }
    }
    Ok(())
}
