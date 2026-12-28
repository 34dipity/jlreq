// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    DocumentBuilder, Exact, FixtureError, FontSize, LayoutOptions, WritingMode, ensure, ensure_eq,
    fonts, layout_options, page_format,
};

fn check_moved_number(
    moved: &jlreq::PageLabel,
    fourth: &jlreq::Page,
    fifth: &jlreq::Page,
) -> Result<(), FixtureError> {
    let (left, top, width, _) = moved.line().bounds().exact();
    let total = left
        .checked_mul(2)
        .and_then(|twice| twice.checked_add(width));
    ensure!(matches!(total, Some(4095 | 4096)));
    ensure_eq!(top, 2560);
    ensure!(fourth.running_head().is_none() && fourth.page_number().is_none());
    ensure_eq!(fifth.page_number().map(jlreq::PageLabel::text), Some("5"));
    ensure_eq!(fifth.running_head().map(jlreq::PageLabel::text), Some("節"));
    Ok(())
}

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

#[test]
fn printed_labels_replay_the_overlap_rule_for_plates() -> Result<(), FixtureError> {
    use jlreq::{Anchor, Illustration, PageLabels};
    let fonts = fonts()?;
    let mut book = DocumentBuilder::new("本");
    let plate = Illustration::try_new(64.0, 48.0)?.relative();
    book.paragraph("body", 0..3)?
        .illustration("plate", Anchor::new("body", 0), plate)?
        .page_labels(PageLabels::new(FontSize::try_new(8.0)?).allow_adjacent_numbers());
    let doc = book.build()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 4, 1)?);
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    let [leaf] = layout.pages() else {
        return Err(FixtureError::Mismatch("plate at the foot".into()));
    };
    ensure_eq!(leaf.page_number().map(jlreq::PageLabel::text), Some("1"));
    let saved = jlreq::replay::write(&doc, &options, &fonts);
    ensure!(saved.contains("number-clearance=overlap"));
    let restored = jlreq::replay::read(&saved)?;
    ensure_eq!(restored.document(), &doc);
    ensure_eq!(restored.replay(&fonts)?, layout);
    ensure!(
        jlreq::replay::read(&saved.replace("number-clearance=overlap", "number-clearance=inside"))
            .is_err()
    );
    Ok(())
}

#[test]
fn printed_labels_hide_folios_on_full_page_plates_in_either_direction() -> Result<(), FixtureError>
{
    use jlreq::{Anchor, Illustration, PageLabels};
    let fonts = fonts()?;
    let plate = Illustration::try_new(64.0, 64.0)?.with_weight(4, 1)?;
    let mut book = DocumentBuilder::new("本");
    book.paragraph("body", 0..3)?
        .illustration("plate", Anchor::new("body", 0), plate)?
        .page_labels(PageLabels::new(FontSize::try_new(8.0)?));
    let doc = book.build()?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(page_format(16.0, 4, 4, 1)?).with_writing_mode(mode);
        let layout = jlreq::layout_document(&doc, &fonts, options)?;
        let [body, plate_page] = layout.pages() else {
            return Err(FixtureError::Mismatch("one body and one plate".into()));
        };
        ensure_eq!(body.page_number().map(jlreq::PageLabel::text), Some("1"));
        ensure_eq!(plate_page.page_number(), None);
        ensure_eq!(plate_page.number(), 2);
        ensure!(jlreq::verify::inspect(&layout).is_sound());
    }
    Ok(())
}

#[test]
fn printed_labels_hide_folios_beside_each_table_fragment() -> Result<(), FixtureError> {
    use jlreq::{Anchor, LabelPosition::BottomOuter, PageLabels, Table};
    let fonts = fonts()?;
    let labels = PageLabels::new(FontSize::try_new(8.0)?)
        .with_running_heads("節", Some("章"))?
        .with_positions(BottomOuter, BottomOuter);
    let table = Table::try_new(64.0, &[48.0, 64.0, 63.0])?.with_gap(0.0)?;
    let mut book = DocumentBuilder::new("本");
    book.paragraph("body", 0..3)?
        .table("figures", Anchor::new("body", 0), table)?
        .page_labels(labels);
    let doc = book.build()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 4, 1)?);
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    let [first, second, last] = layout.pages() else {
        return Err(FixtureError::Mismatch("three table pages".into()));
    };
    for (page, x) in [(first, 3584), (second, 0)] {
        let head = page
            .running_head()
            .ok_or_else(|| FixtureError::Mismatch("missing head".into()))?;
        ensure_eq!(page.page_number(), None);
        ensure_eq!(head.line().bounds().x_26_6(), x);
    }
    ensure_eq!(last.page_number().map(jlreq::PageLabel::text), Some("3"));
    ensure!(jlreq::verify::inspect(&layout).is_sound());
    let replay = jlreq::replay::read(&jlreq::replay::write(&doc, &options, &fonts))?;
    ensure_eq!(replay.replay(&fonts)?, layout);
    Ok(())
}

