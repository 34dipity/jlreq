// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Page coordinates, source identity, and editing through the public interface.

use std::sync::Arc;

use jlreq::{
    DocumentBuilder, FontLibrary, FontSize, FontStyle, GridCounts, LayoutOptions, PageFormat,
    Point, TextLayout, WritingMode,
};

mod boundary_support;
mod condition_support;
mod equality_support;
mod exact_support;
mod options_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use equality_support::ensure_eq;
use exact_support::Exact;
use options_support::layout_options;

fn fonts() -> Result<FontLibrary, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

/// A page whose cell holds one character of the given size.
fn page_format(
    font_size: f32,
    characters: i32,
    lines: i32,
    columns: i32,
) -> Result<PageFormat, FixtureError> {
    let cell = FontSize::try_new(font_size)?;
    let counts = GridCounts {
        characters_per_line: characters,
        lines_per_column: lines,
        columns,
    };
    Ok(PageFormat::try_new(cell, counts)?)
}

/// A note area whose cell holds one character of the given size.
fn note_area(
    edge: jlreq::ParallelNoteEdge,
    font_size: f32,
    characters: i32,
) -> Result<jlreq::ParallelNoteArea, FixtureError> {
    let cell = FontSize::try_new(font_size)?;
    Ok(jlreq::ParallelNoteArea::try_new(edge, cell, characters)?)
}

fn check_saved_area(saved: &str, name: &str, mode: WritingMode) -> Result<(), FixtureError> {
    ensure!(saved.contains(&format!("parallel-edge={name} ")));
    for field in [
        "parallel-cell=328",
        "parallel-characters=3",
        "parallel-line-gap=96",
        "parallel-note-gap=176",
        "parallel-clearance=80",
    ] {
        ensure!(saved.contains(field));
    }
    ensure_eq!(
        saved.contains("parallel-adjustment=spread"),
        mode == WritingMode::VerticalRl
    );
    Ok(())
}

#[test]
fn parallel_area_replay_preserves_fractional_cells_and_the_chosen_edge() -> Result<(), FixtureError>
{
    use WritingMode::{HorizontalTb, VerticalRl};
    use jlreq::ParallelNoteEdge::{Foot, ForeEdge, Head, Right};
    let fonts = fonts()?;
    let document = DocumentBuilder::new("甲\n乙").build()?;
    for (edge, name, mode, first, second) in [
        (Head, "head", VerticalRl, (0, 1064), (0, 1064)),
        (Foot, "foot", VerticalRl, (0, 0), (0, 0)),
        (Right, "right", HorizontalTb, (0, 0), (0, 0)),
        (ForeEdge, "fore-edge", HorizontalTb, (0, 0), (1064, 0)),
    ] {
        let area = note_area(edge, 5.125, 3)?
            .with_clearance(1.25)?
            .with_line_gap(1.5)?
            .with_note_gap(2.75)?;
        let area = if mode == VerticalRl {
            area.by_spread()?
        } else {
            area
        };
        let page = page_format(8.0, 2, 1, 1)?.with_parallel_area(area)?;
        ensure_eq!(page.parallel_area(), Some(area));
        ensure_eq!(area.edge(), edge);
        ensure_eq!(area.characters_per_line(), 3);
        let options = LayoutOptions::for_pages(page);
        ensure_eq!(options.writing_mode(), mode);
        ensure_eq!(options.line_extent().value_26_6(), 1_024);
        let size = if mode == VerticalRl {
            (512, 2088)
        } else {
            (2088, 512)
        };
        ensure_eq!(page.bounds(mode).exact(), (0, 0, size.0, size.1));
        let layout = jlreq::layout_document(&document, &fonts, options.clone())?;
        let points = layout
            .lines()
            .iter()
            .map(|line| {
                let (x, y, _, _) = line.bounds().exact();
                (x, y)
            })
            .collect::<Vec<_>>();
        ensure_eq!(points, [first, second]);
        let saved = jlreq::replay::write(&document, &options, &fonts);
        check_saved_area(&saved, name, mode)?;
        let bundle = jlreq::replay::read(&saved)?;
        ensure_eq!(bundle.options(), &options);
        ensure_eq!(bundle.replay(&fonts)?, layout);
        ensure_eq!(
            jlreq::replay::write(bundle.document(), bundle.options(), &fonts),
            saved
        );
    }
    Ok(())
}

#[test]
fn parallel_area_defaults_survive_replay_and_reject_conflicting_writing_modes()
-> Result<(), FixtureError> {
    use jlreq::ParallelNoteEdge::Head;
    let fonts = fonts()?;
    let body = DocumentBuilder::new("あ").build()?;
    let head = note_area(Head, 5.0, 3)?;
    let base = page_format(8.0, 2, 1, 1)?;
    ensure_eq!(base.parallel_area(), None);
    let page = base.with_parallel_area(head)?;
    let options = LayoutOptions::for_pages(page).with_line_gap(1.5)?;
    ensure_eq!(
        options.page_format().and_then(PageFormat::parallel_area),
        Some(head)
    );
    let saved = jlreq::replay::write(&body, &options, &fonts);
    ensure!(!saved.contains("parallel-clearance="));
    ensure_eq!(jlreq::replay::read(&saved)?.options(), &options);
    let horizontal = options.with_writing_mode(WritingMode::HorizontalTb);
    ensure!(jlreq::layout_document(&body, &fonts, horizontal).is_err());
    ensure!(note_area(Head, 6.0, 0).is_err());
    ensure!(head.with_clearance(-0.25).is_err());
    ensure!(head.with_note_gap(f32::INFINITY).is_err());
    let body_size = note_area(Head, 8.0, 3)?;
    ensure!(base.with_parallel_area(body_size).is_err());
    let too_long = note_area(Head, 5.0, 2_000_000)?;
    ensure!(base.with_parallel_area(too_long).is_err());
    Ok(())
}

#[test]
fn replay_uses_the_parallel_line_gap_when_the_note_gap_is_absent() {
    let page = "characters-per-line=2 lines-per-column=3 columns=1 column-gap=0";
    let side = "parallel-edge=right parallel-cell=320 parallel-characters=3";
    let prefix = format!("jlreq.replay/1\ntext \"あ\"\noption font-size=512 {page} {side}");
    for (fields, line, note) in [
        ("", 2.5_f32, 2.5_f32),
        (" parallel-line-gap=96", 1.5, 1.5),
        (" parallel-note-gap=176", 2.5, 2.75),
        (" parallel-line-gap=96 parallel-note-gap=0", 1.5, 0.0),
    ] {
        let input = format!("{prefix}{fields}\n");
        let saved = jlreq::replay::read(&input).expect("a valid area");
        let saved_page = saved.options().page_format().expect("a page");
        let area = saved_page.parallel_area().expect("a parallel area");
        assert_eq!(area.line_gap().to_bits(), line.to_bits(), "{fields}");
        assert_eq!(area.note_gap().to_bits(), note.to_bits(), "{fields}");
    }
}

#[test]
fn parallel_area_replay_requires_a_complete_compatible_page_grid() {
    let page = "characters-per-line=2 lines-per-column=3 columns=1 column-gap=0";
    let prefix = format!("jlreq.replay/1\ntext \"あ\"\noption font-size=512 {page}");
    let side = "parallel-edge=right parallel-cell=320 parallel-characters=3";
    let valid = format!("{prefix} {side}\n");
    assert!(matches!(
        jlreq::replay::read(&valid),
        Ok(saved) if saved.options().page_format().is_some()
    ));
    for bad in [
        valid.replace(page, "line-extent=1024"),
        valid.replace("replay/1", "replay/9"),
        valid.replace("parallel-edge=right", ""),
        valid.replace("right", "left"),
        valid.replace("parallel-cell=320", ""),
        valid.replace("parallel-characters=3", ""),
        valid.replace("parallel-cell=320", "parallel-cell=512"),
        format!("{prefix} {side} writing-mode=vertical-rl"),
        format!("{prefix} {side} parallel-adjustment=spread"),
        format!("{prefix} {side} parallel-adjustment=column"),
        format!("{prefix} {side} parallel-line-gap=-1"),
        format!("{prefix} {side} parallel-note-gap=536870849"),
        format!("{prefix} parallel-clearance=0"),
    ] {
        assert!(jlreq::replay::read(&bad).is_err(), "{bad}");
    }
}

fn parallel_pages(
    edge: jlreq::ParallelNoteEdge,
    count: i32,
    lines: i32,
) -> Result<LayoutOptions, FixtureError> {
    let area = note_area(edge, 10.0, count)?;
    let page = page_format(16.0, 2, lines, 1)?.with_parallel_area(area)?;
    Ok(LayoutOptions::for_pages(page))
}

#[test]
fn parallel_notes_use_the_reference_line_even_when_the_body_follows_the_note()
-> Result<(), FixtureError> {
    use jlreq::ParallelNoteEdge::{Foot, ForeEdge, Head, Right};
    let fonts = fonts()?;
    let mark = jlreq::Anchor::new("target", 3);
    let mut doc = DocumentBuilder::new("注\n甲乙");
    doc.parallel_note("note", 0..3, mark.clone())?
        .paragraph("target", 4..10)?
        .mandatory_break(7)?;
    let doc = doc.build()?;
    ensure_eq!(
        doc.blocks()
            .first()
            .and_then(jlreq::DocumentBlock::parallel_note),
        Some(&mark)
    );
    for (edge, origin) in [
        (Head, (1408, 0)),
        (Foot, (1408, 4096)),
        (Right, (4096, 1024)),
        (ForeEdge, (4096, 1024)),
    ] {
        let options = parallel_pages(edge, 2, 3)?;
        let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
        let [note] = layout.parallel_notes() else {
            return Err(FixtureError::Mismatch("one parallel note".into()));
        };
        ensure_eq!(
            (note.page(), note.lines(), note.separator()),
            (1, 2..3, None)
        );
        ensure!(
            layout.footnotes().is_empty()
                && layout.sidenotes().is_empty()
                && layout.endnotes().is_empty()
        );
        let line = layout
            .lines()
            .get(2)
            .ok_or_else(|| FixtureError::Mismatch("missing note line".into()))?;
        ensure_eq!(line.range(), 0..3);
        ensure_eq!(line.bounds().exact(), (origin.0, origin.1, 640, 640));
        ensure_eq!(
            layout.block_for_line(2).map(jlreq::DocumentBlock::id),
            Some("note")
        );
        ensure_eq!(
            layout
                .lines_in_source_order()
                .map(jlreq::TextLine::index)
                .collect::<Vec<_>>(),
            [2, 0, 1]
        );
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{report}");
        let saved = jlreq::replay::write(&doc, &options, &fonts);
        ensure!(saved.contains("parallel-of=\"target\" offset=3"));
        let bundle = jlreq::replay::read(&saved)?;
        ensure_eq!(bundle.document(), &doc);
        ensure_eq!(bundle.replay(&fonts)?, layout);
    }
    Ok(())
}

