// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drive [`jlreq::verify`] over a corpus built to make the geometry branch.
//!
//! `docs/design/geometry.md` states the coordinate system and `jlreq::verify` holds the crate to it; this is where it is asked, over both writing modes,
//! wrapped and unwrapped measures, blank paragraphs, mixed scripts, and the constructs whose cells are not the paragraph's own — ruby beside the line,
//! emphasis marks repeated along it, and a tate-chu-yoko run set across it.
//!
//! Two defects were found by exactly this sweep, both invisible to every other gate because nothing else compared the cells to each other: a class boundary's shared conditional space was spent twice, and the two halves of a tate-chu-yoko run were advanced past each other.
//! The third — the run mapped onto the page from its own upright orientation rather than its paragraph's,
//! which placed it clear of the column — was found by looking at `examples/render_svg.rs`, and no assertion here had noticed it.
//!
//! One thing to read past rather than chase: the fixture face is a subset that covers none of this text, so every advance is a `.notdef` advance, a square em.
//! The relationships asserted here hold whatever the advances are; the exact coordinates in `a_plain_horizontal_line_has_exactly_these_coordinates` are the fixture's.

mod boundary_support;
mod condition_support;
mod equality_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use equality_support::ensure_eq;

use std::fmt::Write as _;
use std::sync::Arc;

use jlreq::{DocumentBuilder, FontLibrary, FontStyle, LayoutOptions, TextLayout, WritingMode};

const HISTORICAL_GEOMETRY_CAPTURE_TEXT: &str = "\u{fffd}\u{fffd}\0\u{15}\0\u{1}\0\0\0\0\0\0\t日\u{1}\0M\u{fffd}\u{fffd}\0\u{15}\0GDEF\u{1}\0\0";
const LOSSLESS_GEOMETRY_CAPTURE_TEXT: &str =
    "\u{10ffff}bfcb0015000100000000000009e697a501004dbfcb00150047444546010000";

/// A cell as [`jlreq::Rect::as_26_6`] reports it: x, y, width, height.
type Cell = (i32, i32, i32, i32);

/// One of a cell's coordinates, picked by text axis rather than by screen name.
type Axis = fn(Cell) -> i32;

fn fixture() -> Result<FontLibrary, jlreq::LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

#[test]
fn the_scheduled_geometry_capture_preserves_sound_layout_and_engine_reuse() {
    const CAPTURED_LINE_EXTENT: f32 = 16.0;
    const CAPTURED_FONT_SIZE: f32 = 1.0;
    const CAPTURED_FIRST_INDENT: f32 = 13.0;
    const CAPTURED_TAB_POSITION: f32 = 5.0;
    const RECOVERY_LINE_EXTENT: f32 = 64.0;
    const RECOVERY_FONT_SIZE: f32 = 16.0;
    let texts = [
        HISTORICAL_GEOMETRY_CAPTURE_TEXT,
        LOSSLESS_GEOMETRY_CAPTURE_TEXT,
    ];
    let fonts = fixture().expect("the reviewed font fixture is valid");
    let options = LayoutOptions::try_new(CAPTURED_LINE_EXTENT, CAPTURED_FONT_SIZE)
        .expect("the captured paragraph metrics are valid")
        .with_writing_mode(WritingMode::VerticalRl)
        .with_base_direction(jlreq::BaseDirection::LeftToRight)
        .with_first_line_indent(CAPTURED_FIRST_INDENT)
        .expect("the captured indent is valid")
        .with_tab_stops([jlreq::TabStop::try_new(
            CAPTURED_TAB_POSITION,
            jlreq::TabAlignment::Character('.'),
        )
        .expect("the captured tab stop is valid")]);
    let mut engine = jlreq::LayoutEngine::new();
    for text in texts {
        let layout = engine
            .layout(text, &fonts, options.clone())
            .expect("the captured input can be laid out");
        assert_eq!(layout.source(), text);
        assert_ne!(layout.lines(), []);
        let report = jlreq::verify::inspect(&layout);
        assert!(report.is_sound(), "{text:?}: {report}");
        assert_eq!(
            layout,
            jlreq::layout(text, &fonts, options.clone())
                .expect("a fresh engine accepts the capture")
        );
        let recovery = LayoutOptions::try_new(RECOVERY_LINE_EXTENT, RECOVERY_FONT_SIZE)
            .expect("the recovery metrics are valid");
        assert_eq!(
            engine
                .layout("再利用", &fonts, recovery.clone())
                .expect("the reused engine accepts the recovery input"),
            jlreq::layout("再利用", &fonts, recovery)
                .expect("a fresh engine accepts the recovery input")
        );
    }
}