#[test]
fn printed_labels_replay_measured_heads_and_generated_folios() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let labels = jlreq::PageLabels::new(FontSize::try_new(8.25)?)
        .with_running_heads("日 \"本\"", Some("章"))?;
    let mut builder = DocumentBuilder::new("日\n本\n語");
    builder.page_labels(labels);
    let book = builder.build()?;
    let page = page_format(16.0, 8, 2, 1)?;
    let options = LayoutOptions::for_pages(page);
    let saved = jlreq::replay::write(&book, &options, &fonts);
    ensure!(saved.contains("labels font-size=528 odd-head="), "{saved}");
    let replay = jlreq::replay::read(&saved)?;
    ensure_eq!(replay.document(), &book);
    let layout = jlreq::layout_document(&book, &fonts, options)?;
    ensure_eq!(replay.replay(&fonts)?, layout);
    ensure_eq!(
        jlreq::replay::write(replay.document(), replay.options(), &fonts),
        saved
    );
    Ok(())
}

#[test]
fn printed_labels_place_vertical_text_along_both_fore_edges() -> Result<(), FixtureError> {
    use jlreq::LabelPosition::ForeEdge;
    let fonts = fonts()?;
    let format = page_format(16.0, 12, 2, 1)?
        .with_line_gap(4.0)?
        .with_column_gap(0.0)?;
    let mut builder = DocumentBuilder::new("日\n本\n語");
    builder.page_labels(
        jlreq::PageLabels::new(FontSize::try_new(8.0)?)
            .with_running_heads("節", Some("章"))?
            .with_positions(ForeEdge, ForeEdge),
    );
    let book = builder.build()?;
    let options = LayoutOptions::for_pages(format).with_writing_mode(WritingMode::VerticalRl);
    let layout = jlreq::layout_document(&book, &fonts, options.clone())?;
    ensure_eq!(layout.pages().len(), 2);
    for (page, x) in layout.pages().iter().zip([-768, 2560]) {
        let title = page
            .running_head()
            .ok_or_else(|| FixtureError::Mismatch("vertical head".into()))?;
        let folio = page
            .page_number()
            .ok_or_else(|| FixtureError::Mismatch("vertical folio".into()))?;
        ensure_eq!(title.line().writing_mode(), WritingMode::VerticalRl);
        ensure_eq!(title.line().bounds().exact(), (x, 4096, 512, 512));
        let glyph = title
            .line()
            .glyphs()
            .first()
            .ok_or_else(|| FixtureError::Mismatch("head character".into()))?;
        ensure_eq!(glyph.cell_bounds().exact(), (x, 4096, 512, 512));
        ensure!(layout.font(glyph.font_id()).is_some());
        let (_, y, _, h) = folio.line().bounds().exact();
        ensure_eq!(y.checked_add(h), Some(7168));
    }
    let saved = jlreq::replay::write(&book, &options, &fonts);
    ensure_eq!(jlreq::replay::read(&saved)?.replay(&fonts)?, layout);
    Ok(())
}

#[test]
fn printed_labels_replay_pair_spacing_clearance_and_hidden_numbers() -> Result<(), FixtureError> {
    use jlreq::LabelPosition::{BottomCenter, TopCenter, TopOuter};
    let fonts = fonts()?;
    let format = page_format(16.0, 12, 2, 1)?;
    let options = LayoutOptions::for_pages(format);
    let labels = jlreq::PageLabels::new(FontSize::try_new(8.0)?)
        .with_running_heads("節", None)?
        .with_gap(28.0)?
        .with_positions(TopOuter, TopOuter)
        .with_inset(true)
        .with_narrow_pair();
    let mut builder = DocumentBuilder::new("日");
    for number in [true, false] {
        let settings = if number {
            labels.clone()
        } else {
            labels
                .clone()
                .with_positions(TopCenter, BottomCenter)
                .with_page_numbers(false)
        };
        builder.page_labels(settings);
        let book = builder.build()?;
        let layout = jlreq::layout_document(&book, &fonts, options.clone())?;
        let page = layout
            .pages()
            .first()
            .ok_or_else(|| FixtureError::Mismatch("numbered page".into()))?;
        let title = page
            .running_head()
            .ok_or_else(|| FixtureError::Mismatch("section".into()))?;
        let (x, y, title_width, _) = title.line().bounds().exact();
        ensure_eq!(y, -2304);
        ensure_eq!(page.page_number().is_some(), number);
        if let Some(folio) = page.page_number() {
            let (left, _, width, _) = folio.line().bounds().exact();
            ensure_eq!(
                left.checked_sub(title_width).and_then(|v| v.checked_sub(x)),
                Some(768)
            );
            ensure_eq!(left.checked_add(width), Some(11264));
        } else {
            ensure_eq!(x, 5888);
        }
        let saved = jlreq::replay::write(&book, &options, &fonts);
        let bundle = jlreq::replay::read(&saved)?;
        ensure_eq!(bundle.document(), &book);
        ensure_eq!(bundle.replay(&fonts)?, layout);
    }
    Ok(())
}