#[test]
fn parallel_notes_can_extend_the_book_and_keep_selection_on_the_facing_page()
-> Result<(), FixtureError> {
    use jlreq::Affinity::{Downstream, Upstream};
    let fonts = fonts()?;
    let options = parallel_pages(jlreq::ParallelNoteEdge::ForeEdge, 1, 2)?;
    let mut doc = DocumentBuilder::new("甲乙丙丁\n本");
    doc.parallel_note("long", 0..12, jlreq::Anchor::new("p", 0))?
        .paragraph("p", 13..16)?;
    let doc = doc.build()?;
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    let [first, carried] = layout.parallel_notes() else {
        return Err(FixtureError::Mismatch(
            "two fragments of one parallel note".into(),
        ));
    };
    ensure_eq!(layout.pages().len(), 2);
    ensure_eq!(
        (first.page(), first.lines(), first.next()),
        (1, 1..3, Some(1))
    );
    ensure_eq!(
        (carried.page(), carried.lines(), carried.previous()),
        (2, 3..5, Some(0))
    );
    ensure_eq!((first.previous(), carried.next()), (None, None));
    let cells = layout
        .lines()
        .iter()
        .map(|l| l.bounds().exact())
        .collect::<Vec<_>>();
    ensure_eq!(
        cells,
        [
            (0, 0, 1024, 1024),
            (4096, 0, 640, 640),
            (4096, 960, 640, 640),
            (0, 0, 640, 640),
            (0, 960, 640, 640),
        ]
    );
    ensure_eq!(layout.caret_page(6, Downstream), Some(1));
    ensure_eq!(layout.caret_page(6, Upstream), Some(2));
    ensure_eq!(layout.selection_rects_on_page(1, 0..12).len(), 2);
    ensure_eq!(layout.selection_rects_on_page(2, 0..12).len(), 2);
    let hit = layout
        .hit_test_on_page(2, Point::try_new(1.0, 5.0)?)
        .ok_or_else(|| FixtureError::Mismatch("first carried line".into()))?;
    ensure_eq!(hit.byte_offset(), 6);
    let saved = jlreq::replay::write(&doc, &options, &fonts);
    ensure_eq!(jlreq::replay::read(&saved)?.replay(&fonts)?, layout);
    let report = jlreq::verify::inspect(&layout);
    ensure!(report.is_sound(), "{report}");
    Ok(())
}

#[test]
fn parallel_notes_follow_reference_order_and_keep_distinct_gaps() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let mut doc = DocumentBuilder::new("後\n先頭\n甲乙");
    doc.parallel_note("late", 0..3, jlreq::Anchor::new("body", 3))?
        .parallel_note("early", 4..10, jlreq::Anchor::new("body", 0))?
        .paragraph("body", 11..17)?;
    let doc = doc.build()?;
    let area = note_area(jlreq::ParallelNoteEdge::Right, 10.0, 1)?
        .with_line_gap(2.0)?
        .with_note_gap(4.0)?;
    let options = LayoutOptions::for_pages(page_format(16.0, 2, 3, 1)?.with_parallel_area(area)?);
    let layout = jlreq::layout_document(&doc, &fonts, options)?;
    let rows = layout
        .lines()
        .iter()
        .map(|line| (line.range(), line.bounds().y_26_6()))
        .collect::<Vec<_>>();
    ensure_eq!(rows, [(11..17, 0), (4..7, 0), (7..10, 768), (0..3, 1664)]);
    let fragments = layout
        .parallel_notes()
        .iter()
        .map(jlreq::NoteFragment::lines)
        .collect::<Vec<_>>();
    ensure_eq!(fragments, [1..3, 3..4]);
    Ok(())
}

#[test]
fn parallel_notes_use_the_other_leaf_only_when_the_request_allows_it() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let mut doc = DocumentBuilder::new("一\n二\n三\n甲乙");
    doc.paragraph("p", 8..11)?
        .parallel_note("note", 12..18, jlreq::Anchor::new("p", 0))?;
    let doc = doc.build()?;
    let area = note_area(jlreq::ParallelNoteEdge::Head, 10.0, 1)?;
    for (selected, pages) in [(area, [3, 4]), (area.by_spread()?, [2, 3])] {
        let grid = page_format(16.0, 2, 1, 1)?.with_parallel_area(selected)?;
        let options = LayoutOptions::for_pages(grid);
        let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
        ensure_eq!(
            layout
                .parallel_notes()
                .iter()
                .map(jlreq::NoteFragment::page)
                .collect::<Vec<_>>(),
            pages
        );
        let saved = jlreq::replay::write(&doc, &options, &fonts);
        ensure_eq!(jlreq::replay::read(&saved)?.replay(&fonts)?, layout);
    }
    Ok(())
}

#[test]
fn parallel_notes_require_a_body_cluster_and_an_area_and_a_single_role() -> Result<(), FixtureError>
{
    let fonts = fonts()?;
    for (id, offset) in [("n", 0), ("p", 1), ("p", 3), ("p", 6), ("missing", 0)] {
        let mut invalid = DocumentBuilder::new("注\nか\u{3099}");
        invalid
            .parallel_note("n", 0..3, jlreq::Anchor::new(id, offset))?
            .paragraph("p", 4..10)?;
        ensure!(matches!(invalid.build(), Err(e) if e.code() == "document.invalid-anchor"));
    }
    let mut valid = DocumentBuilder::new("注\n本");
    valid
        .parallel_note("n", 0..3, jlreq::Anchor::new("p", 0))?
        .paragraph("p", 4..7)?;
    let doc = valid.build()?;
    let plain = LayoutOptions::for_pages(page_format(16.0, 2, 4, 1)?);
    let continuous = layout_options(32.0, 16.0)?;
    ensure!(
        matches!(jlreq::layout_document(&doc, &fonts, continuous),Err(e) if e.code()=="document.requires-pages")
    );
    ensure!(
        matches!(jlreq::layout_document(&doc, &fonts, plain),Err(e) if e.code()=="document.missing-parallel-area")
    );
    let saved = jlreq::replay::write(
        &doc,
        &parallel_pages(jlreq::ParallelNoteEdge::Head, 1, 2)?,
        &fonts,
    );
    for extra in [
        "sidenote-of=\"p\"",
        "footnote-of=\"p\"",
        "endnote-of=\"p\"",
        "first-line-characters=1",
        "line-span=1",
    ] {
        let bad = saved.replace("parallel-of=\"p\"", &format!("parallel-of=\"p\" {extra}"));
        ensure!(jlreq::replay::read(&bad).is_err());
    }
    Ok(())
}

#[test]
fn the_page_format_uses_the_same_physical_units_as_text() -> Result<(), FixtureError> {
    let grid = page_format(8.0, 19, 40, 2)?
        .with_line_gap(4.0)?
        .with_column_gap(16.0)?;
    let options = LayoutOptions::for_pages(grid);
    ensure_eq!(options.page_format(), Some(grid));
    ensure_eq!(options.font_size().value_26_6(), 512);
    ensure_eq!(options.line_extent().value_26_6(), 9_728);
    ensure_eq!(options.line_gap().to_bits(), 4.0_f32.to_bits());
    ensure_eq!(
        grid.bounds(WritingMode::HorizontalTb).exact(),
        (0, 0, 20_480, 30_464)
    );
    ensure_eq!(
        grid.bounds(WritingMode::VerticalRl).exact(),
        (0, 0, 30_464, 20_480)
    );
    ensure_eq!(
        options.with_line_gap(0.0)?.page_format(),
        Some(grid.with_line_gap(0.0)?)
    );
    ensure!(page_format(8.0, 1, 1, 0).is_err());
    ensure!(page_format(8.0, i32::MAX, 1, 1).is_err());
    ensure!(grid.with_column_gap(-1.0).is_err());
    let continuous = layout_options(152.0, 8.0)?;
    ensure_eq!(continuous.page_format(), None);
    let result: TextLayout = jlreq::layout("あ", &fonts()?, continuous)?;
    ensure!(result.pages().is_empty());
    Ok(())
}

#[test]
fn endnote_fragments_link_the_rendered_lines_after_a_page_break() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let options = LayoutOptions::for_pages(
        page_format(9.0, 43, 2, 1)?
            .with_line_gap(8.0)?
            .with_column_gap(0.0)?,
    );
    let mut doc = DocumentBuilder::new("本\n甲乙丙丁戊");
    let note = jlreq::Endnote::new(jlreq::Anchor::new("body", 0))
        .with_first_line_characters(52)?
        .with_single_cell_indent()
        .with_line_gap(3.0)?;
    doc.endnote("n", 4..19, note.clone())?
        .paragraph("body", 0..3)?
        .span(
            4..19,
            jlreq::SpanStyle::plain().with_font_size(FontSize::try_new(7.0)?),
        )?;
    for at in [7, 10, 13, 16] {
        doc.mandatory_break(at)?;
    }
    let doc = doc.build()?;
    ensure_eq!(
        doc.blocks().last().and_then(jlreq::DocumentBlock::endnote),
        Some(&note)
    );
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    check_endnote_lines(&layout)?;
    let saved = jlreq::replay::write(&doc, &options, &fonts);
    ensure!(saved.contains(
        "endnote-of=\"body\" offset=0 first-line-characters=52 continuation-indent=1 line-gap=192"
    ));
    let read = jlreq::replay::read(&saved)?;
    ensure_eq!(read.document(), &doc);
    ensure_eq!(read.replay(&fonts)?, layout);
    let continuous = layout_options(80.0, 16.0)?;
    ensure!(
        matches!(jlreq::layout_document(&doc,&fonts,continuous),Err(e) if e.code()=="document.requires-pages")
    );
    Ok(())
}

fn check_endnote_lines(layout: &TextLayout) -> Result<(), FixtureError> {
    ensure!(layout.footnotes().is_empty());
    let [front, middle, last] = layout.endnotes() else {
        return Err(FixtureError::Mismatch("three endnote fragments".into()));
    };
    ensure_eq!((front.page(), front.column(), front.lines()), (1, 0, 1..2));
    ensure_eq!((middle.page(), middle.lines()), (2, 2..4));
    ensure_eq!((last.page(), last.lines()), (3, 4..6));
    ensure_eq!((front.previous(), front.next()), (None, Some(1)));
    ensure_eq!((middle.previous(), middle.next()), (Some(0), Some(2)));
    ensure_eq!((last.previous(), last.next()), (Some(1), None));
    for (page, bytes, x, y) in [
        (1, 4..7, 23.0, 19.0),
        (2, 7..10, 30.0, 9.0),
        (2, 10..13, 30.0, 19.0),
        (3, 16..19, 30.0, 19.0),
    ] {
        let at = bytes.start;
        ensure_eq!(layout.caret_page(at, jlreq::Affinity::Upstream), Some(page));
        ensure_eq!(
            layout
                .hit_test_on_page(page, Point::try_new(x + 1.0, y + 2.0)?)
                .map(jlreq::HitTest::byte_offset),
            Some(at)
        );
        ensure_eq!(
            layout
                .selection_rects_on_page(page, bytes)
                .first()
                .map(|r| r.exact()),
            Some((
                if page == 1 { 1472 } else { 1920 },
                if at == 7 { 576 } else { 1216 },
                448,
                448
            ))
        );
    }
    Ok(())
}

