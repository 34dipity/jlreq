// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    DocumentBuilder, FixtureError, FontSize, LayoutOptions, WritingMode, check_printed_pair,
    ensure, ensure_eq, fonts, layout_options, page_format,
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