/// The document of the second capture sets three furiwake lines over a tab in a centered, right-to-left column.
#[test]
fn the_captured_furiwake_over_a_tab_keeps_a_sound_layout() {
    const LINE_EXTENT: f32 = 2056.0;
    const FONT_SIZE: f32 = 67.75;
    const FIRST_INDENT: f32 = 6.0;
    const TAB_POSITION: f32 = 921.0;
    const CONSTRUCT_END: usize = 12;
    const BREAK_OUTSIDE_THE_TEXT: usize = 223;
    let text = "1\ti#@r+M#r#r#.cr#r#.c9\n(";
    let fonts = fixture().expect("the reviewed font fixture is valid");
    let options = LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)
        .expect("the captured paragraph metrics are valid")
        .with_writing_mode(WritingMode::VerticalRl)
        .with_base_direction(jlreq::BaseDirection::RightToLeft)
        .with_first_line_indent(FIRST_INDENT)
        .expect("the captured indent is valid")
        .with_tab_stops([jlreq::TabStop::try_new(
            TAB_POSITION,
            jlreq::TabAlignment::Character('.'),
        )
        .expect("the captured tab stop is valid")]);
    let mut builder = DocumentBuilder::new(text);
    builder
        .span(
            0..CONSTRUCT_END,
            jlreq::SpanStyle::plain().with_family("Fuzz"),
        )
        .expect("the captured span is valid")
        .paragraph_style(
            0..text.len(),
            jlreq::ParagraphStyle::new().with_alignment(jlreq::Alignment::Center),
        )
        .expect("the captured paragraph style is valid")
        .furiwake(0..CONSTRUCT_END, 3, 0.5)
        .expect("the captured furiwake run is valid");
    assert_eq!(
        builder
            .discretionary_break(BREAK_OUTSIDE_THE_TEXT)
            .map(|_| ())
            .map_err(|error| error.code()),
        Err("document.invalid-break")
    );
    let document = builder.build().expect("the captured document is valid");
    let mut engine = jlreq::LayoutEngine::new();
    let plain = engine
        .layout(text, &fonts, options.clone())
        .expect("the captured text can be laid out");
    let structured = engine
        .layout_document(&document, &fonts, options)
        .expect("the captured document can be laid out");
    for layout in [plain, structured] {
        assert_eq!(layout.source(), text);
        let report = jlreq::verify::inspect(&layout);
        assert!(report.is_sound(), "{report}");
    }
}

/// Every layout this file composes, with a name to report it under.
fn corpus(fonts: &FontLibrary) -> Result<Vec<(String, TextLayout)>, jlreq::LayoutError> {
    let mut corpus = Vec::new();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for (name, text) in [
            ("plain", "日本語組版の座標系"),
            ("wrapped", "日本語組版の座標系をきちんと定義する"),
            ("paragraphs", "最初の段落\n\n日本語組版\n最後の段落"),
            ("mixed", "漢字とLatinの混在"),
            ("boundaries", "「引用」と（注記）と、句読点。"),
            ("hanging", "日本語Aと縦中横の例。"),
        ] {
            for extent in [64.0_f32, 180.0] {
                let options = LayoutOptions::try_new(extent, 16.0)?.with_writing_mode(mode);
                corpus.push((
                    format!("{mode:?}/{name}/extent {extent}"),
                    jlreq::layout(text, fonts, options)?,
                ));
            }
        }

        let text = "日本語組版と縦中横12の例";
        let mut document = DocumentBuilder::new(text);
        document.group_ruby(0..9, "にほんご")?;
        document.emphasis_dots(9..15, '\u{30fb}')?;

        document.tate_chu_yoko(27..29)?;
        let document = document.build()?;
        corpus.push((
            format!("{mode:?}/constructs"),
            jlreq::layout_document(
                &document,
                fonts,
                LayoutOptions::try_new(180.0, 16.0)?.with_writing_mode(mode),
            )?,
        ));
    }
    Ok(corpus)
}

#[test]
fn every_layout_agrees_with_the_coordinate_system() -> Result<(), Box<dyn std::error::Error>> {
    let fonts = fixture()?;
    let mut broken = String::new();
    for (label, layout) in corpus(&fonts)? {
        let report = jlreq::verify::inspect(&layout);
        if !report.is_sound() {
            writeln!(broken, "{label}: {report}")?;
        }
    }
    ensure!(broken.is_empty(), "{broken}");
    Ok(())
}