#[test]
fn endnotes_need_an_earlier_body_cluster_and_distinct_replay_fields() -> Result<(), FixtureError> {
    let mut doc = DocumentBuilder::new("か\u{3099}\n注\n後");
    doc.paragraph("body", 0..6)?
        .paragraph("n", 7..10)?
        .paragraph("after", 11..14)?;
    let page = page_format(9.0, 43, 4, 1)?;
    let plain = jlreq::replay::write(&doc.build()?, &LayoutOptions::for_pages(page), &fonts()?);
    let template = "id=\"n\" endnote-of=\"body\" offset=0";
    for extra in [
        "first-line-characters=0",
        "continuation-indent=3",
        "line-gap=-1",
        "heading=run-in",
        "line-span=1",
        "footnote-of=\"body\"",
        "compact-foot=false",
        "gap=0",
        "indent=1",
    ] {
        let invalid = plain.replace("id=\"n\"", &format!("{template} {extra}"));
        ensure!(jlreq::replay::read(&invalid).is_err(), "{extra}");
    }
    for fields in [
        "endnote-of=\"body\"",
        "first-line-characters=52",
        "continuation-indent=1",
        "line-gap=192",
    ] {
        let invalid = plain.replace("id=\"n\"", &format!("id=\"n\" {fields}"));
        ensure!(jlreq::replay::read(&invalid).is_err(), "{fields}");
    }
    for (id, at) in [
        ("body", 3),
        ("body", 6),
        ("n", 0),
        ("after", 0),
        ("missing", 0),
    ] {
        let mut invalid = DocumentBuilder::new("か\u{3099}\n注\n後");
        invalid
            .paragraph("body", 0..6)?
            .endnote("n", 7..10, jlreq::Endnote::new(jlreq::Anchor::new(id, at)))?
            .paragraph("after", 11..14)?;
        ensure!(matches!(invalid.build(),Err(e) if e.code()=="document.invalid-anchor"));
    }
    Ok(())
}

#[test]
fn endnote_replay_keeps_the_hanging_indent_in_each_writing_mode() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let page = page_format(9.0, 43, 4, 1)?
        .with_line_gap(8.0)?
        .with_column_gap(0.0)?;
    let mut doc = DocumentBuilder::new("本\n注記\n文");
    doc.paragraph("body", 0..3)?
        .paragraph("n", 4..10)?
        .paragraph("after", 11..14)?
        .span(
            4..10,
            jlreq::SpanStyle::plain().with_font_size(FontSize::try_new(7.0)?),
        )?
        .mandatory_break(7)?;
    let doc = doc.build()?;
    for (mode, first, last) in [
        (WritingMode::HorizontalTb, (16, 17), (30, 28)),
        (WritingMode::VerticalRl, (36, 16), (25, 30)),
    ] {
        let options = LayoutOptions::for_pages(page).with_writing_mode(mode);
        let plain = jlreq::replay::write(&doc, &options, &fonts);
        let saved = plain.replace("id=\"n\"", "id=\"n\" endnote-of=\"body\" offset=0");
        ensure!(saved != plain);
        let replay = jlreq::replay::read(&saved)?;
        let layout = replay.replay(&fonts)?;
        let [_, one, two, _] = layout.lines() else {
            return Err(FixtureError::Mismatch(
                "body, two note lines and body".into(),
            ));
        };
        for (line, (x, y)) in [(one, first), (two, last)] {
            ensure_eq!(
                line.glyphs().first().map(|g| g.cell_bounds().exact()),
                Some((x * 64, y * 64, 448, 448))
            );
        }
        ensure_eq!(
            jlreq::replay::write(replay.document(), &options, &fonts),
            saved
        );
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{report}");
    }
    Ok(())
}

#[test]
fn headings_use_their_own_depth_for_vertical_and_horizontal_cells() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let page = page_format(16.0, 4, 3, 1)?
        .with_line_gap(0.0)?
        .with_column_gap(0.0)?;
    let mut builder = DocumentBuilder::new("見\n文");
    builder
        .heading(
            "title",
            0..3,
            jlreq::BlockHeading::new(1).map_err(jlreq::LayoutError::from)?,
        )?
        .span(
            0..3,
            jlreq::SpanStyle::plain().with_font_size(FontSize::try_new(8.0)?),
        )?;
    let text = builder.build()?;
    for (mode, expected, probe) in [
        (WritingMode::VerticalRl, (2304, 0, 512, 512), (40.0, 4.0)),
        (WritingMode::HorizontalTb, (0, 256, 512, 512), (4.0, 8.0)),
    ] {
        let options = LayoutOptions::for_pages(page).with_writing_mode(mode);
        let result = jlreq::layout_document(&text, &fonts, options)?;
        let [title, _] = result.lines() else {
            return Err(FixtureError::Mismatch("heading and body".into()));
        };
        ensure_eq!(
            title.glyphs().first().map(|g| g.cell_bounds().exact()),
            Some(expected)
        );
        ensure_eq!(
            result
                .selection_rects_on_page(1, 0..3)
                .first()
                .map(|r| r.exact()),
            Some(expected)
        );
        ensure!(
            result
                .hit_test_on_page(1, Point::try_new(probe.0, probe.1)?)
                .is_some_and(jlreq::HitTest::is_inside)
        );
        ensure!(jlreq::verify::inspect(&result).is_sound());
    }
    Ok(())
}

#[test]
fn page_marks_keep_base_cells_and_selection_on_the_grid() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let format = page_format(16.0, 4, 2, 1)?
        .with_line_gap(8.0)?
        .with_column_gap(0.0)?;
    let mut builder = DocumentBuilder::new("日本\n語");
    builder.reference_mark(0..6, "一")?;
    let document = builder.build()?;
    let plain = DocumentBuilder::new("日本\n語").build()?;
    for (mode, base, mark, after) in [
        (WritingMode::HorizontalTb, (0, 0), (1536, -512), (0, 1536)),
        (WritingMode::VerticalRl, (1536, 0), (2560, 1536), (0, 0)),
    ] {
        let options = LayoutOptions::for_pages(format).with_writing_mode(mode);
        let layout = jlreq::layout_document(&document, &fonts, options.clone())?;
        ensure_eq!(layout.pages().len(), 1);
        let [first, last] = layout.lines() else {
            return Err(FixtureError::Mismatch("two marked lines".into()));
        };
        let glyph = |line: &jlreq::TextLine, reading| {
            line.glyphs()
                .iter()
                .find(|g| g.annotation().is_some() == reading)
                .map(|g| g.cell_bounds().exact())
        };
        ensure_eq!(glyph(first, false), Some((base.0, base.1, 1024, 1024)));
        ensure_eq!(glyph(first, true), Some((mark.0, mark.1, 512, 512)));
        ensure_eq!(glyph(last, false), Some((after.0, after.1, 1024, 1024)));
        ensure_eq!(layout.caret_page(3, jlreq::Affinity::Downstream), Some(1));
        let unmarked = jlreq::layout_document(&plain, &fonts, options.clone())?;
        ensure_eq!(
            layout.selection_rects_on_page(1, 0..6),
            unmarked.selection_rects_on_page(1, 0..6)
        );
        ensure_eq!(
            layout.caret_rect(3, jlreq::Affinity::Downstream),
            unmarked.caret_rect(3, jlreq::Affinity::Downstream)
        );
        let probe = if mode == WritingMode::VerticalRl {
            Point::try_new(30.0, 6.0)?
        } else {
            Point::try_new(6.0, 6.0)?
        };
        ensure_eq!(
            layout.hit_test_on_page(1, probe),
            unmarked.hit_test_on_page(1, probe)
        );
        ensure!(jlreq::verify::inspect(&layout).is_sound());
        let saved = jlreq::replay::write(&document, &options, &fonts);
        let restored = jlreq::replay::read(&saved)?.replay(&fonts)?;
        ensure_eq!(layout, restored);
    }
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
    let (left, top, width, _) = moved.line().bounds().exact();
    let total = left
        .checked_mul(2)
        .and_then(|twice| twice.checked_add(width));
    ensure!(matches!(total, Some(4095 | 4096)));
    ensure_eq!(top, 2560);
    ensure!(fourth.running_head().is_none() && fourth.page_number().is_none());
    ensure_eq!(fifth.page_number().map(jlreq::PageLabel::text), Some("5"));
    ensure_eq!(fifth.running_head().map(jlreq::PageLabel::text), Some("節"));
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
fn spanning_headings_save_a_requested_start_and_reject_incomplete_fields()
-> Result<(), FixtureError> {
    use jlreq::{BlockHeading, SpanningHeading};
    let fonts = fonts()?;
    let title = BlockHeading::new(2).map_err(jlreq::LayoutError::from)?;
    let span = SpanningHeading::new(title, 2)
        .and_then(|s| s.with_first_column(1))
        .map_err(jlreq::LayoutError::from)?;
    let mut builder = DocumentBuilder::new("前\n題\n後");
    builder.spanning_heading("section", 4..7, span)?;
    let doc = builder.build()?;
    let grid = page_format(16.0, 4, 8, 3)?;
    let options = LayoutOptions::for_pages(grid);
    let saved = jlreq::replay::write(&doc, &options, &fonts);
    let fields = "line-span=2 column-span=2 first-column=1";
    ensure!(saved.contains(fields), "{saved}");
    let bundle = jlreq::replay::read(&saved)?;
    ensure_eq!(bundle.document(), &doc);
    let layout = bundle.replay(&fonts)?;
    ensure_eq!(
        layout
            .block_for_line(1)
            .and_then(jlreq::DocumentBlock::heading),
        Some(title)
    );
    ensure_eq!(
        layout
            .block_for_line(1)
            .and_then(jlreq::DocumentBlock::spanning_heading),
        Some(span)
    );
    ensure_eq!(
        layout
            .page_for_line(1)
            .and_then(|p| p.columns().iter().find(|col| col.lines().contains(&1)))
            .map(jlreq::PageColumn::index),
        Some(1)
    );
    ensure!(jlreq::verify::inspect(&layout).is_sound());
    for bad in [
        "line-span=2 first-column=0",
        "line-span=2 column-span=1",
        "line-span=2 column-span=2 first-column=-1",
        "column-span=2",
        "heading=cut-in column-span=2",
    ] {
        ensure!(
            jlreq::replay::read(&saved.replace(fields, bad)).is_err(),
            "{bad}"
        );
    }
    let outside = jlreq::replay::read(&saved.replace("first-column=1", "first-column=2"))?;
    ensure!(outside.replay(&fonts).is_err());
    Ok(())
}