#[test]
fn printed_labels_reject_ambiguous_or_incomplete_replay_records() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let book = DocumentBuilder::new("本").build()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 2, 1)?);
    let saved = jlreq::replay::write(&book, &options, &fonts);
    let continuous = jlreq::replay::write(&book, &layout_options(64.0, 16.0)?, &fonts);
    let valid = "labels font-size=512\n";
    ensure!(jlreq::replay::read(&format!("{saved}{valid}")).is_ok());
    let report = jlreq::replay::read(&format!("{continuous}{valid}"))?;
    ensure!(matches!(report.replay(&fonts), Err(e) if e.code() == "document.requires-pages"));
    for bad in [
        "labels",
        "labels font-size=0",
        "labels font-size=512 even-head=\"章\"",
        "labels font-size=512 odd-head=\"\"",
        "labels font-size=512 odd-head=\"章\\n節\"",
        "labels font-size=512 font-size=512",
        "labels font-size=512\nlabels font-size=512",
        "labels font-size=512 extra=1",
    ] {
        ensure!(
            jlreq::replay::read(&format!("{saved}{bad}\n")).is_err(),
            "{bad}"
        );
    }
    Ok(())
}

#[test]
fn printed_labels_skip_blanks_and_reject_extra_lines() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let labels = jlreq::PageLabels::new(FontSize::try_new(8.0)?).with_running_heads("節", None)?;
    let mut book = DocumentBuilder::new("日\n本\n語");
    book.page_labels(labels);
    book.heading(
        "title",
        0..3,
        jlreq::BlockHeading::new(1)
            .map_err(jlreq::LayoutError::from)?
            .with_start(jlreq::HeadingStart::Verso),
    )?;
    let format = page_format(16.0, 4, 2, 1)?
        .with_line_gap(4.0)?
        .with_column_gap(0.0)?;
    let settings = LayoutOptions::for_pages(format);
    let layout = jlreq::layout_document(&book.build()?, &fonts, settings.clone())?;
    let [blank, second, third] = layout.pages() else {
        return Err(FixtureError::Mismatch("blank and spread".into()));
    };
    ensure!(blank.page_number().is_none() && blank.running_head().is_none());
    ensure!(second.running_head().is_none());
    ensure_eq!(second.page_number().map(jlreq::PageLabel::text), Some("2"));
    ensure_eq!(third.running_head().map(jlreq::PageLabel::text), Some("節"));
    ensure_eq!(third.page_number().map(jlreq::PageLabel::text), Some("3"));
    let mut large = DocumentBuilder::new("本");
    large.page_labels(
        jlreq::PageLabels::new(FontSize::try_new(16.0)?).with_running_heads("日本語組版", None)?,
    );
    ensure!(
        matches!(jlreq::layout_document(&large.build()?,&fonts,settings),Err(e) if e.code()=="layout.label-does-not-fit")
    );
    Ok(())
}

#[test]
fn printed_labels_apply_page_exceptions_without_losing_the_saved_heads() -> Result<(), FixtureError>
{
    use jlreq::{LabelPosition::TopOuter, PageLabels};
    let fonts = fonts()?;
    let labels = PageLabels::new(FontSize::try_new(8.0)?)
        .with_running_heads("節", Some("章"))?
        .with_positions(TopOuter, TopOuter)
        .omit_running_heads_on(&[4, 1])?
        .omit_page_numbers_on(&[2, 4])?
        .with_bottom_center_numbers_on(&[3, 4])?;
    ensure_eq!(labels.running_head(1), None);
    ensure_eq!(labels.running_head(3), Some("節"));
    let mut book = DocumentBuilder::new("一\n二\n三\n四\n五");
    book.page_labels(labels);
    let doc = book.build()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 1, 1)?);
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    let [first, second, third, fourth, fifth] = layout.pages() else {
        return Err(FixtureError::Mismatch("five leaves".into()));
    };
    ensure!(first.running_head().is_none());
    ensure_eq!(first.page_number().map(jlreq::PageLabel::text), Some("1"));
    ensure!(second.page_number().is_none());
    ensure_eq!(
        second.running_head().map(jlreq::PageLabel::text),
        Some("章")
    );
    let moved = third
        .page_number()
        .ok_or_else(|| FixtureError::Mismatch("moved number".into()))?;
    ensure_eq!(moved.text(), "3");
    check_moved_number(moved, fourth, fifth)?;
    let saved = jlreq::replay::write(&doc, &options, &fonts);
    ensure!(saved.contains("omit-heads-on=1,4"));
    ensure!(saved.contains("omit-numbers-on=2,4"));
    ensure!(saved.contains("bottom-center-numbers-on=3,4"));
    let replay = jlreq::replay::read(&saved)?;
    ensure_eq!(replay.document(), &doc);
    ensure_eq!(replay.replay(&fonts)?, layout);
    ensure!(jlreq::verify::inspect(&layout).is_sound());
    for bad in ["0", "4,4", "1,-2", "1,,2"] {
        ensure!(
            jlreq::replay::read(
                &saved.replace("omit-heads-on=1,4", &format!("omit-heads-on={bad}"))
            )
            .is_err()
        );
    }
    Ok(())
}