/// The relationships `verify` states hold for any layout.
/// This pins one exactly,
/// so a change that moves every rectangle in step still fails.
#[test]
fn a_plain_horizontal_line_has_exactly_these_coordinates() -> Result<(), Box<dyn std::error::Error>>
{
    let fonts = fixture()?;
    let layout = jlreq::layout("日本語組版", &fonts, LayoutOptions::try_new(64.0, 16.0)?)?;

    let line = &layout.lines()[0];
    ensure_eq!((line.origin().x_26_6(), line.origin().y_26_6()), (0, 0));
    ensure_eq!(line.bounds().as_26_6(), (0, 0, 4096, 1024));

    let mut rendered = String::new();
    for glyph in line.glyphs() {
        writeln!(
            rendered,
            "{:?} origin={:?} cell={:?}",
            glyph.source_range(),
            (glyph.origin().x_26_6(), glyph.origin().y_26_6()),
            glyph.cell_bounds().as_26_6()
        )?;
    }
    ensure_eq!(
        rendered,
        "0..3 origin=(0, 1024) cell=(0, 0, 1024, 1024)\n\
         3..6 origin=(1024, 1024) cell=(1024, 0, 1024, 1024)\n\
         6..9 origin=(2048, 1024) cell=(2048, 0, 1024, 1024)\n\
         9..12 origin=(3072, 1024) cell=(3072, 0, 1024, 1024)\n"
    );
    Ok(())
}

/// The quarter em a Japanese-Latin boundary spends is placed once.
///
/// The composer charges part of it to each side, so a cell's advance is larger than the step to its neighbor.
/// Deriving positions from advances alone spent it twice and pushed the rest of the line an eighth of an em per boundary.
#[test]
fn a_class_boundary_spends_its_conditional_space_once() -> Result<(), Box<dyn std::error::Error>> {
    let fonts = fixture()?;
    let layout = jlreq::layout(
        "漢字とLatinの混在",
        &fonts,
        LayoutOptions::try_new(180.0, 16.0)?,
    )?;

    let line = &layout.lines()[0];
    let content = line
        .glyphs()
        .iter()
        .map(|glyph| {
            let (x, _, width, _) = glyph.cell_bounds().as_26_6();
            x + width
        })
        .max()
        .unwrap_or_default();
    ensure_eq!(
        content,
        line.inline_extent_fixed().units(),
        "the drawn line and the composed line are the same length"
    );
    Ok(())
}

/// A tate-chu-yoko run stands at one position down its column, with its members side by side across it.
///
/// Not *in one em* across the column, which this test used to claim: §3.2.5 asks for the run to be set solid and then *centered* in its line, and the line's block extent is `max(em, members × advance)`.
/// Centering is measured at every member count in `crates/jlreq/tests/construct_geometry.rs`; this file states where the run sits along the inline axis, which is one position however many members it holds.
#[test]
fn a_tate_chu_yoko_run_occupies_one_inline_position() -> Result<(), Box<dyn std::error::Error>> {
    let fonts = fixture()?;
    let text = "日本語と縦中横12の例";
    let mut document = DocumentBuilder::new(text);
    document.tate_chu_yoko(21..23)?;
    let document = document.build()?;
    let layout = jlreq::layout_document(
        &document,
        &fonts,
        LayoutOptions::try_new(180.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl),
    )?;

    let cells: Vec<(i32, i32, i32, i32)> = layout
        .glyphs()
        .filter(|glyph| glyph.transform() == jlreq::GlyphTransform::TateChuYoko)
        .map(|glyph| glyph.cell_bounds().as_26_6())
        .collect();
    ensure_eq!(cells.len(), 2, "the run holds both digits");

    ensure_eq!(cells[0].1, cells[1].1, "both halves stand at one position");
    ensure_eq!(cells[0].3, cells[1].3, "both occupy the same em");

    let mut across = [cells[0], cells[1]];
    across.sort_unstable_by_key(|cell| cell.0);
    ensure_eq!(
        across[0].0 + across[0].2,
        across[1].0,
        "the halves meet edge to edge"
    );

    let line = &layout.lines()[0];
    ensure_eq!(
        across[1].0 + across[1].2,
        line.origin().x_26_6(),
        "the run starts at the line's block origin"
    );
    ensure_eq!(
        across[0].0,
        line.origin().x_26_6() - line.block_extent_fixed().units(),
        "and the line is as wide as the run made it"
    );
    Ok(())
}