#[test]
fn spanning_headings_keep_source_order_when_page_columns_interleave() -> Result<(), FixtureError> {
    use jlreq::BlockHeading;
    let fonts = fonts()?;
    let grid = page_format(16.0, 4, 8, 3)?
        .with_line_gap(0.0)?
        .with_column_gap(16.0)?;
    let mut builder =
        DocumentBuilder::new("日\n日\n日\n日\n日\n日\n日\n見出し見出し見出し見出し\n後");
    builder
        .heading(
            "title",
            28..64,
            BlockHeading::new(2).map_err(jlreq::LayoutError::from)?,
        )?
        .paragraph("after", 65..68)?;
    let document = builder.build()?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(grid).with_writing_mode(mode);
        let save = jlreq::replay::write(&document, &options, &fonts);
        let data = save.replace("line-span=2", "line-span=2 column-span=3");
        let bundle = jlreq::replay::read(&data)?;
        let layout = bundle.replay(&fonts)?;
        let physical = layout
            .lines()
            .iter()
            .map(|line| line.range().start)
            .collect::<Vec<_>>();
        ensure_eq!(physical, [0, 4, 8, 28, 65, 12, 16, 20, 24]);
        let logical = layout
            .lines_in_source_order()
            .map(jlreq::TextLine::index)
            .collect::<Vec<_>>();
        ensure_eq!(logical, [0, 1, 2, 5, 6, 7, 8, 3, 4]);
        for (offset, index) in [(0, 0), (12, 5), (24, 8), (28, 3), (61, 3), (65, 4)] {
            ensure_eq!(layout.line_index_at(offset), Some(index));
        }
        ensure_eq!(
            layout.block_for_line(3).map(jlreq::DocumentBlock::id),
            Some("title")
        );
        let [page] = layout.pages() else {
            return Err(FixtureError::Mismatch("missing page".into()));
        };
        let ranges = page
            .columns()
            .iter()
            .map(jlreq::PageColumn::lines)
            .collect::<Vec<_>>();
        ensure_eq!(ranges, [0..5, 5..8, 8..9]);
        let point = if mode == WritingMode::HorizontalTb {
            Point::try_new(177.0, 60.0)?
        } else {
            Point::try_new(60.0, 177.0)?
        };
        ensure_eq!(
            layout
                .hit_test_on_page(1, point)
                .map(jlreq::HitTest::byte_offset),
            Some(61)
        );
        ensure_eq!(layout.selection_rects_on_page(1, 28..64).len(), 1);
        ensure!(jlreq::verify::inspect(&layout).is_sound());
        ensure_eq!(
            jlreq::replay::write(bundle.document(), &options, &fonts),
            data
        );
    }
    Ok(())
}

#[test]
fn cut_in_heading_rows_and_body_rows_progress_independently() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let grid = page_format(16.0, 8, 4, 1)?;
    let mut builder = DocumentBuilder::new("一二三四五六七\n一二三四五六七八九十");
    builder
        .inline_heading("h", 0..21, jlreq::InlineHeading::cut_in())?
        .paragraph("p", 22..52)?;
    let book = builder.build()?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(grid).with_writing_mode(mode);
        let layout = jlreq::layout_document(&book, &fonts, options)?;
        let [first, second, upper, middle, lower, full] = layout.lines() else {
            return Err(FixtureError::Mismatch(format!(
                "ranges {:?}",
                layout
                    .lines()
                    .iter()
                    .map(jlreq::TextLine::range)
                    .collect::<Vec<_>>()
            )));
        };
        ensure_eq!(first.range(), 0..12);
        ensure_eq!(second.range(), 12..21);
        ensure_eq!(
            [upper, middle, lower, full].map(jlreq::TextLine::range),
            [22..28, 28..34, 34..40, 40..52]
        );
        let starts = [first, second, upper, middle, lower, full].map(|line| {
            let (x, y, _, _) = line.bounds().exact();
            if mode == WritingMode::HorizontalTb {
                x
            } else {
                y
            }
        });
        ensure_eq!(starts, [512, 512, 6144, 6144, 6144, 0]);
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{report}");
    }
    Ok(())
}

#[test]
fn replay_round_trips_inline_heading_roles_and_lengths() -> Result<(), FixtureError> {
    use jlreq::{BlockExtent, InlineExtent, InlineHeading};
    let fonts = fonts()?;
    let run = InlineHeading::run_in()
        .with_gap(InlineExtent::from_units(1))
        .map_err(jlreq::LayoutError::from)?;
    let cut = InlineHeading::cut_in()
        .with_compact_foot()
        .and_then(|h| {
            h.with_cut_in_spacing(InlineExtent::from_units(2), BlockExtent::from_units(3))
        })
        .map_err(jlreq::LayoutError::from)?;
    let grid = page_format(16.0, 10, 6, 1)?;
    let options = LayoutOptions::for_pages(grid);
    for (title, fields) in [
        (InlineHeading::run_in(), "heading=run-in"),
        (run, "heading=run-in gap=1"),
        (InlineHeading::cut_in(), "heading=cut-in"),
        (cut, "heading=cut-in indent=2 line-gap=3 compact-foot=true"),
    ] {
        let mut builder = DocumentBuilder::new("題\n本文");
        builder.inline_heading("h", 0..3, title)?;
        let doc = builder.build()?;
        let saved = jlreq::replay::write(&doc, &options, &fonts);
        ensure!(saved.contains(fields), "{saved}");
        let restored = jlreq::replay::read(&saved)?;
        ensure_eq!(restored.document(), &doc);
        ensure_eq!(
            restored.replay(&fonts)?,
            jlreq::layout_document(&doc, &fonts, options.clone())?
        );
        for bad in [
            "heading=other",
            "gap=0",
            "compact-foot=true",
            "line-gap=0 indent=0",
            "heading=run-in gap=-1",
            "heading=cut-in indent=0",
            "heading=cut-in line-gap=0",
            "heading=cut-in compact-foot=off",
            "heading=run-in compact-foot=true",
            "heading=run-in indent=0 line-gap=0",
            "heading=run-in line-span=1",
            "heading=cut-in footnote-of=\"h\" offset=0",
        ] {
            ensure!(
                jlreq::replay::read(&saved.replace(fields, bad)).is_err(),
                "{bad}"
            );
        }
    }
    Ok(())
}

#[test]
fn inline_headings_share_the_body_grid_and_keep_independent_sources() -> Result<(), FixtureError> {
    use jlreq::InlineHeading;
    let fonts = fonts()?;
    let page = page_format(16.0, 8, 4, 1)?;
    for mode in WritingMode::ALL {
        for (heading, start, cross, inline, tap) in [
            (InlineHeading::run_in(), 0, 0, 3072, 50.0),
            (InlineHeading::cut_in(), 512, 512, 4096, 66.0),
        ] {
            let mut builder = DocumentBuilder::new("題目\n本文");
            builder
                .inline_heading("title", 0..6, heading)?
                .paragraph("body", 7..13)?;
            let document = builder.build()?;
            let options = LayoutOptions::for_pages(page).with_writing_mode(mode);
            let layout = jlreq::layout_document(&document, &fonts, options)?;
            ensure_eq!(
                layout
                    .block_for_line(0)
                    .and_then(jlreq::DocumentBlock::inline_heading),
                Some(heading)
            );
            let [title, body] = layout.lines() else {
                return Err(FixtureError::Mismatch("missing shared lines".into()));
            };
            let t = title.bounds().exact();
            let b = body.bounds().exact();
            let point = if mode == WritingMode::HorizontalTb {
                ensure_eq!((t.0, t.1), (start, cross));
                ensure_eq!((b.0, b.1), (inline, 0));
                Point::try_new(tap, 4.0)?
            } else {
                let title_x = if heading.is_cut_in() { 2560 } else { 3072 };
                ensure_eq!((t.0, t.1), (title_x, start));
                ensure_eq!((b.0, b.1), (3072, inline));
                Point::try_new(60.0, tap)?
            };
            ensure_eq!(
                layout
                    .hit_test_on_page(1, point)
                    .map(jlreq::HitTest::byte_offset),
                Some(7)
            );
            ensure_eq!(layout.selection_rects_on_page(1, 0..13).len(), 2);
            let report = jlreq::verify::inspect(&layout);
            ensure!(report.is_sound(), "{report}");
        }
    }
    Ok(())
}

#[test]
fn relative_illustrations_keep_pages_without_text() -> Result<(), FixtureError> {
    use jlreq::{Anchor, Illustration, IllustrationPosition, PageLabels};
    let fonts = fonts()?;
    let grid = page_format(16.0, 4, 4, 1)?;
    let plate = Illustration::try_new(32.0, 64.0)?;
    for mode in WritingMode::ALL {
        for (item, kind, page, index) in [
            (plate.relative(), IllustrationPosition::ColumnFoot, 1, 0),
            (
                plate.with_weight(4, 1)?,
                IllustrationPosition::NextColumn,
                2,
                1,
            ),
        ] {
            let mut book = DocumentBuilder::new("本");
            book.paragraph("body", 0..3)?
                .illustration("plate", Anchor::new("body", 0), item)?
                .page_labels(PageLabels::new(FontSize::try_new(8.0)?));
            let book = book.build()?;
            let options = LayoutOptions::for_pages(grid).with_writing_mode(mode);
            let layout = jlreq::layout_document(&book, &fonts, options.clone())?;
            let [pic] = layout.illustrations() else {
                return Err(FixtureError::Mismatch("missing illustration".into()));
            };
            ensure_eq!(pic.placement(), Some(kind));
            ensure_eq!(pic.page(), page);
            let expected = if mode == WritingMode::HorizontalTb {
                (1024, 0, 2048, 4096)
            } else {
                (0, 1024, 4096, 2048)
            };
            ensure_eq!(pic.bounds().exact(), expected);
            ensure_eq!(layout.pages().len(), 2);
            let leaf = layout
                .pages()
                .iter()
                .find(|p| p.number() == page)
                .ok_or_else(|| FixtureError::Mismatch("missing leaf".into()))?;
            ensure_eq!(leaf.lines(), index..index);
            ensure_eq!(leaf.columns().len(), 1);
            ensure!(leaf.page_number().is_some());
            ensure_eq!(layout.spreads().count(), 2);
            ensure!(jlreq::verify::inspect(&layout).is_sound());
            let text = jlreq::replay::write(&book, &options, &fonts);
            let replay = jlreq::replay::read(&text)?;
            ensure_eq!(replay.document(), &book);
            ensure_eq!(replay.replay(&fonts)?, layout);
        }
    }
    ensure!(plate.with_weight(0, 1).is_err());
    ensure!(plate.with_weight(1, -1).is_err());
    Ok(())
}

#[test]
fn relative_illustrations_keep_their_own_anchor_among_wrapped_images() -> Result<(), FixtureError> {
    use jlreq::{Anchor, Illustration, IllustrationPosition, IllustrationSide};
    let fonts = fonts()?;
    let mut doc = DocumentBuilder::new("前\n後");
    let small = Illustration::try_new(16.0, 16.0)?;
    doc.paragraph("before", 0..3)?
        .paragraph("after", 4..7)?
        .illustration("plate", Anchor::new("after", 0), small.relative())?
        .illustration(
            "margin",
            Anchor::new("before", 0),
            small.wrap_with(IllustrationSide::InlineEnd, 16.0, 2)?,
        )?;
    let book = doc.build()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 4, 1)?);
    let saved = jlreq::replay::write(&book, &options, &fonts);
    let replay = jlreq::replay::read(&saved)?;
    ensure_eq!(replay.document(), &book);
    let layout = replay.replay(&fonts)?;
    let [margin, plate] = layout.illustrations() else {
        return Err(FixtureError::Mismatch("missing mixed illustrations".into()));
    };
    ensure_eq!(
        (margin.id(), margin.reference(), margin.placement()),
        ("margin", 0, None)
    );
    ensure_eq!(
        (plate.id(), plate.reference(), plate.placement()),
        ("plate", 4, Some(IllustrationPosition::AfterReference))
    );
    ensure_eq!(plate.bounds().exact(), (1536, 2048, 1024, 1024));
    ensure!(jlreq::verify::inspect(&layout).is_sound());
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
fn balance_the_body_after_a_heading_before_a_forced_page() -> Result<(), FixtureError> {
    use jlreq::{BlockHeading, HeadingStart};
    let fonts = fonts()?;
    let grid = page_format(16.0, 3, 5, 2)?
        .with_line_gap(4.0)?
        .with_column_gap(8.0)?;
    let title = BlockHeading::new(2).map_err(jlreq::LayoutError::from)?;
    for start in [HeadingStart::Page, HeadingStart::Recto, HeadingStart::Verso] {
        let mut builder = DocumentBuilder::new("見\n一\n二\n三\n四\n五\n次\n六");
        builder.heading("opening", 0..3, title)?.heading(
            "closing",
            24..27,
            title.with_start(start),
        )?;
        let doc = builder.build()?;
        let layout = jlreq::layout_document(&doc, &fonts, LayoutOptions::for_pages(grid))?;
        let first = layout
            .pages()
            .first()
            .ok_or_else(|| FixtureError::Mismatch("first page".into()))?;
        ensure_eq!(
            first
                .columns()
                .iter()
                .map(jlreq::PageColumn::lines)
                .collect::<Vec<_>>(),
            vec![0..3, 3..6]
        );
        ensure_eq!(
            layout.page_for_line(6).map(jlreq::Page::number),
            Some(if start == HeadingStart::Recto { 3 } else { 2 })
        );
        ensure!(jlreq::verify::inspect(&layout).is_sound());
    }
    Ok(())
}

#[test]
fn the_last_horizontal_page_balances_its_unreserved_columns() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let grid = page_format(16.0, 4, 4, 3)?
        .with_line_gap(4.0)?
        .with_column_gap(8.0)?;
    for (mode, expected) in [
        (WritingMode::HorizontalTb, vec![0..3, 3..6, 6..7]),
        (WritingMode::VerticalRl, vec![0..4, 4..7]),
    ] {
        let doc = DocumentBuilder::new("一\n二\n三\n四\n五\n六\n七").build()?;
        let options = LayoutOptions::for_pages(grid).with_writing_mode(mode);
        let layout = jlreq::layout_document(&doc, &fonts, options)?;
        let page = layout
            .pages()
            .first()
            .ok_or_else(|| FixtureError::Mismatch("missing page".into()))?;
        let columns = page
            .columns()
            .iter()
            .map(jlreq::PageColumn::lines)
            .collect::<Vec<_>>();
        ensure_eq!(columns, expected);
        ensure!(jlreq::verify::inspect(&layout).is_sound());
    }
    Ok(())
}

#[test]
fn empty_paragraphs_have_no_widow_in_continuous_or_page_layout() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let doc = DocumentBuilder::new("\r\n\u{2029}").build()?;
    for options in [
        layout_options(64.0, 16.0)?,
        LayoutOptions::for_pages(page_format(16.0, 4, 2, 1)?),
    ] {
        let format = options
            .with_widow(jlreq::Widow::MinimumClusters(2))
            .with_first_line_indent(8.0)?
            .with_alignment(jlreq::Alignment::Center);
        let layout = jlreq::layout_document(&doc, &fonts, format)?;
        ensure_eq!(layout.lines().len(), 3);
        ensure!(
            layout.diagnostics().is_empty(),
            "{:?}",
            layout.diagnostics()
        );
        for line in layout.lines() {
            ensure_eq!(line.origin().x_26_6(), 2304);
        }
    }
    Ok(())
}

#[test]
fn blank_paragraphs_occupy_page_lines_and_keep_their_byte_offsets() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let doc = DocumentBuilder::new("\n前\r\n\r\n後\n").build()?;
    for mode in WritingMode::ALL {
        let format = page_format(16.0, 4, 2, 1)?;
        let options = LayoutOptions::for_pages(format).with_writing_mode(mode);
        let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
        ensure_eq!(layout.lines().len(), 5);
        ensure_eq!(layout.pages().len(), 3);
        for (index, (range, number)) in [(0..0, 1), (1..4, 1), (6..6, 2), (8..11, 2), (12..12, 3)]
            .into_iter()
            .enumerate()
        {
            let line = layout
                .lines()
                .get(index)
                .ok_or_else(|| FixtureError::Mismatch("missing paragraph".into()))?;
            ensure_eq!(line.range(), range);
            ensure_eq!(line.paragraph_index(), index);
            ensure_eq!(
                layout.page_for_line(index).map(jlreq::Page::number),
                Some(number)
            );
            ensure_eq!(layout.line_index_at(range.start), Some(index));
            ensure_eq!(
                layout.caret_page(range.start, jlreq::Affinity::Upstream),
                Some(number)
            );
            ensure_eq!(line.glyphs().is_empty(), range.is_empty());
        }
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{report}");
        let saved = jlreq::replay::write(&doc, &options, &fonts);
        ensure_eq!(jlreq::replay::read(&saved)?.replay(&fonts)?, layout);
    }
    Ok(())
}

#[test]
fn page_replay_charges_short_paragraphs_on_both_sides_of_the_break() -> Result<(), FixtureError> {
    let library = fonts()?;
    let page = page_format(16.0, 1, 2, 1)?;
    let doc = DocumentBuilder::new("日\n月火").build()?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(page).with_writing_mode(mode);
        let text = jlreq::replay::write(&doc, &options, &library);
        let first = jlreq::layout_document(&doc, &library, options)?;
        ensure_eq!(first.page_for_line(1).map(jlreq::Page::number), Some(1));
        for name in ["orphan-minimum-lines", "widow-minimum-lines"] {
            let encoded = text.replacen("column-gap=0", &format!("column-gap=0 {name}=2"), 1);
            let input = jlreq::replay::read(&encoded)?;
            let result = input.replay(&library)?;
            ensure_eq!(result.lines().len(), 3);
            ensure_eq!(result.page_for_line(1).map(jlreq::Page::number), Some(2));
            ensure_eq!(result.page_for_line(2).map(jlreq::Page::number), Some(2));
            ensure_eq!(
                jlreq::replay::write(&doc, input.options(), &library),
                encoded
            );
            for bad in ["0", "-1", "65536", "two"] {
                let invalid = encoded.replace(&format!("{name}=2"), &format!("{name}={bad}"));
                ensure!(jlreq::replay::read(&invalid).is_err());
            }
        }
    }
    Ok(())
}

#[test]
fn table_only_pages_link_to_the_original_rows() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let table = jlreq::Table::try_new(32.0, &[24.0, 40.0, 32.0, 32.0])?
        .with_caption(&[4.0])?
        .with_header(&[4.0])?
        .with_gap(0.0)?;
    let mut builder = DocumentBuilder::new("本");
    builder
        .table("t", jlreq::Anchor::new("p", 0), table.clone())?
        .paragraph("p", 0..3)?;
    let doc = builder.build()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 3, 1)?)
        .with_writing_mode(WritingMode::VerticalRl);
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    ensure_eq!(doc.tables().next().map(|(_, _, t)| t), Some(&table));
    check_table_pages(&layout)?;
    let encoded = jlreq::replay::write(&doc, &options, &fonts);
    let restored = jlreq::replay::read(&encoded)?;
    ensure_eq!(restored.document(), &doc);
    ensure_eq!(restored.replay(&fonts)?, layout);
    Ok(())
}

fn check_table_pages(layout: &TextLayout) -> Result<(), FixtureError> {
    let parts = layout.tables();
    ensure_eq!(layout.lines().len(), 1);
    ensure_eq!(layout.pages().len(), 4);
    ensure_eq!(parts.len(), 4);
    let expected = [
        (1, 0..1, true, 0, 2048),
        (2, 1..2, true, 256, 2816),
        (3, 2..3, false, 1024, 2048),
        (4, 3..4, true, 768, 2304),
    ];
    for (part, (page, rows, header, x, width)) in parts.iter().zip(expected) {
        ensure_eq!(
            (part.id(), part.reference(), part.anchor().block_id()),
            ("t", 0, "p")
        );
        ensure_eq!((part.page(), part.column(), part.rows()), (page, 0, rows));
        ensure_eq!((part.has_caption(), part.has_header()), (page == 1, header));
        ensure_eq!(
            (part.leading_rule(), part.trailing_rule()),
            (true, page == 4)
        );
        ensure_eq!(part.bounds().exact(), (x, 0, width, 2048));
    }
    let links = parts
        .iter()
        .map(|p| (p.previous(), p.next()))
        .collect::<Vec<_>>();
    ensure_eq!(
        links,
        [
            (None, Some(1)),
            (Some(0), Some(2)),
            (Some(1), Some(3)),
            (Some(2), None)
        ]
    );
    for page in layout.pages().iter().skip(1) {
        ensure_eq!(page.lines(), 1..1);
        ensure_eq!(
            page.columns().first().map(jlreq::PageColumn::lines),
            Some(1..1)
        );
    }
    Ok(())
}

#[test]
fn tables_keep_their_rule_and_repetition_options_and_require_a_body_anchor()
-> Result<(), FixtureError> {
    let fonts = fonts()?;
    let table = jlreq::Table::try_new(24.0, &[30.0, 40.0, 40.0])?
        .with_header(&[2.0])?
        .repeat_every_header()
        .show_both_rules();
    for (name, target, reason) in [
        ("p", "?", "document.duplicate-block-id"),
        ("t", "?", "document.invalid-anchor"),
    ] {
        let mut doc = DocumentBuilder::new("日");
        doc.paragraph("p", 0..3)?
            .table(name, jlreq::Anchor::new(target, 0), table.clone())?;
        ensure!(matches!(doc.build(),Err(err) if err.code()==reason));
    }
    let mut doc = DocumentBuilder::new("日");
    doc.paragraph("p", 0..3)?
        .table("t", jlreq::Anchor::new("p", 0), table)?;
    let doc = doc.build()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 3, 1)?)
        .with_writing_mode(WritingMode::VerticalRl);
    let replay = jlreq::replay::read(&jlreq::replay::write(&doc, &options, &fonts))?;
    let layout = replay.replay(&fonts)?;
    ensure_eq!(layout.tables().len(), 3);
    ensure!(
        layout
            .tables()
            .iter()
            .all(|p| p.has_header() && p.trailing_rule())
    );
    ensure!(jlreq::Table::try_new(24.0, &[]).is_err());
    ensure!(jlreq::Table::try_new(16.0, &[16.0, 0.0]).is_err());
    Ok(())
}