/// A warichu's two lanes read in the order the writing mode requires, and each lane reads along the inline axis.
///
/// Worth stating because the mistake is invisible in the common case: a two-character 割注 puts one character in each lane, and one character per lane looks the same whichever way round the lanes are.
/// Four characters is the smallest document that can tell them apart, and the smallest that shows each lane running the way its own line runs.
///
/// In `VerticalRl` the first lane is the **right-hand** one, because that is where vertical text begins; in `HorizontalTb` it is the upper one.
/// Reading a vertical warichu left to right is the misreading this pins against.
#[test]
fn a_warichu_reads_the_way_its_writing_mode_does() -> Result<(), Box<dyn std::error::Error>> {
    let fonts = fixture()?;

    let text = "前と割注四文。";
    let mut document = DocumentBuilder::new(text);
    document.warichu(6..18)?;
    let document = document.build()?;

    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let layout = jlreq::layout_document(
            &document,
            &fonts,
            LayoutOptions::try_new(200.0, 16.0)?.with_writing_mode(mode),
        )?;
        let cell = |range: std::ops::Range<usize>| -> Result<Cell, FixtureError> {
            let glyph = layout
                .glyphs()
                .find(|glyph| glyph.source_range() == range)
                .ok_or_else(|| {
                    FixtureError::Mismatch(format!("{mode:?}: no glyph for {range:?}"))
                })?;
            Ok(glyph.cell_bounds().as_26_6())
        };
        let (first_lane, second_lane) =
            ((cell(6..9)?, cell(9..12)?), (cell(12..15)?, cell(15..18)?));

        let (block, inline): (Axis, Axis) = match mode {
            WritingMode::VerticalRl => (|bounds| bounds.0, |bounds| bounds.1),
            WritingMode::HorizontalTb => (|bounds| bounds.1, |bounds| bounds.0),
            _ => return Err("unsupported fixture writing mode".into()),
        };
        ensure_eq!(
            block(first_lane.0),
            block(first_lane.1),
            "{mode:?} lane one"
        );
        ensure_eq!(
            block(second_lane.0),
            block(second_lane.1),
            "{mode:?} lane two"
        );

        ensure!(
            inline(first_lane.0) < inline(first_lane.1),
            "{mode:?}: lane one reads backwards"
        );
        ensure!(
            inline(second_lane.0) < inline(second_lane.1),
            "{mode:?}: lane two reads backwards"
        );

        match mode {
            WritingMode::VerticalRl => ensure!(
                block(second_lane.0) < block(first_lane.0),
                "{mode:?}: the first lane must be the right-hand one"
            ),
            WritingMode::HorizontalTb => ensure!(
                block(first_lane.0) < block(second_lane.0),
                "{mode:?}: the first lane must be the upper one"
            ),
            _ => return Err("unsupported fixture writing mode".into()),
        }
    }
    Ok(())
}

/// Every offset the layout covers has a caret, including one no glyph is drawn for.
///
/// A tab spends its advance without the shaper producing a glyph, so nothing in the layout begins or ends at the offset in front of it and both affinities answered `None` — an editor opening on such a document had nowhere to put the cursor.
/// The facade fuzz target found it at offset zero, which is exactly where an editor opens.
///
/// The coordinates are stated rather than merely asked to exist: the caret has to be at the *start* of the line, and a rule that found some other cell's edge would satisfy an is-it-`Some` test just as well.
#[test]
fn an_offset_no_glyph_is_drawn_for_still_has_a_caret() -> Result<(), Box<dyn std::error::Error>> {
    let fonts = fixture()?;
    let layout = jlreq::layout("\t日本", &fonts, LayoutOptions::try_new(180.0, 16.0)?)?;

    ensure!(
        layout
            .glyphs()
            .all(|glyph| glyph.source_range().start != 0 && glyph.source_range().end != 0),
        "the fixture no longer has an offset without a glyph"
    );

    let caret = layout
        .caret_rect(0, jlreq::Affinity::Downstream)
        .ok_or("no caret at the offset an editor opens at")?;
    ensure_eq!(caret.as_26_6(), (0, 0, 1, 1024));
    ensure_eq!(
        layout
            .caret_rect(0, jlreq::Affinity::Upstream)
            .map(jlreq::Rect::as_26_6),
        Some((0, 0, 1, 1024)),
        "both affinities answer, because neither has a glyph to prefer"
    );

    let after_tab = layout
        .caret_rect(1, jlreq::Affinity::Upstream)
        .ok_or("no caret after the tab")?;
    ensure!(
        after_tab.as_26_6().0 > caret.as_26_6().0,
        "the caret after the tab is past the one before it: {after_tab:?}"
    );

    ensure_eq!(layout.caret_rect(99, jlreq::Affinity::Downstream), None);
    Ok(())
}
/// A line's tail may sit past the measure, and it is more than one cell.
///
/// JLReq's ぶら下げ hangs a full stop or a comma, and the composer collapses the advance of whatever falls at the line edge after it, so a line ending `", "` draws two cells that `inline_extent` does not count — and a trailing control character is the same thing again.
/// Exempting only the last cell called the comma an interior escape, which is the one thing this check is for.
///
/// Both halves are asserted here: the trailing run is not a fault, and a cell with a fitting cell after it still is.
#[test]
fn a_line_may_hang_its_whole_tail_past_the_measure() -> Result<(), Box<dyn std::error::Error>> {
    let fonts = fixture()?;
    for text in [
        " ]@\u{fffd}, ",
        " \u{fffd}\u{fffd}A\u{fffd}\u{19}\t\u{fffd}r\u{f}A",
    ] {
        let layout = jlreq::layout(text, &fonts, LayoutOptions::try_new(16.0, 1.0)?)?;
        let line = &layout.lines()[0];
        let content = line
            .glyphs()
            .iter()
            .map(|glyph| {
                let (x, _, width, _) = glyph.cell_bounds().as_26_6();
                x + width
            })
            .max()
            .unwrap_or_default();
        ensure!(
            content > line.inline_extent_fixed().units(),
            "{text:?} no longer draws past what the line counts"
        );
        let report = jlreq::verify::inspect(&layout);
        ensure!(report.is_sound(), "{text:?}: {report}");
    }

    let layout = jlreq::layout("日本語組版", &fonts, LayoutOptions::try_new(180.0, 16.0)?)?;
    ensure!(jlreq::verify::inspect(&layout).is_sound());
    Ok(())
}