#[test]
fn sidenotes_keep_vertical_selection_and_replay_across_spreads() -> Result<(), FixtureError> {
    use jlreq::Affinity::{Downstream, Upstream};
    let fonts = fonts()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 3, 1)?)
        .with_writing_mode(WritingMode::VerticalRl);
    let mark = jlreq::Anchor::new("p", 0);
    let mut doc = DocumentBuilder::new("甲乙丙丁\n本\n文");
    doc.sidenote("side", 0..12, mark.clone())?
        .paragraph("p", 13..16)?
        .paragraph("q", 17..20)?
        .span(
            0..12,
            jlreq::SpanStyle::plain().with_font_size(FontSize::try_new(10.0)?),
        )?;
    for stop in [3, 6, 9] {
        doc.mandatory_break(stop)?;
    }
    let doc = doc.build()?;
    ensure_eq!(
        doc.blocks()
            .first()
            .and_then(jlreq::DocumentBlock::sidenote),
        Some(&mark)
    );
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    let [first, second] = layout.sidenotes() else {
        return Err(FixtureError::Mismatch(
            "two linked sidenote fragments".into(),
        ));
    };
    ensure!(layout.footnotes().is_empty());
    ensure!(layout.endnotes().is_empty());
    ensure_eq!((first.page(), first.column(), first.lines()), (1, 0, 1..3));
    ensure_eq!(
        (second.page(), second.column(), second.lines()),
        (3, 0, 4..6)
    );
    ensure_eq!((first.previous(), first.next()), (None, Some(1)));
    ensure_eq!((second.previous(), second.next()), (Some(0), None));
    for fragment in layout.sidenotes() {
        ensure_eq!(
            fragment.separator().map(Exact::exact),
            Some((1_921, 0, 1, 1_365))
        );
    }
    let logical = layout
        .lines_in_source_order()
        .map(jlreq::TextLine::index)
        .collect::<Vec<_>>();
    ensure_eq!(logical, [1, 2, 4, 5, 0, 3]);
    ensure_eq!(layout.caret_page(6, Downstream), Some(1));
    ensure_eq!(layout.caret_page(6, Upstream), Some(3));
    ensure_eq!(layout.selection_rects_on_page(1, 0..12).len(), 2);
    ensure_eq!(layout.selection_rects_on_page(3, 0..12).len(), 2);
    let hit = layout
        .hit_test_on_page(3, Point::try_new(18.0, 5.0)?)
        .ok_or_else(|| FixtureError::Mismatch("first carried line".into()))?;
    ensure_eq!(hit.byte_offset(), 6);
    let report = jlreq::verify::inspect(&layout);
    ensure!(report.is_sound(), "{report}");
    let saved = jlreq::replay::write(&doc, &options, &fonts);
    ensure!(saved.contains("sidenote-of=\"p\" offset=0"));
    ensure_eq!(jlreq::replay::read(&saved)?.replay(&fonts)?, layout);
    check_sidenote_role_fields(&saved)
}

fn check_sidenote_role_fields(saved: &str) -> Result<(), FixtureError> {
    for extra in [
        "footnote-of=\"p\"",
        "endnote-of=\"p\"",
        "line-span=1",
        "first-line-characters=5",
    ] {
        let bad = saved.replace("sidenote-of=\"p\"", &format!("sidenote-of=\"p\" {extra}"));
        ensure!(jlreq::replay::read(&bad).is_err());
    }
    Ok(())
}

#[test]
fn sidenotes_require_a_body_cluster_and_a_vertical_grid() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let mut document = DocumentBuilder::new("注\n本");
    document
        .sidenote("side", 0..3, jlreq::Anchor::new("p", 1))?
        .paragraph("p", 4..7)?;
    ensure!(matches!(document.build(),Err(e) if e.code()=="document.invalid-anchor"));
    let mut valid = DocumentBuilder::new("注\n本");
    valid
        .sidenote("side", 0..3, jlreq::Anchor::new("p", 0))?
        .paragraph("p", 4..7)?;
    let doc = valid.build()?;
    let continuous = layout_options(80.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl);
    let horizontal = LayoutOptions::for_pages(page_format(16.0, 4, 3, 1)?);
    ensure!(
        matches!(jlreq::layout_document(&doc,&fonts,continuous), Err(e) if e.code()=="document.requires-pages")
    );
    ensure!(
        matches!(jlreq::layout_document(&doc,&fonts,horizontal),Err(e) if e.code()=="layout.line-does-not-fit")
    );
    Ok(())
}

#[test]
fn a_split_footnote_keeps_both_source_and_page_order() -> Result<(), FixtureError> {
    use jlreq::Affinity::{Downstream, Upstream};
    let fonts = fonts()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 4, 4, 1)?);
    let mut doc = DocumentBuilder::new("甲乙丙丁\n本\n文");
    doc.footnote("n", 0..12, jlreq::Anchor::new("p", 0))?
        .paragraph("p", 13..16)?
        .paragraph("q", 17..20)?
        .span(
            0..12,
            jlreq::SpanStyle::plain().with_font_size(FontSize::try_new(10.0)?),
        )?;
    for at in [3, 6, 9] {
        doc.mandatory_break(at)?;
    }
    let doc = doc.build()?;
    let layout = jlreq::layout_document(&doc, &fonts, options.clone())?;
    check_fragments(&layout)?;
    check_note_order(&layout)?;
    ensure_eq!(layout.caret_page(9, Downstream), Some(1));
    ensure_eq!(layout.caret_page(9, Upstream), Some(2));
    let hit = layout
        .hit_test_on_page(2, Point::try_new(5.0, 55.0)?)
        .ok_or_else(|| FixtureError::Mismatch("last note cell".into()))?;
    ensure_eq!(hit.byte_offset(), 9);
    ensure_eq!(layout.selection_rects_on_page(1, 0..12).len(), 3);
    ensure_eq!(layout.selection_rects_on_page(2, 0..12).len(), 1);
    let report = jlreq::verify::inspect(&layout);
    ensure!(report.is_sound(), "{report}");
    let saved = jlreq::replay::write(&doc, &options, &fonts);
    ensure_eq!(jlreq::replay::read(&saved)?.replay(&fonts)?, layout);
    Ok(())
}

fn check_fragments(layout: &TextLayout) -> Result<(), FixtureError> {
    let [first, last] = layout.footnotes() else {
        return Err(FixtureError::Mismatch("two note fragments".into()));
    };
    ensure_eq!((first.page(), first.column(), first.lines()), (1, 0, 1..4));
    ensure_eq!((last.page(), last.column(), last.lines()), (2, 0, 5..6));
    ensure_eq!((first.previous(), first.next()), (None, Some(1)));
    ensure_eq!((last.previous(), last.next()), (Some(0), None));
    ensure_eq!(
        first.separator().map(Exact::exact),
        Some((0, 1214, 1365, 1))
    );
    ensure_eq!(last.separator().map(Exact::exact), Some((0, 3134, 1365, 1)));
    Ok(())
}

fn check_note_order(layout: &TextLayout) -> Result<(), FixtureError> {
    let actual = layout
        .lines()
        .iter()
        .map(jlreq::TextLine::range)
        .collect::<Vec<_>>();
    ensure_eq!(actual, [13..16, 0..3, 3..6, 6..9, 17..20, 9..12]);
    let logical = layout
        .lines_in_source_order()
        .map(jlreq::TextLine::index)
        .collect::<Vec<_>>();
    ensure_eq!(logical, [1, 2, 3, 5, 0, 4]);
    for (at, line) in [
        (0, 1),
        (3, 2),
        (6, 3),
        (9, 5),
        (12, 5),
        (13, 0),
        (17, 4),
        (20, 4),
    ] {
        ensure_eq!(layout.line_index_at(at), Some(line));
    }
    for line in layout.lines_in_source_order().take(4) {
        ensure_eq!(
            layout
                .block_for_line(line.index())
                .map(jlreq::DocumentBlock::id),
            Some("n")
        );
        ensure_eq!(line.is_first_in_paragraph(), line.range().start == 0);
        ensure_eq!(line.is_last_in_paragraph(), line.range().end == 12);
        ensure_eq!(line.origin().x_26_6(), 256);
    }
    Ok(())
}

#[test]
fn footnotes_resolve_forward_references_and_replay_the_mark() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let options = LayoutOptions::for_pages(page_format(16.0, 5, 4, 1)?);
    let mut builder = DocumentBuilder::new("注\n本文");
    let anchor = jlreq::Anchor::new("body", 3);
    builder
        .footnote("note", 0..3, anchor.clone())?
        .paragraph("body", 4..10)?;
    let doc = builder.build()?;
    ensure_eq!(
        doc.blocks()
            .first()
            .and_then(jlreq::DocumentBlock::footnote),
        Some(&anchor)
    );
    let written = jlreq::replay::write(&doc, &options, &fonts);
    ensure!(written.contains("footnote-of=\"body\" offset=3"));
    let saved = jlreq::replay::read(&written)?;
    ensure_eq!(saved.document(), &doc);
    for replacement in [
        "footnote-of=\"body\"",
        "offset=3",
        "footnote-of=\"body\" offset=3 line-span=2",
    ] {
        let invalid = written.replace("footnote-of=\"body\" offset=3", replacement);
        ensure!(jlreq::replay::read(&invalid).is_err());
    }
    let continuous = layout_options(80.0, 16.0)?;
    ensure!(
        matches!(jlreq::layout_document(&doc,&fonts,continuous),Err(e) if e.code()=="document.requires-pages")
    );
    Ok(())
}

#[test]
fn footnotes_need_a_cluster_in_a_body_paragraph() -> Result<(), FixtureError> {
    for (id, target, offset, reason) in [
        ("n", "n", 0, "document.invalid-anchor"),
        ("n", "h", 0, "document.invalid-anchor"),
        ("n", "unknown", 0, "document.invalid-anchor"),
        ("n", "p", 3, "document.invalid-anchor"),
        ("n", "p", 6, "document.invalid-anchor"),
        ("p", "unknown", 0, "document.duplicate-block-id"),
    ] {
        let mut doc = DocumentBuilder::new("注\n章\nか\u{3099}");
        let heading =
            jlreq::BlockHeading::new(1).map_err(|e| FixtureError::Mismatch(e.to_string()))?;
        doc.footnote(id, 0..3, jlreq::Anchor::new(target, offset))?
            .heading("h", 4..7, heading)?
            .paragraph("p", 8..14)?;
        ensure!(matches!(doc.build(),Err(e) if e.code()==reason));
    }
    Ok(())
}

#[test]
fn illustrated_body_keeps_the_reference_and_the_text_beside_it() -> Result<(), FixtureError> {
    use jlreq::{Anchor, Illustration, IllustrationSide};
    let fonts = fonts()?;
    let grid = page_format(16.0, 4, 4, 1)?;
    for mode in WritingMode::ALL {
        for side in [IllustrationSide::InlineStart, IllustrationSide::InlineEnd] {
            let item = Illustration::try_new(16.0, 32.0)?.wrap_with(side, 16.0, 2)?;
            let mut builder = DocumentBuilder::new("前\n日本語日本語日本");
            let mark = Anchor::new("text", 0);
            builder
                .illustration("plate", mark.clone(), item)?
                .paragraph("text", 4..28)?;
            let document = builder.build()?;
            let options = LayoutOptions::for_pages(grid).with_writing_mode(mode);
            let layout = jlreq::layout_document(&document, &fonts, options.clone())?;
            let [fig] = layout.illustrations() else {
                return Err(FixtureError::Mismatch("missing plate".into()));
            };
            ensure_eq!(fig.id(), "plate");
            ensure_eq!(fig.anchor(), &mark);
            ensure_eq!(fig.reference(), 4);
            ensure_eq!((fig.page(), fig.column()), (1, 0));
            let inset = if side == IllustrationSide::InlineStart {
                0
            } else {
                3072
            };
            let expected = if mode == WritingMode::HorizontalTb {
                (inset, 1024, 1024, 2048)
            } else {
                (1024, inset, 2048, 1024)
            };
            ensure_eq!(fig.bounds().exact(), expected);
            ensure_eq!(
                layout
                    .lines()
                    .iter()
                    .map(jlreq::TextLine::range)
                    .collect::<Vec<_>>(),
                vec![0..3, 4..10, 10..16, 16..28]
            );
            let [_, line, _, _] = layout.lines() else {
                return Err(FixtureError::Mismatch("four rows".into()));
            };
            let (x, y, _, _) = line.bounds().exact();
            let indent = if side == IllustrationSide::InlineStart {
                2048
            } else {
                0
            };
            ensure_eq!(
                if mode == WritingMode::HorizontalTb {
                    x
                } else {
                    y
                },
                indent
            );
            ensure!(jlreq::verify::inspect(&layout).is_sound());
            let text = jlreq::replay::write(&document, &options, &fonts);
            let bundle = jlreq::replay::read(&text)?;
            ensure_eq!(bundle.document(), &document);
            ensure_eq!(bundle.replay(&fonts)?, layout);
        }
    }
    Ok(())
}

#[test]
fn illustration_anchors_require_a_named_body_cluster_and_distinct_names() -> Result<(), FixtureError>
{
    use jlreq::{Anchor, Illustration, IllustrationSide};
    let item = Illustration::try_new(16.0, 16.0)?.wrap_with(IllustrationSide::InlineEnd, 0.0, 2)?;
    for (name, id, at, code) in [
        ("image", "body", 1, "document.invalid-anchor"),
        ("image", "body", 7, "document.invalid-anchor"),
        ("image", "missing", 0, "document.invalid-anchor"),
        ("image", "body", 3, "document.invalid-anchor"),
        ("body", "missing", 0, "document.duplicate-block-id"),
    ] {
        let mut builder = DocumentBuilder::new("か\u{3099}a");
        builder
            .illustration(name, Anchor::new(id, at), item)?
            .paragraph("body", 0..7)?;
        ensure!(matches!(builder.build(),Err(err) if err.code()==code));
    }
    Ok(())
}

#[test]
fn named_headings_keep_their_reservation_and_blank_pages() -> Result<(), FixtureError> {
    use jlreq::{BlockHeading, HeadingStart};
    let fonts = fonts()?;
    let page = page_format(16.0, 4, 4, 1)?;
    for mode in WritingMode::ALL {
        for (boundary, leaf) in [
            (HeadingStart::Auto, 2),
            (HeadingStart::Page, 2),
            (HeadingStart::Column, 2),
            (HeadingStart::Verso, 2),
            (HeadingStart::Recto, 3),
        ] {
            let heading = BlockHeading::new(3)
                .map_err(jlreq::LayoutError::from)?
                .with_start(boundary)
                .move_from_even_page();
            let mut builder = DocumentBuilder::new("前\n見出し\n後");
            builder
                .heading("section", 4..13, heading)?
                .paragraph("body", 14..17)?;
            let document = builder.build()?;
            let options = LayoutOptions::for_pages(page).with_writing_mode(mode);
            let layout = jlreq::layout_document(&document, &fonts, options.clone())?;
            ensure_eq!(
                layout
                    .block_for_line(1)
                    .and_then(jlreq::DocumentBlock::heading),
                Some(heading)
            );
            ensure_eq!(layout.page_for_line(1).map(jlreq::Page::number), Some(leaf));
            ensure_eq!(layout.page_for_line(2).map(jlreq::Page::number), Some(leaf));
            ensure_eq!(layout.pages().len(), leaf);
            if leaf == 3 {
                check_sides(&layout, mode)?;
                let blank = layout
                    .pages()
                    .get(1)
                    .ok_or_else(|| FixtureError::Mismatch("missing blank page".into()))?;
                ensure_eq!(blank.lines(), 1..1);
                ensure!(blank.columns().is_empty());
                ensure!(
                    layout
                        .hit_test_on_page(2, Point::try_new(1.0, 1.0)?)
                        .is_none()
                );
            }
            let bounds = layout
                .lines()
                .get(1)
                .ok_or_else(|| FixtureError::Mismatch("missing heading".into()))?
                .bounds()
                .exact();
            let expected = if mode == WritingMode::VerticalRl {
                (2048, 0)
            } else {
                (0, 1024)
            };
            ensure_eq!((bounds.0, bounds.1), expected);
            ensure!(jlreq::verify::inspect(&layout).is_sound());
            let text = jlreq::replay::write(&document, &options, &fonts);
            let bundle = jlreq::replay::read(&text)?;
            ensure_eq!(bundle.document(), &document);
            ensure_eq!(bundle.replay(&fonts)?, layout);
        }
    }
    Ok(())
}

fn anchored_paragraph(
    id: &str,
    source: &str,
    start: usize,
    (table, figure): (bool, bool),
) -> Result<jlreq::Document, FixtureError> {
    let mut body = DocumentBuilder::new(source);
    body.paragraph(id, start..source.len())?;
    if table {
        body.table(
            "rows",
            jlreq::Anchor::new(id, 0),
            jlreq::Table::try_new(8.0, &[8.0, 16.0])?,
        )?;
    }
    if figure {
        body.illustration(
            "plate",
            jlreq::Anchor::new(id, 3),
            jlreq::Illustration::try_new(8.0, 8.0)?,
        )?;
    }
    Ok(body.build()?)
}

#[test]
fn document_replay_and_shrinking_keep_named_ranges() -> Result<(), FixtureError> {
    let mut builder = DocumentBuilder::new("abc\n日本");
    let id = "本文 \"左\"\\注\n節";
    builder.paragraph(id, 4..10)?;
    let document = builder.build()?;
    let options = layout_options(32.0, 16.0)?;
    let fonts = fonts()?;
    let written = jlreq::replay::write(&document, &options, &fonts);
    ensure!(written.starts_with("jlreq.replay/1\n"));
    ensure!(written.contains("block range=4..10 id=\"本文 \\\"左\\\"\\\\注\\n節\"\n"));
    let replay = jlreq::replay::read(&written)?;
    ensure_eq!(replay.document(), &document);
    let reduced = jlreq::replay::shrink_within(&replay, 64, |candidate| {
        candidate
            .document()
            .blocks()
            .iter()
            .any(|block| block.id() == id)
    });
    let minimal = reduced.bundle().document();
    ensure_eq!(minimal.text(), "日本");
    ensure_eq!(
        minimal.blocks().first().map(jlreq::DocumentBlock::range),
        Some(0..6)
    );
    let mut checked = std::collections::BTreeSet::from([(
        minimal.tables().count(),
        minimal.illustrations().count(),
    )]);
    for items in [(true, false), (false, true), (true, true)] {
        let full = anchored_paragraph(id, "abc\n日本", 4, items)?;
        let encoded = jlreq::replay::write(&full, &options, &fonts);
        let bundle = jlreq::replay::read(&encoded)?;
        ensure_eq!(bundle.document(), &full);
        let short = jlreq::replay::shrink_within(&bundle, 64, |_| true);
        let held = short.bundle().document();
        ensure_eq!(held, &anchored_paragraph(id, "日本", 0, items)?);
        ensure!(!short.is_exhausted());
        ensure!(checked.insert((held.tables().count(), held.illustrations().count())));
    }
    for pair in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        ensure!(checked.contains(&pair), "unchecked anchored items {pair:?}");
    }
    let unknown = written.replacen(jlreq::replay::FORMAT, "jlreq.replay/9", 1);
    ensure!(jlreq::replay::read(&unknown).is_err());
    for extra in [
        "block range=0..3",
        "block range=0..3 id=a id=b",
        "block id=a",
        "block range=0..3 id=\"\"",
    ] {
        ensure!(jlreq::replay::read(&format!("{written}{extra}\n")).is_err());
    }
    Ok(())
}

#[test]
fn block_names_follow_the_original_utf8_paragraphs_across_pages() -> Result<(), FixtureError> {
    let mut builder = DocumentBuilder::new("日本\r\n日本\u{2029}日本");
    builder
        .paragraph("last", 17..23)?
        .paragraph("first", 0..6)?;
    let document = builder.build()?;
    ensure_eq!(
        document
            .blocks()
            .iter()
            .map(|block| (block.id(), block.range()))
            .collect::<Vec<_>>(),
        vec![("first", 0..6), ("last", 17..23)]
    );
    for options in [
        layout_options(16.0, 16.0)?,
        LayoutOptions::for_pages(page_format(16.0, 1, 1, 1)?),
    ] {
        let layout = jlreq::layout_document(&document, &fonts()?, options)?;
        ensure_eq!(layout.blocks(), document.blocks());
        ensure_eq!(layout.lines().len(), 6);
        let ids = layout
            .lines()
            .iter()
            .map(|line| {
                layout
                    .block_for_line(line.index())
                    .map(jlreq::DocumentBlock::id)
            })
            .collect::<Vec<_>>();
        ensure_eq!(
            ids,
            vec![
                Some("first"),
                Some("first"),
                None,
                None,
                Some("last"),
                Some("last")
            ]
        );
        ensure!(layout.block_for_line(usize::MAX).is_none());
    }
    Ok(())
}

#[test]
fn reject_duplicate_names_and_partial_paragraphs() {
    let text = "日本\r\n語";
    for (id, range, code) in [
        ("", 8..11, "document.invalid-block-id"),
        ("body", 8..11, "document.duplicate-block-id"),
        ("other", 0..6, "document.invalid-block-range"),
        ("other", 3..6, "document.invalid-block-range"),
        ("other", 0..11, "document.invalid-block-range"),
        ("other", 8..10, "document.invalid-block-range"),
        ("other", 7..11, "document.invalid-block-range"),
    ] {
        let mut builder = DocumentBuilder::new(text);
        builder.paragraph("body", 0..6).expect("whole paragraph");
        let error = match builder.paragraph(id, range.clone()) {
            Ok(_) => builder.build().expect_err("invalid block"),
            Err(error) => error,
        };
        assert_eq!(error.code(), code);
        assert_eq!(error.range(), Some(range));
    }
}

fn replay_fixture_root() -> Result<Option<std::path::PathBuf>, FixtureError> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let packaged = manifest
        .join("Cargo.toml.orig")
        .try_exists()
        .map_err(|error| FixtureError::Mismatch(error.to_string()))?;
    Ok((!packaged).then(|| manifest.join("../..")))
}

fn check_reduced_replay(captured: &jlreq::replay::Bundle) -> Result<(), FixtureError> {
    let empty = FontLibrary::new();
    ensure_eq!(captured.matches_fonts(&empty), captured.faces().is_empty());
    ensure_eq!(
        captured.mismatched_faces(&empty).len(),
        captured.faces().len()
    );
    let reduced =
        jlreq::replay::shrink_within(captured, 64, |held| !held.document().text().is_empty());
    ensure!(!reduced.bundle().document().text().is_empty());
    ensure_eq!(reduced.bundle().faces(), captured.faces());
    ensure!(reduced.kept() <= reduced.tried());
    for sample in [captured, reduced.bundle()] {
        let raw = jlreq::replay::write(sample.document(), sample.options(), &empty);
        let again = jlreq::replay::read(&raw)?;
        ensure_eq!(again.options(), sample.options());
        ensure_eq!(again.document(), sample.document());
        ensure_eq!(
            jlreq::replay::write(again.document(), again.options(), &empty),
            raw
        );
    }
    Ok(())
}

#[test]
fn the_report_form_names_the_replay_format() {
    let Some(root) = replay_fixture_root().expect("package metadata") else {
        return;
    };
    let form = std::fs::read_to_string(root.join(".github/ISSUE_TEMPLATE/layout_disagreement.yml"))
        .expect("layout disagreement form");
    let names_format = |source: &str| {
        source
            .split_once("id: bundle")
            .and_then(|(_, rest)| rest.split_once("render: text"))
            .is_some_and(|(instructions, _)| {
                let description = instructions
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                description.contains("`jlreq::replay::write(&document, &options, &fonts)`")
                    && description.contains("continuous")
                    && description.contains("pages")
                    && description.contains(&format!("`{}`", jlreq::replay::FORMAT))
            })
    };
    assert!(names_format(&form));
    assert!(!names_format(""));
    assert!(!names_format(&form.replace("::write(", "::save(")));
    assert!(!names_format(
        &form.replace(jlreq::replay::FORMAT, "jlreq.replay/2")
    ));
}