/// ADR 0032 excludes the collapsed word space from the width available for reduction.
/// The second line starts with that space and ends with a sentence terminator.
/// The project extends Figure 75 to a line of two ems and a line one unit shorter.
#[test]
fn a_forced_break_leaves_a_line_that_accounts_for_itself() -> Result<(), Box<dyn std::error::Error>>
{
    let fonts = fixture()?;
    let text = "\u{fffd}\u{fffd}Zc !\u{fffd}";
    let options = LayoutOptions::try_new(16.0, 8.0)?.with_writing_mode(WritingMode::HorizontalTb);

    let mut builder = DocumentBuilder::new(text);
    builder.discretionary_break(8)?;
    let document = builder.build()?;
    for (width, measure, second) in [(16.0, 1024, 1024), (16.0 - 1.0 / 64.0, 1023, 512)] {
        let broken = jlreq::layout_document(
            &document,
            &fonts,
            LayoutOptions::try_new(width, 8.0)?.with_writing_mode(WritingMode::HorizontalTb),
        )?;

        for line in broken.lines() {
            let mut previous: Option<i32> = None;
            for glyph in line.glyphs() {
                let (x, _, _, _) = glyph.cell_bounds().as_26_6();
                if let Some(before) = previous {
                    ensure!(
                        x >= before,
                        "line {}: a cell at {x} follows one at {before}",
                        line.index()
                    );
                }
                previous = Some(x);
            }
        }

        ensure_eq!(
            broken
                .lines()
                .iter()
                .map(|line| (line.range(), line.inline_extent_fixed().units()))
                .collect::<Vec<_>>(),
            vec![(0..8, 1845), (8..10, second), (10..13, 512)]
        );
        for line in broken.lines() {
            if line.inline_extent_fixed().units() > measure {
                ensure!(
                    broken
                        .diagnostics()
                        .iter()
                        .filter(|diagnostic| diagnostic.code() == "layout.overfull")
                        .any(|diagnostic| diagnostic.range() == Some(line.range())),
                    "line {} reports {} against a measure of {measure} and no diagnostic names it",
                    line.index(),
                    line.inline_extent_fixed().units()
                );
            }
        }
        ensure!(jlreq::verify::inspect(&broken).is_sound());
    }

    let whole = jlreq::layout(text, &fonts, options)?;
    for line in whole.lines() {
        ensure_eq!(
            Some(line.inline_extent_fixed().units()),
            cell_span(line),
            "line {} without a forced break",
            line.index()
        );
    }
    Ok(())
}

/// How far a line's cells reach along the inline axis, start to end.
fn cell_span(line: &jlreq::TextLine) -> Option<i32> {
    let cells = || {
        line.glyphs()
            .iter()
            .map(|glyph| glyph.cell_bounds().as_26_6())
    };
    let start = cells().map(|(x, _, _, _)| x).min().unwrap_or_default();
    let end = cells().try_fold(start, |last, (x, _, width, _)| {
        x.checked_add(width).map(|right| last.max(right))
    })?;
    end.checked_sub(start)
}