#[test]
fn the_documented_bundle_preserves_each_ruby_reading() {
    let Some(root) = replay_fixture_root().expect("package metadata") else {
        return;
    };
    let seed = std::fs::read_to_string(root.join("fuzz/seeds/replay_bundle/constructs.replay"))
        .expect("replay seed with ruby");
    let sample = jlreq::replay::read(&seed).expect("valid replay seed");
    let expected = [
        jlreq::RubyRun::new(0..3, 0..6),
        jlreq::RubyRun::new(3..6, 6..15),
        jlreq::RubyRun::new(6..9, 15..18),
    ];
    assert!(matches!(
        sample.document().constructs().next(),
        Some(jlreq::InlineConstruct::Ruby { annotation: "とうきょうと", runs, .. }) if runs == expected
    ));
}

#[test]
fn saved_replays_keep_the_request_on_a_second_write() -> Result<(), FixtureError> {
    let Some(root) = replay_fixture_root()? else {
        return Ok(());
    };
    let fixture_error = |error: std::io::Error| FixtureError::Mismatch(error.to_string());
    let read = |name: &str| {
        std::fs::read_to_string(root.join("fuzz/seeds/replay_bundle").join(name))
            .map_err(fixture_error)
    };
    let fonts = fonts()?;
    for name in ["minimal.replay", "constructs.replay", "font-state.replay"] {
        let saved = read(name)?;
        let captured = jlreq::replay::read(&saved)?;
        ensure_eq!(captured.options().page_format(), None);
        check_reduced_replay(&captured)?;
        let written = jlreq::replay::write(captured.document(), captured.options(), &fonts);
        ensure_eq!(written.lines().next(), Some(jlreq::replay::FORMAT));
        let restored = jlreq::replay::read(&written)?;
        ensure_eq!(restored.options(), captured.options());
        ensure_eq!(restored.document(), captured.document());
        ensure!(restored.matches_fonts(&fonts));
        ensure_eq!(restored.replay(&fonts), captured.replay(&fonts));
        ensure_eq!(
            written,
            jlreq::replay::write(restored.document(), restored.options(), &fonts)
        );
    }
    let malformed = read("malformed.replay")?;
    ensure!(
        matches!(jlreq::replay::read(&malformed), Err(err) if err.code() == "replay.unknown-format")
    );
    Ok(())
}

#[test]
fn replay_restores_the_exact_page_grid_before_layout() -> Result<(), FixtureError> {
    let format = page_format(16.125, 3, 2, 2)?
        .with_line_gap(1.5)?
        .with_column_gap(7.25)?;
    let fonts = fonts()?;
    let doc = DocumentBuilder::new("読み返す\n見開きの各ページ").build()?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(format).with_writing_mode(mode);
        let text = jlreq::replay::write(&doc, &options, &fonts);
        ensure!(text.starts_with("jlreq.replay/1\n"));
        ensure!(text.contains("option characters-per-line=3 lines-per-column=2 columns=2 column-gap=464 font-size=1032"));
        ensure!(!text.contains("line-extent="));
        let bundle = jlreq::replay::read(&text)?;
        ensure_eq!(bundle.document(), &doc);
        ensure_eq!(bundle.options(), &options);
        ensure!(bundle.matches_fonts(&fonts));
        ensure_eq!(
            bundle.replay(&fonts)?,
            jlreq::layout_document(&doc, &fonts, options)?
        );
        ensure_eq!(
            jlreq::replay::write(bundle.document(), bundle.options(), &fonts),
            text
        );
    }
    Ok(())
}

#[test]
fn replay_rejects_incomplete_and_ambiguous_page_grids() {
    for options in [
        "line-extent=3072 columns=2",
        "characters-per-line=3 lines-per-column=2 columns=2 column-gap=464 line-extent=3072",
        "characters-per-line=3 lines-per-column=2 columns=2",
        "characters-per-line=3 lines-per-column=2 columns=0 column-gap=0",
        "characters-per-line=3 lines-per-column=2 columns=2 columns=1 column-gap=0",
        "characters-per-line=3 lines-per-column=2 columns=2 column-gap=-1",
    ] {
        let text = format!("jlreq.replay/1\ntext \"あ\"\noption font-size=1024 {options}\n");
        let error = jlreq::replay::read(&text).expect_err("inconsistent page options");
        assert_ne!(error.code(), "replay.unknown-format");
    }
    let complete = "jlreq.replay/1\ntext \"a\"\noption font-size=64 characters-per-line=3 lines-per-column=1 columns=1 column-gap=0";
    assert!(matches!(
        jlreq::replay::read(complete),
        Ok(saved) if saved.options().page_format().is_some()
    ));
}

fn check_sides(layout: &TextLayout, mode: WritingMode) -> Result<(), FixtureError> {
    let mut spreads = layout.spreads();
    let first = spreads
        .next()
        .ok_or_else(|| FixtureError::Mismatch("no opening spread".into()))?;
    let second = spreads
        .next()
        .ok_or_else(|| FixtureError::Mismatch("no second spread".into()))?;
    ensure_eq!(first.index(), 0);
    ensure_eq!(first.pages().len(), 1);
    ensure_eq!(second.index(), 1);
    ensure_eq!(
        second
            .pages()
            .iter()
            .map(jlreq::Page::number)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    let (left, right) = if mode == WritingMode::VerticalRl {
        (3, 2)
    } else {
        (2, 3)
    };
    ensure_eq!(second.left().map(jlreq::Page::number), Some(left));
    ensure_eq!(second.right().map(jlreq::Page::number), Some(right));
    ensure!(spreads.next().is_none());
    Ok(())
}

#[test]
fn a_selection_and_a_caret_can_address_either_side_of_a_page_break() -> Result<(), FixtureError> {
    use jlreq::Affinity::{Downstream, Upstream};
    let fonts = fonts()?;
    let format = page_format(16.0, 2, 2, 1)?
        .with_line_gap(4.0)?
        .with_column_gap(0.0)?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(format).with_writing_mode(mode);
        let layout = jlreq::layout(&"字".repeat(10), &fonts, options)?;
        check_sides(&layout, mode)?;
        ensure_eq!(layout.caret_page(12, Downstream), Some(1));
        ensure_eq!(layout.caret_page(12, Upstream), Some(2));
        ensure_eq!(layout.caret_page(11, Upstream), None);
        ensure_eq!(layout.page_for_line(4).map(jlreq::Page::number), Some(3));
        ensure!(layout.page_for_line(5).is_none());
        for (page, range) in [(1, 9..12), (2, 12..24), (3, 24..27)] {
            ensure_eq!(
                layout.selection_rects_on_page(page, 9..27),
                layout.selection_rects(range.clone())
            );
            ensure_eq!(
                layout.selection_rects_filled_on_page(page, 9..27),
                layout.selection_rects_filled(range)
            );
        }
        ensure!(layout.selection_rects_on_page(1, 12..15).is_empty());
        ensure!(layout.selection_rects_on_page(3, 11..30).is_empty());
        ensure!(layout.selection_rects_on_page(4, 0..30).is_empty());
    }
    Ok(())
}

#[test]
fn caret_motion_keeps_the_column_relative_inline_offset() -> Result<(), FixtureError> {
    use jlreq::Affinity::Upstream;
    let fonts = fonts()?;
    let format = page_format(16.0, 2, 2, 2)?
        .with_line_gap(4.0)?
        .with_column_gap(8.0)?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(format).with_writing_mode(mode);
        let layout = jlreq::layout(&"字".repeat(16), &fonts, options)?;
        for (before, after) in [(9, 15), (21, 27), (33, 39)] {
            let next = layout
                .caret_next_line(before, Upstream)
                .ok_or_else(|| FixtureError::Mismatch("missing later line".into()))?;
            ensure_eq!(next.byte_offset(), after);
            let previous = layout
                .caret_previous_line(after, Upstream)
                .ok_or_else(|| FixtureError::Mismatch("missing earlier line".into()))?;
            ensure_eq!(previous.byte_offset(), before);
        }
    }
    Ok(())
}

#[test]
fn geometry_inspection_respects_page_and_column_boundaries() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let format = page_format(16.0, 2, 3, 2)?
        .with_line_gap(4.0)?
        .with_column_gap(8.0)?;
    for mode in WritingMode::ALL {
        let options = LayoutOptions::for_pages(format).with_writing_mode(mode);
        let layout = jlreq::layout(&"字".repeat(24), &fonts, options)?;
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{report}");
    }
    Ok(())
}

#[test]
fn repeated_page_positions_preserve_source_bytes_and_column_order() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let grid = page_format(16.0, 2, 2, 2)?
        .with_line_gap(4.0)?
        .with_column_gap(8.0)?;
    let doc = DocumentBuilder::new("あ".repeat(18)).build()?;
    for (mode, starts, probe, left) in [
        (
            WritingMode::HorizontalTb,
            [(0, 0), (0, 1280), (2560, 0), (2560, 1280)],
            Point::try_new(1.0, 1.0)?,
            false,
        ),
        (
            WritingMode::VerticalRl,
            [(1280, 0), (0, 0), (1280, 2560), (0, 2560)],
            Point::try_new(21.0, 1.0)?,
            true,
        ),
    ] {
        let options = LayoutOptions::for_pages(grid).with_writing_mode(mode);
        let layout: TextLayout = jlreq::layout_document(&doc, &fonts, options)?;
        ensure_eq!(layout.source(), doc.text());
        ensure_eq!(layout.lines().len(), 9);
        ensure_eq!(layout.pages().len(), 3);
        for (page, expected) in
            layout
                .pages()
                .iter()
                .zip([(1, 0, left, 0..4), (2, 1, !left, 4..8), (3, 1, left, 8..9)])
        {
            ensure_eq!(
                (
                    page.number(),
                    page.spread_index(),
                    page.is_left(),
                    page.lines()
                ),
                expected
            );
            let columns = page
                .columns()
                .iter()
                .map(jlreq::PageColumn::lines)
                .collect::<Vec<_>>();
            let first = expected.3.start;
            let slices = if first == 8 {
                std::iter::once(8..9).collect()
            } else {
                vec![first..first + 2, first + 2..first + 4]
            };
            ensure_eq!(columns, slices);
            let hit = layout
                .hit_test_on_page(page.number(), probe)
                .ok_or_else(|| FixtureError::Mismatch("missing page".into()))?;
            ensure_eq!(hit.byte_offset(), first * 6);
        }
        ensure!(layout.hit_test_on_page(0, probe).is_none());
        ensure!(layout.hit_test_on_page(4, probe).is_none());
        for (index, (line, (x, y))) in layout
            .lines()
            .iter()
            .zip(starts.into_iter().cycle())
            .enumerate()
        {
            ensure_eq!(line.range(), index * 6..index * 6 + 6);
            let rect = line.bounds().exact();
            ensure_eq!((rect.0, rect.1), (x, y));
            let cell = line
                .glyphs()
                .first()
                .ok_or_else(|| FixtureError::Mismatch("missing character".into()))?
                .cell_bounds();
            ensure_eq!(cell.exact(), (x, y, 1024, 1024));
        }
    }
    Ok(())
}
